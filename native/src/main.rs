//! The native client: the server's live session list beside the conversation, as the web shell lays
//! them out.
//! `cargo run` opens it; `cargo run -- --snap target/window.png --scene sample` renders it headless
//! (`--size 390x844` for a phone's width, `--scene drawer` for its open session list).

#![forbid(unsafe_code)]
// A GUI app on Windows: without it the .exe also opens an empty console window.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod api;
mod composer;
mod conversation;
mod diff;
mod extensions;
mod failure;
mod folders;
mod fuzzy;
mod images;
mod paging;
mod persist;
mod prefs;
mod protocol;
mod quote;
mod saver;
mod scenes;
mod shell;
mod sse;
mod state;
mod step_summary;
mod stream;
#[cfg(test)]
mod stub;
mod transcript;
mod turns;
mod ui;
mod width;

use pi_durable_agent_native_sdk::{format, theme};
use rune::{App, AppSpec, Chrome, Tx, WakeKey};
use state::State;
use ui::lightbox;

/// Wakes `poll` when a copy button's check mark is due to go.
const COPIED: WakeKey = WakeKey::new(2);

/// Wakes `poll` at the next second while a run goes on, so the clocks the transcript shows tick, and at the next
/// minute while a list that says "5m" or "2h" is on screen.
const CLOCK: WakeKey = WakeKey::new(1);

/// How long the times on screen hold: a second for the clocks of a run, a minute for the ages in a list, and
/// none (nothing to tick) when nothing on screen shows a time.
fn tick(s: &State) -> Option<f64> {
    if s.conversation.live.busy {
        Some(1000.0)
    } else if s.current.is_none() || s.shell.working.is_open() {
        Some(60_000.0)
    } else {
        None
    }
}

/// The `Tx::clock` second at which the next `unit`-millisecond boundary of the wall time falls. It is the same
/// second however often it is asked for, so asking again does not push the wake out.
fn next_boundary(epoch: f64, now: f64, unit: f64) -> f64 {
    ((now / unit).floor() + 1.0) * unit / 1000.0 - epoch / 1000.0
}

fn poll(s: &mut State, now: f64, tx: &mut Tx) -> bool {
    let mut changed = stream::answers(s, tx);
    shell::check_seen(s);
    changed |= shell::sessions::poll(s, tx);
    changed |= composer::notice::expire(s, tx);
    changed |= extensions::poll(s, tx);
    shell::folder_picker::offer(s);
    // A picture that arrived is held under the bound, and the viewer can size the one it shows.
    s.images.trim();
    changed |= lightbox::sized(s);
    if s.lightbox.is_some() {
        changed |= s.zoom.poll(now, tx);
    }
    if let Some(copied) = &s.copied {
        if tx.clock() >= copied.until {
            s.copied = None;
            changed = true;
        } else {
            tx.wake_at_key(COPIED, copied.until);
        }
    }
    let now = s.epoch + tx.clock() * 1000.0;
    match tick(s) {
        Some(unit) => {
            changed |= (now / unit).floor() != (s.now / unit).floor();
            tx.wake_at_key(CLOCK, next_boundary(s.epoch, now, unit));
        }
        None => tx.cancel_wake(CLOCK),
    }
    // Kept current while nothing ticks, so a list opened later does not show the age it had.
    s.now = now;
    changed
}

