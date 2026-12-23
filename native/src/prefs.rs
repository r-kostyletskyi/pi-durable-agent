//! What this client remembers between runs, in Rune's own prefs store: `prefs.json` in
//! `~/Library/Application Support/pi-durable-agent` on macOS and iOS (the app's sandbox there),
//! `%APPDATA%\pi-durable-agent` on Windows. Rune writes it atomically, moves a file it cannot
//! parse to `prefs.json.bad`, and starts empty, so a bad file is never fatal; a failed save is
//! dropped, since losing a preference costs less than stopping the app.
//! `RUNE_PREFS_DIR` moves the folder. What the composer remembers of messages sent is not here but in
//! `history.json` beside it (`composer::history`), so a send does not rewrite these.

use crate::diff::DiffLayout;
use crate::persist::Writer;
use crate::theme::Flavour;
use crate::width::Width;
use rune::WindowPlacement;

const APP_ID: &str = "pi-durable-agent";

/// `WindowPlacement` as a tuple the prefs store reads back: position, content size, scale, maximized, full
/// screen, and the frame a maximized window restores to.
type SavedPlacement = (
    (i32, i32),
    (u32, u32),
    f64,
    bool,
    bool,
    Option<((i32, i32), (u32, u32))>,
);

/// What was read when the app started, and the writer that keeps the file after. Reads are of the first and
/// only copy in memory, so nothing here waits on the disk but `open`, before the first frame.
pub struct Prefs {
    read: rune::prefs::Prefs,
    writer: Writer,
    /// What `set` wrote since start: `read` is the file as it was then.
    set_since: std::cell::RefCell<std::collections::HashMap<String, String>>,
}

impl Prefs {
    pub fn open() -> Self {
        Self::of(rune::prefs::Prefs::open(APP_ID))
    }

    fn of(read: rune::prefs::Prefs) -> Self {
        let writer = Writer::new(Self::store_beside(&read, None));
        Self {
            read,
            writer,
            set_since: Default::default(),
        }
    }

    /// Settings kept in this file: what a test of a file's survival uses.
    #[cfg(test)]
    pub fn at(file: &std::path::Path) -> Self {
        Self::of(rune::prefs::Prefs::at(file))
    }

    /// Keeps nothing on disk: what a test that must not touch the real file uses.
    #[cfg(test)]
    pub fn memory() -> Self {
        Self::of(rune::prefs::Prefs::memory())
    }

    /// A store of its own on the same file, or on `file` in the same folder; in memory when these prefs are.
    fn store_beside(read: &rune::prefs::Prefs, file: Option<&str>) -> rune::prefs::Prefs {
        read.path().map_or_else(rune::prefs::Prefs::memory, |path| {
            rune::prefs::Prefs::at(
                file.map_or_else(|| path.to_path_buf(), |file| path.with_file_name(file)),
            )
        })
    }

    /// Waits until what was set has been written: for the app's quit.
    pub fn flush(&self) {
        self.writer.flush();
    }

    /// An extension's setting: as the file held it at start, or as set since.
    pub fn get(&self, key: &str) -> Option<String> {
        self.set_since
            .borrow()
            .get(key)
            .cloned()
            .or_else(|| self.read.get::<String>(key))
    }

    pub fn set(&self, key: &str, value: String) {
        self.set_since
            .borrow_mut()
            .insert(key.to_owned(), value.clone());
        self.writer.set(key, value);
    }

    pub fn flavour(&self) -> Flavour {
        self.read
            .get::<String>("flavour")
            .and_then(|name| Flavour::from_name(&name))
            .unwrap_or_default()
    }

    pub fn set_flavour(&self, flavour: Flavour) {
        self.writer.set("flavour", flavour.name().to_owned());
    }

    /// How wide the conversation's column is: comfortable unless `width` says another, as web's `width`.
    pub fn width(&self) -> Width {
        self.read
            .get::<String>("width")
            .and_then(|name| Width::from_name(&name))
            .unwrap_or_default()
    }

    pub fn set_width(&self, width: Width) {
        self.writer.set("width", width.name().to_owned());
    }

    pub fn set_diff_layout(&self, layout: DiffLayout) {
        self.writer.set("diff_layout", layout.name().to_owned());
    }

    /// How an edit's diff is laid out: unified unless `diff_layout` says `split`, as web's `diff-layout`.
    pub fn diff_layout(&self) -> DiffLayout {
        self.read
            .get::<String>("diff_layout")
            .and_then(|name| DiffLayout::from_name(&name))
            .unwrap_or_default()
    }

    /// The session open when the app last ran, as web's `localStorage` `session`.
    pub fn last_session(&self) -> Option<u64> {
        self.read.get("last_session")
    }

