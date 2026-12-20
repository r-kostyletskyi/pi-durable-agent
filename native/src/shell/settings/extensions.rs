//! The extensions the server lists (`GET /api/extensions`) and the switches that turn them on and off
//! (`PUT /api/extensions/:name`), shared by the sheet's toggles and the Extensions dialog, as web's two lists
//! are one set of folders. A switch moves at once and goes back if the server refuses, as the dialog of web
//! does (the sheet's of web waits for the answer; the two agree once it comes).

use rune::{El, Latest, row, text};

use crate::State;
use crate::composer::notice::{self, Tone};
use crate::protocol::ExtensionInfo;
use crate::stream::background;
use crate::theme::text as type_;
use crate::{api, shell::settings::content};
use pi_durable_agent_native_sdk::switch;

#[derive(Default)]
pub struct Extensions {
    /// The folders as the server last said; `None` until it did.
    pub rows: Option<Vec<ExtensionInfo>>,
    /// Why the list could not be read, shown while there is none.
    pub load_error: Option<String>,
    /// The last change the server refused: the folder, and its message, shown on its row.
    pub failure: Option<(String, String)>,
    /// The folder whose details page the dialog shows, instead of the list.
    pub selected: Option<String>,
    /// Changes asked for and not answered yet: a list read meanwhile is older than what the switches show.
    pending: usize,
    pub listed: Latest<Result<Vec<ExtensionInfo>, String>>,
}

/// Reads the list again; the answer replaces the one on screen.
pub fn read(s: &State) {
    s.settings
        .extensions
        .listed
        .request(s.servers.clone(), |servers| {
            api::extensions(&servers.current())
        });
}

/// Takes the list that was read. True when it changed what is shown.
pub fn loaded(s: &mut State, answer: Result<Vec<ExtensionInfo>, String>) -> bool {
    let held = &mut s.settings.extensions;
    if held.pending > 0 {
        return false;
    }
    match answer {
        Ok(rows) => {
            held.rows = Some(rows);
            held.load_error = None;
        }
        Err(error) if held.rows.is_none() => held.load_error = Some(error),
        Err(_) => return false,
    }
    true
}

fn replace(held: &mut Extensions, info: ExtensionInfo) {
    if let Some(row) = held
        .rows
        .iter_mut()
        .flatten()
        .find(|row| row.name == info.name)
    {
        *row = info;
    }
}

/// Turns the folder `name` on or off: the switch moves now, and the server's answer (or its refusal, which puts
/// the switch back and says why) settles it.
pub fn toggle(s: &mut State, name: &str, enabled: bool) {
    let held = &mut s.settings.extensions;
    let Some(row) = held.rows.iter_mut().flatten().find(|row| row.name == name) else {
        return;
    };
    let before = row.clone();
    row.enabled = enabled;
    held.failure = None;
    held.pending += 1;
    let asked = name.to_owned();
    background(
        s,
        move |servers| api::set_extension_enabled(&servers.current(), &asked, enabled),
        move |s, tx, answer| {
            let held = &mut s.settings.extensions;
            held.pending = held.pending.saturating_sub(1);
            match answer {
                Ok(info) => {
                    replace(held, info);
                    // As web's `refreshExtensions`: what the change turned on or off is read back.
                    read(s);
                }
                Err(message) => {
                    let title = before.title.clone();
                    held.failure = Some((before.name.clone(), message.clone()));
                    replace(held, before);
                    // The dialog says it on the folder's row; the sheet's switch has no room for it.
                    if s.settings.finder.is_none() {
                        notice::say(s, tx, Tone::Error, format!("{title}: {message}"));
                    }
                }
            }
            true
        },
    );
}

/// The switch of web's `Switch`: `label` names it for assistive technology, the row says it in words.
pub fn switch(s: &State, row: &ExtensionInfo, key: String) -> El {
    let name = row.name.clone();
    let enabled = row.enabled;
    switch::view(
        &s.theme,
        key,
        format!("Enable {}", row.title),
        enabled,
        move |s: &mut State| toggle(s, &name, !enabled),
    )
}

/// One switch per folder that asked for one (`toggle`), on or off; nothing when none did, or before the server
/// answered.
pub fn toggles(s: &State) -> Option<El> {
    let t = &s.theme;
    let rows: Vec<El> = s
        .settings
        .extensions
        .rows
        .iter()
        .flatten()
        .filter(|info| info.toggle)
        .map(|info| {
            let (name, enabled) = (info.name.clone(), info.enabled);
            row()
                .key(format!("ext/{}", info.name))
                .w_full()
                .gap(12.0)
                .center_y()
                .justify_between()
                .child(
                    text(info.title.clone())
                        .font(type_::INTERFACE)
                        .color(t.ink)
                        .wrap()
                        .shrink()
                        .min_w(0.0)
                        // Web's `<label>`: its words turn the switch too.
                        .on_press(move |s: &mut State| toggle(s, &name, !enabled)),
                )
                .child(switch(s, info, format!("ext/{}/switch", info.name)))
        })
        .collect();
    (!rows.is_empty()).then(|| content::section(t, "Extensions", rows))
}
