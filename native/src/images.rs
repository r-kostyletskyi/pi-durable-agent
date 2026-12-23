//! The pictures the transcript shows: a tool's results (`GET /api/entry-image`) and the files sent with
//! a message (`GET /api/uploads`). Rune's `ImageCache` fetches and decodes them off the UI thread and
//! shares one decode per key, but holds its images weakly: whoever draws one keeps it. This holds the
//! ones on screen, and a bounded number of the last ones, so a long session does not keep every
//! screenshot it ever showed decoded.

use std::cell::RefCell;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{Arc, Mutex, PoisonError};

use rune::{Image, ImageCache, ImageError, Waker};

use crate::api::{self, Servers, query_value};

/// How many images are held, and how many decoded bytes between them: the least recently drawn go first.
const MAX_ENTRIES: usize = 48;
const MAX_BYTES: usize = 96 << 20;
/// A thumbnail's side in points, which is the size it is decoded at (`THUMB_SCALE` pixels a point) and drawn at.
pub const THUMB: f32 = 28.0;
const THUMB_SCALE: f32 = 3.0;
/// A picture bigger than this on the wire is not fetched.
const MAX_ENCODED: usize = 32 << 20;

/// Where the server keeps a picture.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Source {
    /// The `index`th picture of a tool result's entry.
    Entry {
        session: u64,
        entry: u64,
        index: usize,
    },
    /// A file sent with a message, by the path the server gave it.
    Upload { path: String },
}

impl Source {
    fn url(&self) -> String {
        match self {
            Self::Entry {
                session,
                entry,
                index,
            } => format!("/api/entry-image?session={session}&entry={entry}&index={index}"),
            Self::Upload { path } => format!("/api/uploads?path={}", query_value(path)),
        }
    }
}

/// Decoded to fit a thumbnail, or as it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Size {
    Thumb,
    Full,
}

/// The least recently used first, held under a bound on entries and on bytes. `bytes` says what one
/// entry weighs now: a picture weighs nothing until it is decoded, so the bound is checked again as they arrive.
struct Lru<K, V> {
    items: Vec<(K, V)>,
}

impl<K: PartialEq, V> Lru<K, V> {
    fn get(&mut self, key: &K) -> Option<&V> {
        let at = self.items.iter().position(|(held, _)| held == key)?;
        let item = self.items.remove(at);
        self.items.push(item);
        self.items.last().map(|(_, value)| value)
    }

    fn insert(&mut self, key: K, value: V) {
        self.items.push((key, value));
    }

    /// Drops the oldest until both bounds hold, but never the newest: it is what is being drawn.
    fn trim(&mut self, entries: usize, bytes: usize, weight: impl Fn(&V) -> usize) {
        let mut total: usize = self.items.iter().map(|(_, value)| weight(value)).sum();
        while self.items.len() > 1 && (self.items.len() > entries || total > bytes) {
            let (_, dropped) = self.items.remove(0);
            total -= weight(&dropped);
        }
    }
}

pub struct Images {
    cache: ImageCache,
    /// Who the cache wakes when a picture lands: set once the window exists.
    waker: Arc<Mutex<Option<Waker>>>,
    held: RefCell<Lru<(Source, Size), Image>>,
}

impl Images {
    pub fn new() -> Self {
        let waker: Arc<Mutex<Option<Waker>>> = Arc::default();
        let wake = waker.clone();
        Self {
            cache: ImageCache::new(Arc::new(move || {
                if let Some(wake) = wake.lock().unwrap_or_else(PoisonError::into_inner).as_ref() {
                    wake();
                }
            })),
            waker,
            held: RefCell::new(Lru { items: Vec::new() }),
        }
    }

    pub fn set_waker(&self, waker: Waker) {
        *self.waker.lock().unwrap_or_else(PoisonError::into_inner) = Some(waker);
    }

    /// The picture, still decoding until it arrives (`Image::pixels` draws a blank meanwhile). Asking
    /// starts the fetch on a worker of the cache's own, and the cache wakes `poll` when it lands.
    pub fn get(&self, servers: &Servers, source: &Source, size: Size) -> Image {
        let key = (source.clone(), size);
        if let Some(image) = self.held.borrow_mut().get(&key) {
            return image.clone();
        }
        let url = source.url();
        let servers = servers.clone();
        let fetch = move |max: usize| -> Result<Arc<[u8]>, ImageError> {
            api::bytes(&servers.current(), &url, max.min(MAX_ENCODED))
                .map(Arc::from)
                .map_err(ImageError)
        };
        let id = id_of(&key);
        let image = match size {
            Size::Thumb => self.cache.fetch_keyed_scaled(id, THUMB, THUMB_SCALE, fetch),
            Size::Full => self.cache.fetch_keyed(id, fetch),
        };
        let mut held = self.held.borrow_mut();
        held.insert(key, image.clone());
        held.trim(MAX_ENTRIES, MAX_BYTES, Image::decoded_bytes);
        image
    }

    /// Checks the bound again: called when a picture has arrived, since only then is its weight known.
    pub fn trim(&self) {
        self.trim_to(MAX_ENTRIES, MAX_BYTES);
    }