    /// Queued for the writer thread: `Prefs::set` fsyncs, which a frame must not wait for.
    pub fn set_last_session(&self, id: u64) {
        self.writer.set("last_session", id);
    }

    /// The sidebar's width in points as the person last dragged it, web's `localStorage` `sidebarWidth`.
    pub fn sidebar_width(&self) -> Option<f32> {
        self.read
            .get::<u64>("sidebar_width")
            .map(|width| width as f32)
    }

    /// Whole points, as web stores them; queued like the rest.
    pub fn set_sidebar_width(&self, width: f32) {
        self.writer.set("sidebar_width", width.round() as u64);
    }

    /// Whether the sidebar is folded to its rail, web's `sidebarCollapsed`.
    pub fn sidebar_collapsed(&self) -> bool {
        self.read.get("sidebar_collapsed").unwrap_or(false)
    }

    /// How many sessions each folder was opened to, web's `sidebarFolderShown`; a value that is not a map of
    /// numbers is no reason to lose the sidebar.
    pub fn folder_shown(&self) -> std::collections::HashMap<String, usize> {
        self.read
            .get::<String>("folder_shown")
            .and_then(|json| serde_json::from_str(&json).ok())
            .unwrap_or_default()
    }

    pub fn set_folder_shown(&self, shown: &std::collections::HashMap<String, usize>) {
        if let Ok(json) = serde_json::to_string(shown) {
            self.writer.set("folder_shown", json);
        }
    }

    pub fn set_sidebar_collapsed(&self, collapsed: bool) {
        self.writer.set("sidebar_collapsed", collapsed);
    }

    /// Where the window was and how big when it last moved or resized: where it reopens.
    pub fn window_placement(&self) -> Option<WindowPlacement> {
        self.read.get::<SavedPlacement>("window").map(
            |(position, content_size, scale, maximized, full_screen, restore)| WindowPlacement {
                position,
                content_size,
                scale,
                maximized,
                full_screen,
                restore,
                ..WindowPlacement::default()
            },
        )
    }

    /// Queued: a drag reports a placement every idle turn, and the writer keeps only the last.
    pub fn set_window_placement(&self, placement: WindowPlacement) {
        let saved: SavedPlacement = (
            placement.position,
            placement.content_size,
            placement.scale,
            placement.maximized,
            placement.full_screen,
            placement.restore,
        );
        self.writer.set("window", saved);
    }

    /// Another store in the same folder, for what grows (`history.json`): rewriting `prefs.json` on every
    /// send would carry it along. In memory when these prefs are.
    pub fn sibling(&self, file: &str) -> rune::prefs::Prefs {
        Self::store_beside(&self.read, Some(file))
    }

    /// Replaces the built-in address of the server on this machine.
    pub fn local_url(&self) -> Option<String> {
        self.read.get("local_url")
    }

    /// Replaces the built-in address of the server reached from elsewhere. An empty one is kept: it says
    /// there is none, where no key leaves the built-in one in force.
    pub fn remote_url(&self) -> Option<String> {
        self.read.get("remote_url")
    }

    pub fn set_local_url(&self, url: &str) {
        self.writer.set("local_url", url.to_owned());
    }

    pub fn set_remote_url(&self, url: &str) {
        self.writer.set("remote_url", url.to_owned());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_corrupt_file_gives_defaults_and_a_saved_session_comes_back() {
        let dir = std::env::temp_dir().join(format!("pi-durable-prefs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("prefs.json");
        std::fs::write(&file, "{ not json").unwrap();

        let mut prefs = Prefs::at(&file);
        assert_eq!(prefs.flavour(), Flavour::Mocha);
        assert_eq!(prefs.last_session(), None);

        assert_eq!(prefs.diff_layout(), DiffLayout::Unified);
        // A setting another process wrote: the writer's `set` reloads the file, so it keeps it.
        prefs.read.set("diff_layout", &"split".to_owned()).unwrap();
        prefs.set_last_session(7);
        prefs.flush();
        let again = Prefs::at(&file);
        assert_eq!(again.last_session(), Some(7));
        assert_eq!(again.diff_layout(), DiffLayout::Split);
        assert_eq!(again.window_placement(), None);

        let placement = WindowPlacement {
            position: (-1200, 40),
            content_size: (2400, 1600),
            scale: 2.0,
            maximized: true,
            restore: Some(((10, 20), (800, 600))),
            ..WindowPlacement::default()
        };
        again.set_window_placement(placement);
        again.flush();
        assert_eq!(Prefs::at(&file).window_placement(), Some(placement));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
