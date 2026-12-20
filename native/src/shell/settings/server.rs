//! The server: web's restart button, and what only a native client has, the two addresses it reaches the server
//! at (`local_url` and `remote_url` of the prefs, which stand in for the built-in ones). Saving them picks the
//! server again and opens both streams anew on it.

use rune::{Color, El, TextEdit, col, row, text};
use rune_kit::TextInput;

use super::{content, extensions};
use crate::api::{self, Servers};
use crate::composer::notice::{self, Tone};
use crate::stream::{self, background};
use crate::theme::{Theme, text as type_};
use crate::ui::text_button::view as text_button;
use crate::{State, ui::alert};

/// Web's words for a restart that went and for one that could not.
const RESTARTING: &str = "Restarting. Running work continues after the restart.";
const NOT_RESTARTED: &str = "Could not restart. Start the app with pnpm dev or pnpm start.";

/// Asks the supervisor for a new server process; running work resumes, and the streams reconnect on their own.
pub fn restart(s: &mut State) {
    background(
        s,
        |servers| api::restart(&servers.current()),
        |s, tx, answer| {
            match answer {
                Ok(()) => notice::say(s, tx, Tone::Info, RESTARTING),
                // A 409 is a server nothing supervises: there is nothing to start it again.
                Err(_) => notice::say(s, tx, Tone::Error, NOT_RESTARTED),
            }
            true
        },
    );
}

/// What a server answers, `None` while it is still being asked.
#[derive(Default)]
pub struct Reach {
    local: Option<bool>,
    remote: Option<bool>,
}

#[derive(Default)]
pub struct Addresses {
    local: TextEdit,
    remote: TextEdit,
    /// Why what was typed cannot be saved.
    pub(super) error: Option<String>,
    /// The new addresses are being tried and the streams opened again: a second Save waits.
    pub(super) saving: bool,
    reach: Reach,
    /// The environment variables that name an address and win over the saved one when the app starts.
    overridden: Vec<&'static str>,
}

const LOCAL_ENV: &str = "PI_DURABLE_LOCAL_URL";
const REMOTE_ENV: &str = "PI_DURABLE_REMOTE_URL";

/// The sheet is opening: the fields take the addresses in use, and both servers are asked if they answer.
pub fn opened(s: &mut State) {
    opened_fields(s);
    probe(s);
}

fn opened_fields(s: &mut State) {
    let held = &mut s.settings.addresses;
    held.local = TextEdit::new(s.servers.local());
    held.remote = TextEdit::new(s.servers.remote().unwrap_or(""));
    held.error = None;
    held.reach = Reach::default();
    held.overridden = [LOCAL_ENV, REMOTE_ENV]
        .into_iter()
        .filter(|name| std::env::var(name).is_ok())
        .collect();
}

/// What a scene shows without asking a server: the fields hold the addresses, and each answers as told.
pub fn shown(s: &mut State, local: bool, remote: bool) {
    opened_fields(s);
    s.settings.addresses.reach = Reach {
        local: Some(local),
        remote: s.servers.remote().map(|_| remote),
    };
}

/// What a scene types into the fields, and presses Save on.
pub fn typed_for_scene(s: &mut State, local: &str, remote: &str) {
    s.settings.addresses.local = TextEdit::new(local);
    s.settings.addresses.remote = TextEdit::new(remote);
    s.settings.addresses.error = typed(&s.settings.addresses).err();
}

/// Asks both servers if they answer, off the UI thread; an answer for addresses no longer in use is dropped.
fn probe(s: &State) {
    let local = s.servers.local().to_owned();
    let remote = s.servers.remote().map(str::to_owned);
    let asked = (local.clone(), remote.clone());
    background(
        s,
        move |_| (api::answers(&local), remote.as_deref().map(api::answers)),
        move |s, _, (local, remote)| {
            if (s.servers.local(), s.servers.remote()) != (asked.0.as_str(), asked.1.as_deref()) {
                return false;
            }
            s.settings.addresses.reach = Reach {
                local: Some(local),
                remote,
            };
            true
        },
    );
}

/// An address as typed: an `http` or `https` URL with a host, as the server is reached at. Trailing slashes go.
pub fn parse(typed: &str) -> Result<String, &'static str> {
    let typed = typed.trim().trim_end_matches('/');
    let uri: ureq::http::Uri = typed
        .parse()
        .map_err(|_| "Enter an http:// or https:// address.")?;
    let scheme = uri.scheme_str();
    if !matches!(scheme, Some("http" | "https")) || uri.host().is_none() || uri.query().is_some() {
        return Err("Enter an http:// or https:// address.");
    }
    Ok(typed.to_owned())
}

/// What the two fields hold: the local address, and the remote one, `None` when it is left empty.
pub(super) fn typed(held: &Addresses) -> Result<(String, Option<String>), String> {
    let local = if held.local.text.trim().is_empty() {
        return Err("Local needs an address.".to_owned());
    } else {
        parse(&held.local.text).map_err(|why| format!("Local: {why}"))?
    };
    let remote = if held.remote.text.trim().is_empty() {
        None
    } else {
        Some(parse(&held.remote.text).map_err(|why| format!("Remote: {why}"))?)
    };
    Ok((local, remote))
}

