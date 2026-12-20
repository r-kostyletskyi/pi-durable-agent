//! What the shell, the transcript and the composer share: web's `ui/`.

pub mod attachments;
pub mod code_block;
pub mod dialog;
pub mod diff;
pub mod icons;
pub mod lightbox;
pub mod markdown;
pub mod match_text;
pub mod quote;
pub mod state_mark;
pub mod status_field;
pub mod text_button;

// Moved to the SDK, so the extensions' native halves draw the same buttons.
pub use pi_durable_agent_native_sdk::icon_button;
