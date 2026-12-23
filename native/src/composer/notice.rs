//! A line said outside the transcript, as a toast in web's look (`components/ui/sonner.tsx`): a failed take-back of
//! a queued message, where an edited message went, and what extensions say. It goes by itself. One toast at a time;
//! a new one replaces it. The surface is drawn here on `rune-kit`'s headless `Toast`: the kit's own is rounded and
//! filled with its layer colour, neither of which it lets a caller change.
// shortcut: web stacks them; add a list when two at once matter.

use std::rc::Rc;

use rune::{Edge, El, Spring, Transition, Tx, WakeKey, col, icon, row, text};
use rune_kit::ToastRegion;
use rune_kit::headless::Toast;

use crate::State;
use crate::stream::open;
use crate::theme::{SM, text as type_, text::medium};
use crate::ui::icons::{CIRCLE_ALERT, CIRCLE_CHECK, INFO, TRIANGLE_ALERT, X};

/// Wakes `poll` when the notice is due to go.
const NOTICE: WakeKey = WakeKey::new(3);
/// Sonner's `--width`.
const WIDTH: f32 = 356.0;
/// Sonner's `mobileOffset` either side, where the window is narrower than a toast and both margins.
const MARGIN: f32 = 16.0;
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
    let width = WIDTH.min(window_width - 2.0 * MARGIN);
    let mut words = col().grow(1.0).min_w(0.0).child(
        text(notice.text.clone())
            .font(medium(type_::META))
            .color(t.ink)
            .wrap(),
    );
    if let Some(description) = &notice.description {
        words = words.child(
            text(description.clone())
                .font(type_::META)
                .color(t.muted)
                .wrap()
                .mt(2.0),
        );
    }
    // Web's `px-4 py-3`, with `pr-10` kept for the close button that sits in the corner.
    let mut body = row()
        .w(width)
        .pl(16.0)
        .pr(40.0)
        .py(12.0)
        .gap(12.0)
        .center_y()
        .fill(t.panel)
        .border(1.0, t.edge)
        .child(icon(mark, 16.0).color(tone))
        .child(words);
    if let Some(action) = &notice.action {
        let run = Rc::clone(&action.run);
        body = body.child(
            text(action.label.clone())
                .font(medium(type_::META))
                .color(t.accent)
                .fill(t.raised)
                .px(8.0)
                .py(6.0)
                .key("notice/action")
                .role("button")
                .label(action.label.clone())
                .focusable(true)
                .keyboard_focus_only()
                .press_on_return()
                .on_press(move |s: &mut State, tx: &mut Tx| {
                    s.notice = None;
                    run(s, tx);
                }),
        );
    }
    body = body.child(
        close_button(t)
            .pin(None, Some(8.0), Some(8.0), None)
            .on_press(|s: &mut State| s.notice = None),
    );
    let mut toast = Toast::new("notice")
        .role(match notice.tone {
            Tone::Error => "alert",
            Tone::Warn | Tone::Info | Tone::Success => "status",
        })
        .label(notice.text.clone())
        .content(t.float(body))
        .build()
        .transition(Transition::move_edge(Edge::Bottom))
        .motion(Spring::new(0.28, 0.0));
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
    let centred = ((window_width - width) / 2.0).max(0.0);
    let region = match notice.opens {
        Some(_) if window_width >= SM => {
            ToastRegion::new().pin(None, Some(TOP + top), Some(RIGHT), None)
        }
        Some(_) => ToastRegion::new().pin(Some(centred), Some(TOP + top), None, None),
        None => ToastRegion::new().pin(Some(centred), None, None, Some(OFFSET + inset)),
    };
    Some(region.toast(toast).build(t.kit()))
}

/// Web's close button: `size-6` in the corner, a muted `X` that lights `raised` under the pointer.
fn close_button(t: &crate::theme::Theme) -> El {
    rune::el()
        .key("notice/close")
        .role("button")
        .label("Close")
        .size(24.0, 24.0)
        .center()
        .hover_fill(t.raised)
        .focusable(true)
        .keyboard_focus_only()
        .press_on_return()
        .child(icon(&X, 14.0).color(t.muted))
}