/// Whether Save has something to save: the fields differ from the addresses in use.
fn changed(s: &State) -> bool {
    match typed(&s.settings.addresses) {
        Ok((local, remote)) => {
            (local.as_str(), remote.as_deref()) != (s.servers.local(), s.servers.remote())
        }
        // Save is for saying what is wrong, too.
        Err(_) => true,
    }
}

/// Saves the addresses, picks the server again and opens the streams anew on it. The old streams stop now, so
/// none is left following the server that was; the new ones start once the pick is made.
pub fn save(s: &mut State) {
    if s.settings.addresses.saving {
        return;
    }
    let (local, remote) = match typed(&s.settings.addresses) {
        Ok(typed) => typed,
        Err(why) => {
            s.settings.addresses.error = Some(why);
            return;
        }
    };
    // Only what was changed becomes a saved address: one left alone stays the built-in or the environment's, and
    // follows them when they change (a Mac's address on the LAN, which `ios-device.sh` builds in).
    if local != s.servers.local() {
        s.prefs.set_local_url(&local);
    }
    if remote.as_deref() != s.servers.remote() {
        s.prefs.set_remote_url(remote.as_deref().unwrap_or(""));
    }
    s.servers = Servers::new(&local, remote.as_deref());
    stream::stop(s);
    let held = &mut s.settings.addresses;
    held.local = TextEdit::new(&local);
    held.remote = TextEdit::new(remote.as_deref().unwrap_or(""));
    held.error = None;
    held.saving = true;
    held.reach = Reach::default();
    s.connected = false;
    background(
        s,
        |servers| {
            servers.reprobe();
        },
        |s, _, ()| {
            s.settings.addresses.saving = false;
            // The streams first: the labels' own probes and the list may wait.
            stream::reconnect(s);
            probe(s);
            extensions::read(s);
            true
        },
    );
}

/// The section of the sheet: the two addresses, which of them is in use and whether each answers, and Save.
pub fn addresses(s: &State) -> El {
    let t = &s.theme;
    let held = &s.settings.addresses;
    let saving = held.saving;
    let can_save = changed(s) && !saving;
    let button = text_button(
        t,
        "server-save",
        if saving { "Saving…" } else { "Save" },
        t.on_accent,
    )
    .fill(t.accent)
    .self_start();
    let button = if can_save {
        button.hover_fill(t.accent.alpha(0.9)).on_press(save)
    } else {
        button.disabled(true).opacity(0.5)
    };
    let remote = s.servers.remote();
    let overridden = (!held.overridden.is_empty()).then(|| {
        text(format!(
            "{} wins over what is saved here when the app starts.",
            held.overridden.join(" and ")
        ))
        .wrap()
        .font(type_::META)
        .color(t.faint)
    });
    content::section(
        t,
        "Server",
        vec![
            field(
                t,
                "local",
                "Local",
                status(s, s.servers.local(), held.reach.local, true),
                &held.local,
                |s: &mut State| &mut s.settings.addresses.local,
            ),
            field(
                t,
                "remote",
                "Remote",
                status(s, remote.unwrap_or(""), held.reach.remote, remote.is_some()),
                &held.remote,
                |s: &mut State| &mut s.settings.addresses.remote,
            ),
        ]
        .into_iter()
        .chain(held.error.as_deref().map(|error| alert::view(t, error)))
        .chain(overridden)
        .chain([button])
        .collect(),
    )
}

/// What is said of an address beside its name: the one in use, one that answers, one that does not.
fn status(s: &State, url: &str, answered: Option<bool>, set: bool) -> (&'static str, Color) {
    let t = &s.theme;
    let in_use = s.servers.chosen().as_deref() == Some(url);
    match (set, answered) {
        (false, _) => ("None", t.faint),
        (true, _) if in_use && answered != Some(false) => ("In use", t.ok),
        (true, Some(true)) => ("Answers", t.ok),
        (true, Some(false)) => ("Does not answer", t.danger),
        (true, None) => ("Checking…", t.faint),
    }
}

fn field(
    t: &Theme,
    key: &str,
    label: &str,
    (status, ink): (&str, Color),
    edit: &TextEdit,
    lens: fn(&mut State) -> &mut TextEdit,
) -> El {
    col()
        .key(format!("server/{key}"))
        .w_full()
        .gap(4.0)
        .child(
            row()
                .w_full()
                .gap(12.0)
                .items_baseline()
                .justify_between()
                .child(text(label.to_owned()).font(type_::META).color(t.faint))
                .child(text(status.to_owned()).font(type_::META).color(ink)),
        )
        .child(
            TextInput::new(edit)
                .label(format!("{label} server address"))
                .placeholder("http://…")
                .text_style(type_::CODE)
                .width(None)
                .on_edit(lens)
                .on_change(|s: &mut State, _| s.settings.addresses.error = None)
                .on_submit(|s: &mut State, _| save(s))
                .build(t.kit()),
        )
}
