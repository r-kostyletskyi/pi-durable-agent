//! Files waiting to go with the next message, per session: web's `attachments/` folder. A file shows at
//! once as uploading and settles on its own, done with the path the server keeps it at, or failed. The
//! upload runs on a thread of its own and its answer comes back through the stream channel, so one that
//! ends after the session was left still lands in that session's list.

use std::collections::HashMap;
use std::path::PathBuf;

use rune::FileHandle;

use crate::State;
use crate::api::{self, Servers};
use crate::protocol::{ClientAttachment, UploadedFile};
use crate::stream::Frame;

/// The most the server takes in one body (`MAX_BODY` in `server/http.ts`): a bigger file is refused at once
/// rather than sent to be refused.
pub const MAX_BYTES: u64 = 100_000_000;

/// Why an upload did not happen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    TooLarge,
    Failed,
}

impl Failure {
    /// What the chip says under the name.
    pub const fn note(self) -> &'static str {
        match self {
            Self::TooLarge => "Too large (100 MB at most)",
            Self::Failed => "Upload failed",
        }
    }
}

/// Where a pending file stands.
#[derive(Clone, Debug, PartialEq)]
pub enum Upload {
    Uploading,
    Done { path: String },
    Failed(Failure),
}

/// A file in the composer: on screen at once, with a `path` once the server has it.
#[derive(Clone, Debug, PartialEq)]
pub struct Pending {
    /// Names it in keys and answers; the list's order changes under a removal.
    pub key: u64,
    pub name: String,
    /// Unknown (0) until the server has the file, when it says.
    pub size: u64,
    pub image: bool,
    pub upload: Upload,
}

/// What to upload: a file on disk, bytes the clipboard held, or a picked photo (its temporary copy lives as
/// long as the handle, so the handle goes to the upload thread).
pub enum Source {
    Path(PathBuf),
    Bytes { name: String, data: Vec<u8> },
    Handle(FileHandle),
}

/// The image types the server recognises by extension (`server/image-types.ts`).
fn is_image(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, extension)| {
        ["png", "jpg", "jpeg", "gif", "webp"]
            .iter()
            .any(|known| extension.eq_ignore_ascii_case(known))
    })
}

#[derive(Default)]
pub struct Files {
    held: HashMap<u64, Vec<Pending>>,
    next: u64,
}

impl Files {
    pub fn of(&self, session: u64) -> &[Pending] {
        self.held.get(&session).map_or(&[], Vec::as_slice)
    }

    /// Whether a file is still going up: a send waits for it.
    pub fn uploading(&self, session: u64) -> bool {
        self.of(session)
            .iter()
            .any(|file| file.upload == Upload::Uploading)
    }

    /// What the server has: the paths the message names.
    pub fn paths(&self, session: u64) -> Vec<String> {
        self.of(session)
            .iter()
            .filter_map(|file| match &file.upload {
                Upload::Done { path } => Some(path.clone()),
                _ => None,
            })
            .collect()
    }

    pub fn add(&mut self, session: u64, name: &str, size: u64, image: bool, upload: Upload) -> u64 {
        self.next += 1;
        self.held.entry(session).or_default().push(Pending {
            key: self.next,
            name: name.to_owned(),
            size,
            image,
            upload,
        });
        self.next
    }

    /// Files a queued message was sent with come back as done: the bytes are still under their paths.
    pub fn add_sent(&mut self, session: u64, files: &[ClientAttachment]) {
        for file in files {
            self.add(
                session,
                &file.name,
                file.size as u64,
                file.image,
                Upload::Done {
                    path: file.path.clone(),
                },
            );
        }
    }

    /// The answer to an upload; false when the file was taken out meanwhile, which changes nothing.
    pub fn settle(
        &mut self,
        session: u64,
        key: u64,
        result: Result<UploadedFile, Failure>,
    ) -> bool {
        let Some(file) = self
            .held
            .get_mut(&session)
            .and_then(|list| list.iter_mut().find(|file| file.key == key))
        else {
            return false;
        };
        match result {
            Ok(saved) => {
                file.size = saved.size as u64;
                file.upload = Upload::Done { path: saved.path };
            }
            Err(failure) => file.upload = Upload::Failed(failure),
        }
        true
    }

    pub fn remove(&mut self, session: u64, keys: &[u64]) {
        if let Some(list) = self.held.get_mut(&session) {
            list.retain(|file| !keys.contains(&file.key));
            if list.is_empty() {
                self.held.remove(&session);
            }
        }
    }
}

