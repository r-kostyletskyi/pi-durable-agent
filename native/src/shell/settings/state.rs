//! What the settings sheet and the dialogs behind its buttons keep.

use rune::TextEdit;

use super::{extensions::Extensions, server::Addresses};

#[derive(Default)]
pub struct Settings {
    pub extensions: Extensions,
    /// The Extensions dialog, while it is open, with what is typed in its search.
    pub finder: Option<TextEdit>,
    /// The Appearance dialog is open.
    pub appearance: bool,
    pub addresses: Addresses,
}