    fn trim_to(&self, entries: usize, bytes: usize) {
        let mut held = self.held.borrow_mut();
        // A picture that failed to arrive is not kept: the next draw asks for it again.
        held.items.retain(|(_, image)| image.error().is_none());
        held.trim(entries, bytes, Image::decoded_bytes);
    }

    /// Puts a decoded picture in place of a fetch: a scene's, which has no server.
    pub fn seed(&self, source: Source, size: Size, width: u32, height: u32, rgba: Vec<u8>) {
        let image = self.cache.rgba(width, height, rgba);
        // A scene is captured at once: have it decoded.
        let _ = image.wait();
        self.held.borrow_mut().insert((source, size), image);
    }
}

/// The cache's key for a picture: 32 bytes of a hash of where it is and how it is decoded.
fn id_of(key: &(Source, Size)) -> [u8; 32] {
    let mut id = [0; 32];
    for (at, chunk) in id.chunks_mut(8).enumerate() {
        let mut hasher = DefaultHasher::new();
        at.hash(&mut hasher);
        key.hash(&mut hasher);
        chunk.copy_from_slice(&hasher.finish().to_le_bytes());
    }
    id
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lru(weights: &[usize]) -> Lru<usize, usize> {
        Lru {
            items: weights.iter().copied().enumerate().collect(),
        }
    }

    fn keys(lru: &Lru<usize, usize>) -> Vec<usize> {
        lru.items.iter().map(|(key, _)| *key).collect()
    }

    #[test]
    fn the_least_recently_drawn_go_first_when_there_are_too_many() {
        let mut held = lru(&[1, 1, 1, 1]);
        held.get(&0);
        held.trim(2, usize::MAX, |weight| *weight);
        assert_eq!(
            keys(&held),
            [3, 0],
            "1 and 2 went; 0 was drawn last, 3 added last"
        );
    }

    #[test]
    fn the_decoded_bytes_are_bounded_too_and_the_newest_stays_whatever_it_weighs() {
        let mut held = lru(&[40, 40, 40]);
        held.trim(10, 100, |weight| *weight);
        assert_eq!(keys(&held), [1, 2]);

        let mut held = lru(&[10, 500]);
        held.trim(10, 100, |weight| *weight);
        assert_eq!(
            keys(&held),
            [1],
            "one picture over the bound is still drawn"
        );
    }

    fn picture(images: &Images, at: usize) {
        let source = Source::Upload {
            path: format!("/{at}.png"),
        };
        images.seed(source, Size::Full, 100, 100, vec![200; 100 * 100 * 4]);
    }

    #[test]
    fn the_images_held_are_bounded_in_entries_and_in_decoded_bytes() {
        let images = Images::new();
        for at in 0..60 {
            picture(&images, at);
        }
        images.trim();
        assert_eq!(images.held.borrow().items.len(), MAX_ENTRIES);

        let one = images.held.borrow().items[0].1.decoded_bytes();
        assert!(
            one >= 100 * 100 * 4,
            "a decoded picture weighs what it holds: {one}"
        );
        images.trim_to(MAX_ENTRIES, one * 3 + one / 2);
        assert_eq!(images.held.borrow().items.len(), 3);
        // The newest are the ones that stay.
        let kept: Vec<_> = images
            .held
            .borrow()
            .items
            .iter()
            .map(|((source, _), _)| source.clone())
            .collect();
        assert_eq!(
            kept.last(),
            Some(&Source::Upload {
                path: "/59.png".into()
            })
        );
    }

    #[test]
    fn a_picture_that_failed_is_dropped_so_a_later_draw_asks_again() {
        let images = Images::new();
        picture(&images, 1);
        let broken = images.cache.load(b"not an image".as_slice());
        assert!(broken.wait().is_err());
        let source = Source::Upload {
            path: "/broken.png".into(),
        };
        images
            .held
            .borrow_mut()
            .insert((source.clone(), Size::Full), broken);
        picture(&images, 2);

        images.trim();
        let kept: Vec<_> = images
            .held
            .borrow()
            .items
            .iter()
            .map(|((source, _), _)| source.clone())
            .collect();
        assert_eq!(kept.len(), 2);
        assert!(!kept.contains(&source));
    }

    #[test]
    fn a_picture_has_a_key_of_its_own_per_place_and_per_size() {
        let entry = |index| Source::Entry {
            session: 1,
            entry: 2,
            index,
        };
        let ids = [
            id_of(&(entry(0), Size::Full)),
            id_of(&(entry(0), Size::Thumb)),
            id_of(&(entry(1), Size::Full)),
            id_of(&(Source::Upload { path: "/a".into() }, Size::Full)),
        ];
        for (at, id) in ids.iter().enumerate() {
            assert!(ids[..at].iter().all(|other| other != id), "{at}");
        }
        assert_eq!(ids[0], id_of(&(entry(0), Size::Full)));
        assert_eq!(entry(3).url(), "/api/entry-image?session=1&entry=2&index=3");
        assert_eq!(
            Source::Upload {
                path: "/tmp/a b.png".into()
            }
            .url(),
            "/api/uploads?path=%2Ftmp%2Fa%20b.png"
        );
    }
}
