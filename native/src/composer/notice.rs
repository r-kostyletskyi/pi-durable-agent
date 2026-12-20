//! A line the composer says outside the transcript, as a toast (`rune-kit`'s `Toast`, where web hand-builds
//! one): a failed take-back of a queued message, and where an edited message went. It goes by itself.

use rune::{El, Tx, WakeKey, icon};
use rune_kit::{Toast, ToastRegion};

use crate::State;
use crate::ui::icons::{CIRCLE_ALERT, INFO, TRIANGLE_ALERT};

/// Wakes `poll` when the notice is due to go.
const NOTICE: WakeKey = WakeKey::new(3);
/// `Toast`'s own width, which centring needs to know.
const WIDTH: f32 = 320.0;
/// Seconds a notice stays, as web's sonner.
const STAYS: f64 = 3.0;
/// Where it floats above the bottom edge of the window, sonner's offset.
const OFFSET: f32 = 24.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Error,
    /// Something to know, not a failure: web's `toast.warning`.
    Warn,
    Info,
}

pub struct Notice {
    tone: Tone,
    text: String,
    /// On `Tx::clock`.
    until: f64,
}

impl Notice {
    #[cfg(test)]
    pub fn said(&self) -> (Tone, &str) {
        (self.tone, &self.text)
    }
}

/// Says `text`, in place of what was said before.
pub fn say(s: &mut State, tx: &mut Tx, tone: Tone, text: impl Into<String>) {
    let until = tx.clock() + STAYS;
    s.notice = Some(Notice {
        tone,
        text: text.into(),
        until,
    });
    tx.wake_at_key(NOTICE, until);
}

/// Takes the notice away once it is due; true when it went.
pub fn expire(s: &mut State, tx: &mut Tx) -> bool {
    match &s.notice {
        Some(notice) if tx.clock() >= notice.until => {
            s.notice = None;
            true
        }
        Some(notice) => {
            tx.wake_at_key(NOTICE, notice.until);
            false
        }
        None => false,
    }
}

/// The toast, at the bottom of the window and in the middle of it, where web's host puts them, above the
/// bottom `inset` the window gives up (the home indicator, the keyboard).
pub fn view(s: &State, window_width: f32, inset: f32) -> Option<El> {
    let notice = s.notice.as_ref()?;
    let t = &s.theme;
    let (mark, tone) = match notice.tone {
        Tone::Error => (&CIRCLE_ALERT, t.danger),
        Tone::Warn => (&TRIANGLE_ALERT, t.warn),
        Tone::Info => (&INFO, t.info),
    };
    let toast = Toast::new("notice", notice.text.clone())
        .lead(icon(mark, 16.0).color(tone))
        .role(match notice.tone {
            Tone::Error => "alert",
            Tone::Warn | Tone::Info => "status",
        })
        .wrap_title(true)
        .on_close(|s: &mut State| s.notice = None)
        .build(t.kit());
    let left = ((window_width - WIDTH) / 2.0).max(0.0);
    let region = ToastRegion::new().pin(Some(left), None, None, Some(OFFSET + inset));
    Some(region.toast(toast).build(t.kit()))
}
