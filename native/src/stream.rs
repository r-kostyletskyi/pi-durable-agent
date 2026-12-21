//! The streams that feed the state: the session list for as long as the app runs and the open session's
//! events, and what the background work answers (uploads, withdrawals), taken by `poll` on the UI thread.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use rune::Tx;
use rune::machine::Attempt;

use crate::api::Servers;
use crate::composer::completion::Completion;
use crate::composer::send_modes::{self, SendMode};
use crate::conversation::Conversation;
use crate::protocol::{ClientHistory, ServerEvent, SessionsEvent};
use crate::shell::{self, alert};
use crate::state::Status;
use crate::{State, api, composer, protocol, ui};

/// What the threads hand the UI thread: each stream frame tagged by the stream it came from, and the answers
/// of uploads and withdrawals, which name their session and are applied whichever session is open.
pub enum Frame {
    List(Result<SessionsEvent, String>),
    Session(u64, ServerEvent),
    Uploaded {
        session: u64,
        key: u64,
        result: Result<protocol::UploadedFile, composer::attachments::Failure>,
    },
    Withdrawn {
        session: u64,
        item: protocol::ClientQueued,
        edit: bool,
        answer: Result<String, String>,
    },
    /// What a `background` call answered, to be told to the state: whether it changed what is on screen.
    Then(Then),
}

pub type Then = Box<dyn FnOnce(&mut State, &mut Tx) -> bool + Send>;

/// Runs `work` against the server on a thread of its own, then `then` with its answer on the UI thread, whichever
/// session is open: `then` checks that what it answers for is still what is on screen.
pub fn background<T: Send + 'static>(
    s: &State,
    work: impl FnOnce(&Servers) -> T + Send + 'static,
    then: impl FnOnce(&mut State, &mut Tx, T) -> bool + Send + 'static,
) {
    let (servers, outbox, waker) = (s.servers.clone(), s.outbox.clone(), s.waker.clone());
    std::thread::spawn(move || {
        let answer = work(&servers);
        let frame = Frame::Then(Box::new(move |s, tx| then(s, tx, answer)));
        if outbox.send(frame).is_ok()
            && let Some(wake) = waker
        {
            wake();
        }
    });
}

/// Opens a session: its transcript replaces the one on screen, from a stream of its own.
pub fn open(s: &mut State, id: u64) {
    s.shell.drawer.close();
    if s.current == Some(id) {
        return;
    }
    composer::switch(&mut s.drafts, &mut s.draft, s.current, id);
    reset_composer(s);
    s.current = Some(id);
    s.prefs.set_last_session(id);
    s.last_session = Some(id);
    reset_transcript(s);
    if s.waker.is_none() {
        return;
    }
    composer::completion::fetch(s, id);
    follow_session(s, id);
}

/// Starts the stream of session `id`; one already following another is stopped first.
fn follow_session(s: &mut State, id: u64) {
    let Some(waker) = s.waker.clone() else { return };
    let stop = Arc::new(AtomicBool::new(false));
    if let Some(old) = s.stream.replace(stop.clone()) {
        old.store(true, Ordering::Relaxed);
    }
    let outbox = s.outbox.clone();
    api::follow(
        s.servers.clone(),
        format!("/api/events?session={id}"),
        stop,
        move |event: Result<ServerEvent, String>| {
            // A drop needs nothing here: the reconnect's `hello` brings the whole state back.
            if let Ok(event) = event
                && outbox.send(Frame::Session(id, event)).is_ok()
            {
                waker();
            }
        },
    );
}

/// Closes the open session for the home page: its draft is kept for when it opens again, and its stream stops.
pub fn leave(s: &mut State) {
    s.shell.drawer.close();
    let Some(from) = s.current.take() else { return };
    composer::leave(&mut s.drafts, &mut s.draft, from);
    reset_composer(s);
    reset_transcript(s);
}

/// Mode, menu, walk and opened message belong to the composer of a session, which web mounts anew; so do its
/// lists, fetched again, and its picker, shut.
fn reset_composer(s: &mut State) {
    s.mode = SendMode::default();
    s.modes_menu.close();
    s.walk = None;
    s.queue_open = None;
    s.completion = Completion::default();
    composer::model_menu::close(s);
    // The issue of the last send or stop belongs to the session it happened in, as web's reset state.
    s.composer_error = None;
}

/// Nothing of the transcript on screen outlives its session, nor does the stream that feeds it.
fn reset_transcript(s: &mut State) {
    s.conversation = Conversation::default();
    s.opened.clear();
    s.diffs.clear();
    s.awaiting.clear();
    s.lightbox = None;
    s.picked = None;
    s.copied = None;
    s.older.cancel();
    if let Some(stop) = s.stream.take() {
        stop.store(true, Ordering::Relaxed);
    }
}

/// Follows the session list for as long as the app runs; a stream already following it is stopped first.
pub fn follow_list(s: &mut State) {
    let Some(waker) = s.waker.clone() else { return };
    let stop = Arc::new(AtomicBool::new(false));
    if let Some(old) = s.list_stream.replace(stop.clone()) {
        old.store(true, Ordering::Relaxed);
    }
    let outbox = s.outbox.clone();
    api::follow(
        s.servers.clone(),
        "/api/sessions/events".to_owned(),
        stop,
        move |event| {
            if outbox.send(Frame::List(event)).is_ok() {
                waker();
            }
        },
    );
}

