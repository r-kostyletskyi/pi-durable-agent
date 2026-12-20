//! What an extension's native half (`extensions/<name>/native/`) builds against: the lists it adds
//! itself to with `register!`. The app links every such crate (`native/build.rs`) and draws a list's
//! items only while the server says their folder is on.

pub use rune;
pub use rune_register::{Part, register};
pub use serde_json;

use rune::{El, Icon};

/// What a status item is drawn for: web's `StatusItemProps`, as far as a native half reads it.
pub struct StatusCx {
    /// The open session; `None` on the home page.
    pub session: Option<u64>,
}

/// One item an extension adds to a place of the status bar (web's `StatusItem`).
#[derive(Clone, Copy)]
pub struct StatusItem {
    pub id: &'static str,
    /// `start`, `center` or `end`, the places of a server field.
    pub slot: &'static str,
    /// Lower first among the items of a place; the folder decides among equals. Web's unset is `0`.
    pub order: i32,
    /// `None` draws nothing, as a web item that returns `null`.
    pub view: fn(&StatusCx) -> Option<El>,
}

/// The app's parts a tool view draws with.
pub struct ToolCx<'a> {
    /// Web's `CodeBlock`: `(code, lang)`, highlighted, under a header with the language and a copy button.
    pub code_block: &'a dyn Fn(&str, &str) -> El,
}

/// How one tool's call is drawn (web's `toolViews`).
#[derive(Clone, Copy)]
pub struct ToolView {
    pub tool: &'static str,
    /// The call's arguments, drawn in place of their JSON; `None` keeps the JSON.
    pub args: fn(&ToolCx<'_>, &serde_json::Value) -> Option<El>,
}

/// The icon of one tool's mark on the timeline, once its call is done (web's `tools`). A core tool keeps its own.
#[derive(Clone, Copy)]
pub struct ToolIcon {
    pub tool: &'static str,
    pub icon: &'static Icon,
}

rune_register::slice!(pub STATUS_ITEMS: StatusItem);
rune_register::slice!(pub TOOL_VIEWS: ToolView);
rune_register::slice!(pub TOOL_ICONS: ToolIcon);
