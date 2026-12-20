//! The extensions' native halves: crates `build.rs` links, whose items are drawn while the server lists their
//! folder as on. The core names none of them; a part knows its folder by its crate, `pi_durable_agent_<name>`.

use pi_durable_agent_native_sdk::{
    Part, STATUS_ITEMS, StatusItem, TOOL_ICONS, TOOL_VIEWS, ToolView,
};
use rune::Icon;

use crate::State;

include!(concat!(env!("OUT_DIR"), "/extensions.rs"));

/// The crate a part was registered from: `pi_durable_agent_<name>`, the folder's `-` as `_`.
fn crate_of(module: &str) -> &str {
    module.split("::").next().unwrap_or(module)
}

/// Whether the folder of crate `krate` is on. Off until the list is read: a half the server does not have
/// would call actions that are not there.
fn on(s: &State, krate: &str) -> bool {
    s.settings.extensions.rows.iter().flatten().any(|row| {
        row.enabled
            && krate.strip_prefix("pi_durable_agent_") == Some(row.name.replace('-', "_").as_str())
    })
}

/// The items of the folders that are on, with their crate, by folder, each folder's in its own order.
fn items<T: Copy>(s: &State, parts: &'static [Part<T>]) -> Vec<(&'static str, T)> {
    let mut on: Vec<&Part<T>> = parts
        .iter()
        .filter(|part| on(s, crate_of(part.module)))
        .collect();
    on.sort_by_key(|part| part.module);
    on.iter()
        .flat_map(|part| part.items.iter().map(|item| (crate_of(part.module), *item)))
        .collect()
}

/// The status items of a place, each with its crate for a key: lower `order` first, the folder deciding among
/// equals.
pub fn status_items(s: &State, slot: &str) -> Vec<(&'static str, StatusItem)> {
    place(s, &STATUS_ITEMS, slot)
}

fn place(
    s: &State,
    parts: &'static [Part<StatusItem>],
    slot: &str,
) -> Vec<(&'static str, StatusItem)> {
    let mut found: Vec<_> = items(s, parts)
        .into_iter()
        .filter(|(_, item)| item.slot == slot)
        .collect();
    found.sort_by_key(|(_, item)| item.order);
    found
}

/// How a folder that is on draws `tool`'s calls; the first folder wins.
pub fn tool_view(s: &State, tool: &str) -> Option<ToolView> {
    items(s, &TOOL_VIEWS)
        .into_iter()
        .map(|(_, view)| view)
        .find(|view| view.tool == tool)
}

/// The icon a folder that is on gives `tool`'s mark; the first folder wins.
pub fn tool_icon(s: &State, tool: &str) -> Option<&'static Icon> {
    items(s, &TOOL_ICONS)
        .into_iter()
        .find(|(_, each)| each.tool == tool)
        .map(|(_, each)| each.icon)
}

#[cfg(test)]
mod tests {
    use rune::text;

    use super::*;
    use crate::prefs::Prefs;
    use crate::protocol::ExtensionInfo;

    // What `register!` adds from a crate `auto-session-name/native` would build: the core forbids the unsafe
    // code the macro needs.
    static PARTS: [Part<StatusItem>; 1] = [Part {
        module: "pi_durable_agent_auto_session_name::status",
        items: &[
            StatusItem {
                id: "late",
                slot: "end",
                order: 1,
                view: |_| Some(text("late")),
            },
            StatusItem {
                id: "early",
                slot: "end",
                order: -1,
                view: |_| None,
            },
        ],
    }];

    fn listed(enabled: bool) -> State {
        let mut s = State::with(Prefs::memory());
        s.settings.extensions.rows = Some(vec![ExtensionInfo {
            name: "auto-session-name".to_owned(),
            title: "Auto session name".to_owned(),
            description: String::new(),
            toggle: true,
            enabled,
            installed: enabled,
            error: None,
        }]);
        s
    }

    fn ids(s: &State, slot: &str) -> Vec<&'static str> {
        place(s, &PARTS, slot)
            .into_iter()
            .map(|(_, item)| item.id)
            .collect()
    }

    #[test]
    fn a_folder_draws_its_items_only_while_the_list_says_it_is_on() {
        let none: [&str; 0] = [];
        assert_eq!(ids(&State::with(Prefs::memory()), "end"), none);
        assert_eq!(ids(&listed(false), "end"), none);
        assert_eq!(ids(&listed(true), "end"), ["early", "late"]);
        assert_eq!(ids(&listed(true), "start"), none);
    }
}
