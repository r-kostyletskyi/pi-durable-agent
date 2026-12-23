//! The native half of `web.tsx`: the session's agent profile beside Send, and a Settings section with one
//! switch per format the picker reads.

use pi_durable_agent_native_sdk::rune::{El, Icon, Latest, Tx, col, icon, row, text};
use pi_durable_agent_native_sdk::rune_kit::{Menu, MenuItem, MenuState, Placement};
use pi_durable_agent_native_sdk::serde_json::{self, Value, json};
use pi_durable_agent_native_sdk::theme::text as type_;
use pi_durable_agent_native_sdk::{Actions, ComposerItem, Half, Host, SettingsSection, switch};
use serde::Deserialize;

const FOLDER: &str = "agent-profiles";
/// Web's `max-w-32`: a long name is cut in the button, never in the menu.
const LABEL: f32 = 128.0;
/// Web's `w-72`.
const MENU: f32 = 288.0;

/// Lucide's `bot` and `chevron-down`, as `lucide-react` 1.88.0 ships them (ISC, `LICENSE.lucide`).
static BOT: Icon = Icon {
    name: "lucide-bot",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"><path d="M12 8V4H8"/><rect width="16" height="12" x="4" y="8" rx="2"/><path d="M2 14h2"/><path d="M20 14h2"/><path d="M15 13v2"/><path d="M9 13v2"/></g>"#,
};
static CHEVRON_DOWN: Icon = Icon {
    name: "lucide-chevron-down",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"><path d="m6 9 6 6 6-6"/></g>"#,
};

#[derive(Clone, Debug, Deserialize)]
struct Profile {
    id: String,
    name: String,
    description: String,
    source: String,
}

#[derive(Clone, Debug, Deserialize)]
struct Listing {
    active: Option<String>,
    profiles: Vec<Profile>,
}

#[derive(Clone, Debug, Deserialize)]
struct Source {
    name: String,
    title: String,
    description: String,
    on: bool,
}

#[derive(Default)]
struct Profiles {
    /// What the list was read for: a session, and the server's revision (another tab picks a profile).
    read_for: Option<(u64, u64)>,
    /// Tagged with its session, so a late answer for the session left behind is never shown.
    listing: Option<(u64, Listing)>,
    /// An answer, and whether it is a pick, whose failure is said.
    answers: Latest<(u64, Result<Listing, String>, bool)>,
    menu: MenuState,
    /// The Settings section's, read each time the sheet opens.
    asked: bool,
    sources: Option<Vec<Source>>,
    source_answers: Latest<Result<Vec<Source>, String>>,
}

fn call<T: for<'de> Deserialize<'de>>(
    actions: &Actions,
    name: &str,
    session: Option<u64>,
    args: &Value,
) -> Result<T, String> {
    let answer = actions.call(FOLDER, name, session, args)?;
    serde_json::from_value(answer).map_err(|_| format!("Invalid agent profile {name}"))
}

fn list<S: Host>(s: &mut S, id: u64) {
    let actions = s.actions();
    s.store_mut()
        .get_mut::<Profiles>()
        .answers
        .request(actions, move |actions| {
            (id, call(&actions, "list", Some(id), &Value::Null), false)
        });
}

fn poll<S: Host>(s: &mut S, tx: &mut Tx) -> bool {
    let reading = s.session().map(|id| (id, s.revision()));
    let settings = s.settings_open();
    let (actions, waker) = (s.actions(), s.waker());
    let held = s.store_mut().get_mut::<Profiles>();
    if let Some(waker) = waker {
        held.answers.set_waker(waker.clone());
        held.source_answers.set_waker(waker);
    }
    let mut changed = false;
    if settings && !held.asked {
        held.asked = true;
        held.source_answers.request(actions, |actions| {
            call(&actions, "sources", None, &Value::Null)
        });
    } else if !settings && held.asked {
        held.asked = false;
        held.sources = None;
    }
    if held.read_for != reading {
        held.read_for = reading;
        if let Some((id, _)) = reading {
            list(s, id);
        }
    }
    let held = s.store_mut().get_mut::<Profiles>();
    if let Some((id, answer, picked)) = held.answers.take() {
        match answer {
            Ok(listing) => {
                held.listing = Some((id, listing));
                changed = true;
            }
            Err(error) if picked => {
                s.notify(tx, error);
                changed = true;
            }
            // An unreadable list keeps the picker as it was; the next open tries again.
            Err(_) => {}
        }
    }
    let held = s.store_mut().get_mut::<Profiles>();
    if let Some(answer) = held.source_answers.take()
        && held.asked
    {
        match answer {
            Ok(found) => {
                held.sources = Some(found);
                changed = true;
            }
            Err(error) => {
                s.notify(tx, error);
                changed = true;
            }
        }
    }
    changed
}