/// Starts uploading `sources` to the server for `session`; each shows at once and settles on its own.
pub fn attach(s: &mut State, session: u64, sources: Vec<Source>) {
    for source in sources {
        let (name, size) = match &source {
            Source::Path(path) => (
                path.file_name().map_or_else(
                    || "file".to_owned(),
                    |name| name.to_string_lossy().into_owned(),
                ),
                0,
            ),
            Source::Bytes { name, data } => (name.clone(), data.len() as u64),
            Source::Handle(file) => (file.name().to_owned(), file.size().unwrap_or(0)),
        };
        let key = s
            .files
            .add(session, &name, size, is_image(&name), Upload::Uploading);
        let servers = s.servers.clone();
        let outbox = s.outbox.clone();
        let waker = s.waker.clone();
        std::thread::spawn(move || {
            let result = upload(&servers, &name, source);
            if outbox
                .send(Frame::Uploaded {
                    session,
                    key,
                    result,
                })
                .is_ok()
                && let Some(wake) = waker
            {
                wake();
            }
        });
    }
}

/// Uploads on the thread it runs on. The size is checked first, before the server is so much as probed.
fn upload(servers: &Servers, name: &str, source: Source) -> Result<UploadedFile, Failure> {
    let failed = |_: String| Failure::Failed;
    match source {
        Source::Path(path) => {
            let file = std::fs::File::open(&path).map_err(|error| failed(error.to_string()))?;
            let size = file
                .metadata()
                .map_err(|error| failed(error.to_string()))?
                .len();
            if size > MAX_BYTES {
                return Err(Failure::TooLarge);
            }
            api::upload(&servers.current(), name, file).map_err(failed)
        }
        Source::Bytes { data, .. } if data.len() as u64 > MAX_BYTES => Err(Failure::TooLarge),
        Source::Bytes { data, .. } => api::upload(&servers.current(), name, data).map_err(failed),
        Source::Handle(file) => {
            if file.size().is_some_and(|size| size > MAX_BYTES) {
                return Err(Failure::TooLarge);
            }
            let data = file
                .read_bytes()
                .map_err(|error| failed(error.to_string()))?;
            upload(
                servers,
                name,
                Source::Bytes {
                    name: name.to_owned(),
                    data,
                },
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn saved(path: &str) -> UploadedFile {
        UploadedFile {
            path: path.into(),
            size: 12.0,
        }
    }

    #[test]
    fn a_file_settles_on_its_own_and_a_send_waits_for_the_ones_still_going_up() {
        let mut files = Files::default();
        let a = files.add(1, "shot.PNG", 0, is_image("shot.PNG"), Upload::Uploading);
        let b = files.add(1, "notes.pdf", 0, false, Upload::Uploading);
        assert!(files.of(1)[0].image && !files.of(1)[1].image);
        assert!(files.uploading(1) && !files.uploading(2));

        files.settle(1, a, Ok(saved("/uploads/1-shot.PNG")));
        assert!(files.uploading(1), "the second is still going");
        files.settle(1, b, Err(Failure::Failed));
        assert!(!files.uploading(1));
        assert_eq!(
            files.paths(1),
            ["/uploads/1-shot.PNG"],
            "a failed one has no path"
        );
        assert_eq!(files.of(1)[0].size, 12);
        assert_eq!(files.of(1)[1].upload, Upload::Failed(Failure::Failed));
    }

    #[test]
    fn an_answer_for_a_file_taken_out_or_a_session_left_changes_only_what_it_names() {
        let mut files = Files::default();
        let gone = files.add(1, "a.txt", 0, false, Upload::Uploading);
        let kept = files.add(2, "b.txt", 0, false, Upload::Uploading);
        files.remove(1, &[gone]);
        assert!(
            !files.settle(1, gone, Ok(saved("/x"))),
            "nothing to settle: nothing changed"
        );
        assert!(files.of(1).is_empty());
        assert!(files.settle(2, kept, Ok(saved("/y"))));
        assert_eq!(
            files.paths(2),
            ["/y"],
            "a session that is not open still gets its file"
        );
    }

    #[test]
    fn files_a_queued_message_held_come_back_done_with_their_kind() {
        let mut files = Files::default();
        files.add_sent(
            3,
            &[
                ClientAttachment {
                    name: "shot.png".into(),
                    path: "/u/shot.png".into(),
                    size: 2048.0,
                    image: true,
                },
                ClientAttachment {
                    name: "data".into(),
                    path: "/u/data".into(),
                    size: 5.0,
                    image: false,
                },
            ],
        );
        assert_eq!(files.paths(3), ["/u/shot.png", "/u/data"]);
        assert_eq!(files.of(3)[0].size, 2048);
        assert!(files.of(3)[0].image && !files.of(3)[1].image);
    }
}
