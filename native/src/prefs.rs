//! What this client remembers between runs, in Rune's own prefs store: `prefs.json` in
//! `~/Library/Application Support/pi-durable-agent` on macOS and iOS (the app's sandbox there),
//! `%APPDATA%\pi-durable-agent` on Windows. Rune writes it atomically, moves a file it cannot
//! parse to `prefs.json.bad`, and starts empty, so a bad file is never fatal; a failed save is
//! dropped, since losing a preference costs less than stopping the app.
//! `RUNE_PREFS_DIR` moves the folder. What the composer remembers of messages sent is not here but in
//! `history.json` beside it (`composer::history`), so a send does not rewrite these.

use crate::diff::DiffLayout;
use crate::theme::Flavour;

const APP_ID: &str = "pi-durable-agent";

pub struct Prefs(rune::prefs::Prefs);

impl Prefs {
    pub fn open() -> Self {
        Self(rune::prefs::Prefs::open(APP_ID))
    }

    /// Keeps nothing on disk: what a test that must not touch the real file uses.
    #[cfg(test)]
    pub fn memory() -> Self {
        Self(rune::prefs::Prefs::memory())
    }

    pub fn flavour(&self) -> Flavour {
        self.0
            .get::<String>("flavour")
            .and_then(|name| Flavour::from_name(&name))
            .unwrap_or_default()
    }

    /// How an edit's diff is laid out: unified unless `diff_layout` says `split`, as web's `diff-layout`.
    pub fn diff_layout(&self) -> DiffLayout {
        self.0
            .get::<String>("diff_layout")
            .and_then(|name| DiffLayout::from_name(&name))
            .unwrap_or_default()
    }

    /// The session open when the app last ran, as web's `localStorage` `session`.
    pub fn last_session(&self) -> Option<u64> {
        self.0.get("last_session")
    }

    pub fn set_last_session(&mut self, id: u64) {
        let _ = self.0.set("last_session", &id);
    }

    /// Another store in the same folder, for what grows (`history.json`): rewriting `prefs.json` on every
    /// send would carry it along. In memory when these prefs are.
    pub fn sibling(&self, file: &str) -> rune::prefs::Prefs {
        self.0
            .path()
            .map_or_else(rune::prefs::Prefs::memory, |path| {
                rune::prefs::Prefs::at(path.with_file_name(file))
            })
    }

    /// Replaces the built-in address of the server on this machine.
    pub fn local_url(&self) -> Option<String> {
        self.0.get("local_url")
    }

    /// Replaces the built-in address of the server reached from elsewhere.
    pub fn remote_url(&self) -> Option<String> {
        self.0.get("remote_url")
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

        let mut prefs = Prefs(rune::prefs::Prefs::at(&file));
        assert_eq!(prefs.flavour(), Flavour::Mocha);
        assert_eq!(prefs.last_session(), None);

        assert_eq!(prefs.diff_layout(), DiffLayout::Unified);
        prefs.0.set("diff_layout", &"split".to_owned()).unwrap();
        prefs.set_last_session(7);
        let again = Prefs(rune::prefs::Prefs::at(&file));
        assert_eq!(again.last_session(), Some(7));
        assert_eq!(again.diff_layout(), DiffLayout::Split);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
