//! Unsent text per session, as web's `sdk/composer.ts` keeps it: in memory, gone with the app. The
//! open session's is the field itself; a session left puts its text here and takes it back on return.

use std::collections::HashMap;

use rune::TextEdit;

#[derive(Default)]
pub struct Drafts(HashMap<u64, String>);

impl Drafts {
    pub fn of(&self, session: u64) -> &str {
        self.0.get(&session).map_or("", String::as_str)
    }

    /// An empty draft is none, as web's `setComposerDraft` deletes it.
    pub fn set(&mut self, session: u64, text: &str) {
        if text.is_empty() {
            self.0.remove(&session);
        } else {
            self.0.insert(session, text.to_owned());
        }
    }
}

/// The field leaves `from` (if there was one) for `to`: its text is kept for `from`, and `to`'s comes back
/// with the caret at its end, as a textarea mounted with a value has it.
pub fn switch(drafts: &mut Drafts, field: &mut TextEdit, from: Option<u64>, to: u64) {
    if let Some(from) = from {
        drafts.set(from, &field.text);
    }
    field.replace_text(drafts.of(to));
    field.set_caret(field.text.len());
}

/// The field leaves `from` for no session, as the home page: its text is kept for when `from` opens again.
pub fn leave(drafts: &mut Drafts, field: &mut TextEdit, from: u64) {
    drafts.set(from, &field.text);
    field.clear();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_session_keeps_its_own_draft_across_switches() {
        let mut drafts = Drafts::default();
        let mut field = TextEdit::default();
        switch(&mut drafts, &mut field, None, 1);
        field.insert("for the first");
        switch(&mut drafts, &mut field, Some(1), 2);
        assert_eq!(field.text, "");
        field.insert("for the second");
        switch(&mut drafts, &mut field, Some(2), 1);
        assert_eq!(field.text, "for the first");
        assert_eq!(field.range(), (13, 13), "the caret is where typing goes on");
        switch(&mut drafts, &mut field, Some(1), 2);
        assert_eq!(field.text, "for the second");
        field.clear();
        switch(&mut drafts, &mut field, Some(2), 3);
        assert_eq!(drafts.of(2), "", "a cleared draft is not kept");
        assert_eq!(drafts.of(1), "for the first");
    }
}
