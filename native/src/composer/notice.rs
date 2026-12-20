//! A line said outside the transcript, as a toast (`rune-kit`'s `Toast`, where web hand-builds one): a failed
//! take-back of a queued message, where an edited message went, and what extensions say. It goes by itself.
//! One toast at a time; a new one replaces it.
// shortcut: web stacks them; add a list when two at once matter.

use std::rc::Rc;

use rune::{El, Tx, WakeKey, icon};
use rune_kit::{Toast, ToastRegion};

use crate::State;
use crate::stream::open;
use crate::theme::SM;
use crate::ui::icons::{CIRCLE_ALERT, CIRCLE_CHECK, INFO, TRIANGLE_ALERT};

/// Wakes `poll` when the notice is due to go.
const NOTICE: WakeKey = WakeKey::new(3);
/// `Toast`'s own width, which centring needs to know.
const WIDTH: f32 = 320.0;
/// Seconds a notice stays, as web's sonner: 3, and 6 for one that is about a session.
const STAYS: f64 = 3.0;
const SESSION_STAYS: f64 = 6.0;
/// Where it floats above the bottom edge of the window, sonner's offset.
const OFFSET: f32 = 24.0;
/// Where a session's toast sits: 60 points under the top (below the panel headers) and 24 from the right.
const TOP: f32 = 60.0;
const RIGHT: f32 = 24.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Error,
    /// Something to know, not a failure: web's `toast.warning`.
    Warn,
    Info,
    Success,
}

/// What a toast's button does.
type Run = Rc<dyn Fn(&mut State, &mut Tx)>;

/// A button on the toast: its label, and what it does.
pub struct Action {
    label: String,
    run: Run,
}

pub struct Notice {
    tone: Tone,
    text: String,
    /// Web's sonner `action`: "Undo" on an archived session.
    action: Option<Action>,
    /// The line under the title, which only a session's toast has.
    description: Option<String>,
    /// The session a press on the toast opens: it is that session's own toast.
    opens: Option<u64>,
    /// On `Tx::clock`.
    until: f64,
}

impl Notice {
    #[cfg(test)]
    pub fn said(&self) -> (Tone, &str) {
        (self.tone, &self.text)
    }

    /// What the toast's button does.
    #[cfg(test)]
    pub fn action_for_test(&self) -> Option<Run> {
        self.action.as_ref().map(|action| Rc::clone(&action.run))
    }

    #[cfg(test)]
    pub fn opens(&self) -> Option<u64> {
        self.opens
    }
}

/// Says `text`, in place of what was said before.
pub fn say(s: &mut State, tx: &mut Tx, tone: Tone, text: impl Into<String>) {
    set(s, tx, tone, text.into(), None, None, STAYS);
}

/// Says `text` with a button, for `seconds`: the archive's "Undo".
pub fn say_with_action(
    s: &mut State,
    tx: &mut Tx,
    tone: Tone,
    text: impl Into<String>,
    seconds: f64,
    label: impl Into<String>,
    run: impl Fn(&mut State, &mut Tx) + 'static,
) {
    set(s, tx, tone, text.into(), None, None, seconds);
    if let Some(notice) = &mut s.notice {
        notice.action = Some(Action {
            label: label.into(),
            run: Rc::new(run),
        });
    }
}

/// Says one session's own toast: `title` is the session's, `description` the line under it, and a press opens it.
pub fn say_session(
    s: &mut State,
    tx: &mut Tx,
    tone: Tone,
    session: u64,
    title: String,
    description: Option<String>,
) {
    set(
        s,
        tx,
        tone,
        title,
        description,
        Some(session),
        SESSION_STAYS,
    );
}

fn set(
    s: &mut State,
    tx: &mut Tx,
    tone: Tone,
    text: String,
    description: Option<String>,
    opens: Option<u64>,
    stays: f64,
) {
    let until = tx.clock() + stays;
    s.notice = Some(Notice {
        tone,
        text,
        action: None,
        description,
        opens,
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
/// bottom `inset` the window gives up (the home indicator, the keyboard). A session's own sits at the top
/// right, below the `top` inset.
pub fn view(s: &State, window_width: f32, top: f32, inset: f32) -> Option<El> {
    let notice = s.notice.as_ref()?;
    let t = &s.theme;
    let (mark, tone) = match notice.tone {
        Tone::Error => (&CIRCLE_ALERT, t.danger),
        Tone::Warn => (&TRIANGLE_ALERT, t.warn),
        Tone::Info => (&INFO, t.info),
        Tone::Success => (&CIRCLE_CHECK, t.ok),
    };
    let mut toast = Toast::new("notice", notice.text.clone())
        .lead(icon(mark, 16.0).color(tone))
        .role(match notice.tone {
            Tone::Error => "alert",
            Tone::Warn | Tone::Info | Tone::Success => "status",
        })
        .wrap_title(true)
        .on_close(|s: &mut State| s.notice = None);
    if let Some(description) = &notice.description {
        toast = toast.description(description.clone());
    }
    if let Some(action) = &notice.action {
        let run = Rc::clone(&action.run);
        toast = toast.action(
            t.kit(),
            &action.label,
            false,
            move |s: &mut State, tx: &mut Tx| {
                s.notice = None;
                run(s, tx);
            },
        );
    }
    let mut toast = toast.build(t.kit());
    if let Some(session) = notice.opens {
        // Web's whole toast is the link, whichever part is pressed.
        toast = toast
            .focusable(true)
            .keyboard_focus_only()
            .press_on_return()
            .on_press(move |s: &mut State| {
                s.notice = None;
                open(s, session);
            });
    }
    let centred = ((window_width - WIDTH) / 2.0).max(0.0);
    let region = match notice.opens {
        Some(_) if window_width >= SM => {
            ToastRegion::new().pin(None, Some(TOP + top), Some(RIGHT), None)
        }
        Some(_) => ToastRegion::new().pin(Some(centred), Some(TOP + top), None, None),
        None => ToastRegion::new().pin(Some(centred), None, None, Some(OFFSET + inset)),
    };
    Some(region.toast(toast).build(t.kit()))
}