fn main() {
    // Metal starts on its own thread while the fonts and prefs below load; Rune would wait for its event loop.
    rune::prewarm_gpu();
    // Process-wide, so before the first window shapes any text.
    for font in theme::MONO_FONTS {
        rune::text::add_static_font(font);
    }
    let mut spec = AppSpec::new("pi-durable-agent", (1100.0, 720.0), State::new, shell::view);
    spec.families = (theme::SANS, theme::MONO);
    spec.scenes = &[
        ("sample", scenes::sample),
        ("tools", scenes::tools),
        ("split", scenes::split),
        ("quote", scenes::quote),
        ("modes", scenes::modes),
        ("queue", scenes::queue),
        ("retry", scenes::retry),
        ("script", scenes::script),
        ("attach", scenes::attach),
        ("attach-menu", scenes::attach_menu),
        ("drop", scenes::drop),
        ("notice", scenes::notice),
        ("slash", scenes::slash),
        ("mention", scenes::mention),
        ("picker", scenes::picker),
        ("picker-all", scenes::picker_all),
        ("older", scenes::sample_older),
        ("loading", scenes::sample_loading),
        ("drawer", scenes::sample_drawer),
        ("home", scenes::home),
        ("folders", scenes::folders),
        ("row-menu", scenes::row_menu),
        ("folder-menu", scenes::folder_menu),
        ("rename", scenes::rename),
        ("delete", scenes::delete),
        ("search", scenes::search),
        ("undo", scenes::undo),
        ("folder-picker", scenes::folder_picker),
        ("status", scenes::status),
        ("working", scenes::working),
        ("collapsed", scenes::collapsed),
        ("resized", scenes::resized),
        ("alert", scenes::alert),
        ("settings", scenes::settings),
        ("extensions", scenes::extensions),
        ("extensions-found", scenes::extensions_found),
        ("appearance", scenes::appearance),
        ("appearance-latte", scenes::appearance_latte),
        ("server", scenes::server),
        ("latte", scenes::sample_latte),
    ];
    spec.setup = Some(|s: &mut State, waker| {
        s.settings.extensions.listed.set_waker(waker.clone());
        s.sent.set_waker(waker.clone());
        s.stopped.set_waker(waker.clone());
        s.skills.set_waker(waker.clone());
        s.project_files.set_waker(waker.clone());
        s.models.set_waker(waker.clone());
        s.agent.set_waker(waker.clone());
        s.commanded.set_waker(waker.clone());
        s.created.set_waker(waker.clone());
        s.older.set_waker(waker.clone());
        s.images.set_waker(waker.clone());
        s.waker = Some(waker);
    });
    spec.poll = Some(poll);
    // Only the headers' `.window_drag()` move and zoom the window: with AppKit's titlebar band dragging too, a
    // double click there zoomed twice, out and straight back.
    let app = App::new(spec)
        .chrome(Chrome {
            drag_regions: true,
            ..Chrome::DEFAULT
        })
        .on_ime(extensions::ime)
        .on_key_capture(extensions::key)
        // A minimised window's frame is not one to reopen at.
        .on_placement(|s: &mut State, placement, _| {
            if !placement.minimized {
                s.prefs.set_window_placement(placement);
            }
            false
        });
    let app = match prefs::Prefs::open().window_placement() {
        Some(placement) => app.window_placement(placement),
        None => app,
    };
    let handle = app.handle();
    app.on_ready(move |_| {
        handle.update(|s, tx| {
            // The window's own chrome (title bar, scroll bars) follows the flavour, not the system.
            tx.set_color_scheme(s.theme.flavour.color_scheme());
            stream::follow_list(s);
            shell::read_layout(s);
            // The native halves draw only for folders the list says are on.
            shell::settings::read_extensions(s);
        })
    })
    // Quitting must not lose the last write the writers have queued: this waits for them, once. That is the prefs
    // and the history, and the layout and the favourites that are on their way to the server.
    .on_close(|s: &mut State, _| {
        s.prefs.flush();
        s.history.flush();
        s.sessions.close();
    })
    .run();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prefs::Prefs;

    #[test]
    fn times_tick_only_where_one_is_shown_and_wake_at_the_next_boundary() {
        let mut s = State::with(Prefs::memory());
        s.current = Some(1);
        assert_eq!(tick(&s), None, "a conversation with no run shows no age");
        s.shell.working.open();
        assert_eq!(tick(&s), Some(60_000.0));
        s.shell.working.close();
        s.current = None;
        assert_eq!(tick(&s), Some(60_000.0), "the home page lists ages");
        s.current = Some(1);
        s.conversation.live.busy = true;
        assert_eq!(tick(&s), Some(1000.0));

        let epoch = 1_750_000_800_000.0; // a whole minute of wall time
        // 112.5 s in, the next minute is at 120 s.
        assert_eq!(next_boundary(epoch, epoch + 112_500.0, 60_000.0), 120.0);
        assert_eq!(next_boundary(epoch, epoch + 100_500.0, 1000.0), 101.0);
        // Asked again a moment later, the same second.
        assert_eq!(
            next_boundary(epoch, epoch + 100_900.0, 1000.0),
            next_boundary(epoch, epoch + 100_500.0, 1000.0)
        );
    }
}