fn choose<S: Host>(s: &mut S, id: u64, profile: Option<String>) {
    let actions = s.actions();
    s.store_mut()
        .get_mut::<Profiles>()
        .answers
        .request(actions, move |actions| {
            let answer = call(&actions, "select", Some(id), &json!({ "id": profile }));
            (id, answer, true)
        });
}

/// Beside Send: the session's agent profile. Hidden while there is no profile to pick and none picked.
fn picker<S: Host>(s: &S, layer: &mut Vec<El>) -> Option<El> {
    let id = s.session()?;
    let held = s.store().get::<Profiles>()?;
    let (read, listing) = held.listing.as_ref()?;
    if *read != id || (listing.active.is_none() && listing.profiles.is_empty()) {
        return None;
    }
    let t = s.theme();
    let active = listing.active.as_deref();
    let current = listing
        .profiles
        .iter()
        .find(|profile| Some(profile.id.as_str()) == active);
    let label = match (current, active) {
        (Some(profile), _) => profile.name.clone(),
        (None, Some(active)) => active[active.find(':').map_or(0, |at| at + 1)..].to_owned(),
        (None, None) => "Default".to_owned(),
    };
    let missing = active.is_some() && current.is_none();
    let ink = if missing { t.warn } else { t.muted };
    let trigger = row()
        .key("agent-profile")
        .role("button")
        .label("Agent profile")
        .help(if missing {
            "Profile not found: no instructions are added"
        } else {
            "Agent profile"
        })
        .px(8.0)
        .py(4.0)
        .gap(6.0)
        .center_y()
        .min_w(0.0)
        .hover_fill(t.raised)
        .child(icon(&BOT, 14.0).color(if active.is_none() { ink } else { t.accent }))
        .child(
            text(label)
                .font(type_::UI)
                .color(ink)
                .max_lines(1)
                .max_w(LABEL),
        )
        .child(icon(&CHEVRON_DOWN, 14.0).color(ink));
    let mut menu = Menu::new("agent-profile-menu")
        .label("Agent profile")
        .trigger(trigger)
        .open_state(&held.menu, |s: &mut S| {
            &mut s.store_mut().get_mut::<Profiles>().menu
        })
        // Opening reads the list again: another tab may have added a profile.
        .on_toggle(move |s: &mut S| {
            if s.store_mut().get_mut::<Profiles>().menu.is_open() {
                list(s, id);
            }
        })
        .placement(Placement::TopEnd)
        .min_width(MENU)
        .max_width(MENU)
        .focus_return("draft")
        .item(
            MenuItem::new("Default")
                .key("agent-profile/none")
                .description("No profile instructions")
                .radio(active.is_none())
                .on_select(move |s: &mut S| choose(s, id, None)),
        );
    for profile in &listing.profiles {
        let chosen = profile.id.clone();
        let about = if profile.description.is_empty() {
            profile.source.clone()
        } else {
            format!("{} · {}", profile.source, profile.description)
        };
        menu = menu.item(
            MenuItem::new(profile.name.clone())
                .key(format!("agent-profile/{}", profile.id))
                .description(about)
                .radio(Some(profile.id.as_str()) == active)
                .on_select(move |s: &mut S| choose(s, id, Some(chosen.clone()))),
        );
    }
    Some(menu.build(t.kit(), layer))
}

/// One switch per format the picker reads.
fn sources<S: Host>(s: &S) -> Option<El> {
    let list = s.store().get::<Profiles>()?.sources.as_ref()?;
    let t = s.theme();
    Some(col().w_full().gap(8.0).children(list.iter().map(|source| {
        let (name, on) = (source.name.clone(), source.on);
        row()
            .key(format!("agent-source/{}", source.name))
            .w_full()
            .gap(12.0)
            .center_y()
            .child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .child(text(source.title.clone()).font(type_::UI).color(t.ink))
                    .child(
                        text(source.description.clone())
                            .font(type_::META)
                            .color(t.faint)
                            .wrap(),
                    ),
            )
            .child(switch::view(
                t,
                format!("agent-source/{}/switch", source.name),
                source.title.clone(),
                on,
                move |s: &mut S| {
                    let actions = s.actions();
                    let name = name.clone();
                    s.store_mut().get_mut::<Profiles>().source_answers.request(
                        actions,
                        move |actions| {
                            call(
                                &actions,
                                "setSource",
                                None,
                                &json!({ "name": name, "on": !on }),
                            )
                        },
                    );
                },
            ))
    })))
}

pub fn half<S: Host>() -> Half<S> {
    Half {
        composer: vec![ComposerItem {
            id: "agent-profile",
            view: picker::<S>,
        }],
        settings: vec![SettingsSection {
            id: "sources",
            title: "Agent profiles",
            view: sources::<S>,
        }],
        poll: Some(poll::<S>),
        ..Half::default()
    }
}