/// Stops both streams, for the moment between one server and the next.
pub fn stop(s: &mut State) {
    for flag in [s.list_stream.take(), s.stream.take()]
        .into_iter()
        .flatten()
    {
        flag.store(true, Ordering::Relaxed);
    }
}

/// Opens both streams again, on the server `s.servers` names now: the old ones are stopped first, so no
/// stream is left following the server that was. The transcript starts over from its new `hello`.
pub fn reconnect(s: &mut State) {
    s.connected = false;
    follow_list(s);
    if let Some(id) = s.current {
        reset_transcript(s);
        follow_session(s, id);
    }
}

/// Puts a fetched page of older entries in front of the transcript; false when it answered an
/// attempt no longer held, which changes nothing.
pub fn land(
    s: &mut State,
    tx: &mut Tx,
    attempt: Attempt,
    page: Result<ClientHistory, String>,
) -> bool {
    let Some(landed) = s.conversation.landed(attempt, page, tx.clock()) else {
        return false;
    };
    if let Some(row) = landed.keep {
        tx.keep_on_screen(row);
    }
    true
}

/// Takes what the background work answered: stream frames and sends.
pub fn answers(s: &mut State, tx: &mut Tx) -> bool {
    let mut changed = false;
    while let Ok(frame) = s.inbox.try_recv() {
        // Each frame says whether it changed what is on screen: an answer about a session that is not open,
        // or a chip taken out meanwhile, changes nothing.
        changed |= match frame {
            Frame::Session(session, ServerEvent::ExtensionNotice { notice })
                if s.current == Some(session) =>
            {
                alert::of_session(s, tx, &notice)
            }
            Frame::Session(session, event) if s.current == Some(session) => {
                s.conversation.apply(event);
                let busy = s.conversation.live.busy;
                s.mode = send_modes::settled(s.mode, busy);
                // The menu belongs to a run: it would pop open again on the next one.
                if !busy {
                    s.modes_menu.close();
                }
                true
            }
            Frame::Session(..) => false,
            Frame::Uploaded {
                session,
                key,
                result,
            } => s.files.settle(session, key, result) && s.current == Some(session),
            Frame::Withdrawn {
                session,
                item,
                edit,
                answer,
            } => composer::queued_actions::withdrawn(s, tx, session, &item, edit, &answer),
            Frame::Then(then) => then(s, tx),
            Frame::List(Ok(SessionsEvent::ExtensionNotice { notice })) => {
                // The first frame after a drop may be a notice: the bar's word still changes.
                let reconnected = !std::mem::replace(&mut s.connected, true);
                if reconnected {
                    shell::read_layout(s);
                }
                alert::of_list(s, tx, &notice) | reconnected
            }
            Frame::List(Ok(event)) => {
                // A stream that came back may have missed a layout change, and a first read may have failed.
                if !std::mem::replace(&mut s.connected, true) {
                    shell::read_layout(s);
                }
                let rows = s.rows.edit();
                *rows = protocol::with_sessions_event(std::mem::take(rows), event);
                s.status = Status::Ready;
                if let Some(id) = s.restore.take()
                    && s.current.is_none()
                    && s.rows.iter().any(|row| row.id == id)
                {
                    open(s, id);
                }
                true
            }
            Frame::List(Err(error)) => {
                let dropped = std::mem::take(&mut s.connected);
                // Rows already shown stay while the stream reconnects; only an empty list says why.
                if s.rows.is_empty() {
                    s.status = Status::Failed(error);
                    true
                } else {
                    dropped
                }
            }
        };
    }
    if let Some(answer) = s.settings.extensions.listed.take() {
        changed |= shell::settings::extensions_loaded(s, answer);
    }
    changed |= ui::diff::arrived(s);
    if let Some((attempt, page)) = s.older.take() {
        changed |= land(s, tx, attempt, page);
    }
    if let Some(answer) = s.sent.take() {
        match answer {
            Ok(sent) => composer::sent(s, sent),
            Err(error) => s.composer_error = Some(error),
        }
        changed = true;
    }
    if let Some(Err(error)) = s.stopped.take() {
        s.composer_error = Some(error);
        changed = true;
    }
    // The lists answer for the session they were asked for: another session's are not this one's.
    if let Some((session, Ok(skills))) = s.skills.take()
        && s.current == Some(session)
    {
        s.completion.set_skills(skills);
        changed = true;
    }
    if let Some((session, Ok(files))) = s.project_files.take()
        && s.current == Some(session)
    {
        s.completion.set_files(files);
        changed = true;
    }
    if let Some(answer) = s.models.take() {
        changed |= composer::model_menu::loaded(s, tx, answer);
    }
    if let Some(answer) = s.agent.take() {
        changed |= composer::model_menu::applied(s, tx, answer);
    }
    if let Some(answer) = s.commanded.take() {
        changed |= composer::commands::said(s, tx, answer);
    }
    if let Some(answer) = s.created.take() {
        match answer {
            Ok(id) => open(s, id),
            Err(_) => composer::notice::say(
                s,
                tx,
                composer::notice::Tone::Error,
                "Could not start a new session",
            ),
        }
        changed = true;
    }
    changed
}

#[cfg(test)]
mod tests;
