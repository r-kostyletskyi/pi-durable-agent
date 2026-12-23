//! The Extensions dialog (web's `extensions-dialog.tsx`): every folder with a switch, its description, why it
//! failed to load if it did, and whether it is installed, under a search. Web's `details.tsx` pages are
//! React and stay there: a row here shows only the data the server sends.

use rune::{Cx, El, ScrollSpec, TextEdit, col, el, row, text};
use rune_kit::TextInput;

use super::extensions::{self, Extensions};
use crate::State;
use crate::fuzzy::fuzzy_match;
use crate::protocol::ExtensionInfo;
use crate::theme::text as type_;
use crate::ui::dialog::{self, Spec};
use crate::ui::icon_button::{self, ICON_SM};
use crate::ui::icons::{ARROW_LEFT, SEARCH};
use crate::ui::match_text;
use pi_durable_agent_native_sdk::DetailsCx;
use pi_durable_agent_native_sdk::alert;

/// Web's `sm:max-w-2xl` and `sm:h-[min(44rem,88dvh)]`.
const WIDTH: f32 = 672.0;
const HEIGHT: f32 = 704.0;
/// Title matches count above description ones, as web's `TITLE_WEIGHT`.
const TITLE_WEIGHT: f64 = 100.0;

pub fn open(s: &mut State) {
    s.settings.finder = Some(TextEdit::default());
    s.settings.extensions.failure = None;
    extensions::read(s);
}

fn close(s: &mut State) {
    s.settings.finder = None;
    s.settings.extensions.selected = None;
    s.settings.extensions.failure = None;
}

/// A row the search kept, with the characters that matched in its title and its description.
#[derive(Debug, PartialEq)]
pub struct Found<'a> {
    pub row: &'a ExtensionInfo,
    pub title: Vec<(usize, usize)>,
    pub description: Vec<(usize, usize)>,
}

/// The rows the query keeps, best first; an empty query keeps every row in the server's order.
pub fn search<'a>(rows: &'a [ExtensionInfo], query: &str) -> Vec<Found<'a>> {
    let mut kept: Vec<(f64, Found)> = rows
        .iter()
        .filter_map(|row| {
            let title = fuzzy_match(&row.title, query);
            let description = (!row.description.is_empty())
                .then(|| fuzzy_match(&row.description, query))
                .flatten();
            if title.is_none() && description.is_none() {
                return None;
            }
            let score = title.as_ref().map_or(0.0, |m| m.score + TITLE_WEIGHT)
                + description.as_ref().map_or(0.0, |m| m.score);
            Some((
                score,
                Found {
                    row,
                    title: title.map(|m| m.ranges).unwrap_or_default(),
                    description: description.map(|m| m.ranges).unwrap_or_default(),
                },
            ))
        })
        .collect();
    kept.sort_by(|a, b| b.0.total_cmp(&a.0));
    kept.into_iter().map(|(_, found)| found).collect()
}

pub fn view(s: &State, cx: &Cx<State>) -> Option<El> {
    let query = s.settings.finder.as_ref()?;
    let held = &s.settings.extensions;
    let current = held
        .selected
        .as_ref()
        .and_then(|name| held.rows.iter().flatten().find(|row| &row.name == name));
    let (body, title, description, actions) = match current {
        Some(current) => (
            details(s, current),
            current.title.as_str(),
            current.description.as_str(),
            vec![
                icon_button::view(
                    &s.theme,
                    "ext-back",
                    "Extensions",
                    &ARROW_LEFT,
                    ICON_SM,
                    None,
                )
                .on_press(|s: &mut State| s.settings.extensions.selected = None),
            ],
        ),
        None => (
            body(s, query),
            "Extensions",
            "Turn a feature on or off. It applies at once.",
            Vec::new(),
        ),
    };
    Some(dialog::layer(
        s,
        cx,
        Spec {
            key: "extensions-dialog",
            title,
            description,
            actions,
            width: WIDTH,
            height: Some(HEIGHT),
            focus_return: "settings-extensions",
        },
        body,
        None,
        close,
    ))
}

fn body(s: &State, query: &TextEdit) -> El {
    let t = &s.theme;
    let held = &s.settings.extensions;
    let Some(rows) = &held.rows else {
        return col()
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .padding(12.0)
            .child(match &held.load_error {
                Some(error) => alert::view(t, error),
                None => text("Loading…").font(type_::META).color(t.faint),
            });
    };
    let search_box = el().w_full().px(12.0).py(8.0).child(
        el().key("ext-search").w_full().child(
            TextInput::new(query)
                .label("Search extensions")
                .placeholder("Search extensions")
                .text_style(type_::UI)
                .leading_icon(&SEARCH)
                .width(None)
                // The keyboard starts in the search, as web's dialog has it.
                .autofocus()
                .on_edit_opt(|s: &mut State| s.settings.finder.as_mut())
                .build(t.kit()),
        ),
    );
    let found = search(rows, &query.text);
    let last = found.len().saturating_sub(1);
    let list = col()
        .key("ext-list")
        .w_full()
        .children((found.is_empty()).then(|| {
            text("No extensions match")
                .font(type_::META)
                .color(t.faint)
                .px(12.0)
                .py(12.0)
        }))
        .children(
            found
                .iter()
                .enumerate()
                .map(|(at, found)| item(s, held, found, at < last)),
        );
    col().w_full().grow(1.0).min_h(0.0).child(search_box).child(
        col()
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .scroll(ScrollSpec::default())
            .child(list),
    )
}

/// A folder's page (web's): its switch, why it failed to load, and what its half draws.
fn details(s: &State, current: &ExtensionInfo) -> El {
    let t = &s.theme;
    let held = &s.settings.extensions;
    let problem = held
        .failure
        .as_ref()
        .filter(|(name, _)| *name == current.name)
        .map(|(_, message)| message.as_str())
        .or(current.error.as_deref());
    let page = crate::extensions::details(s, &current.name).map(|page| {
        page(
            s,
            &DetailsCx {
                enabled: current.enabled,
                installed: current.installed,
            },
        )
    });
    col()
        .key(format!("ext/{}/details", current.name))
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .child(
            col()
                .w_full()
                .gap(12.0)
                .px(12.0)
                .py(12.0)
                .child(
                    row()
                        .w_full()
                        .justify_between()
                        .center_y()
                        .child(text("Enabled").font(type_::INTERFACE).color(t.ink))
                        .child(extensions::switch(
                            s,
                            current,
                            format!("ext/{}/details-switch", current.name),
                        )),
                )
                .children(problem.map(|problem| alert::view(t, problem)))
                .child(el().w_full().h(1.0).fill(t.edge_soft))
                .children(page),
        )
}

/// A folder's row: its name and what it is for, whether it loaded and why not, and its switch.
fn item(s: &State, held: &Extensions, found: &Found, rule: bool) -> El {
    let t = &s.theme;
    let info = found.row;
    let problem = held
        .failure
        .as_ref()
        .filter(|(name, _)| *name == info.name)
        .map(|(_, message)| message.as_str())
        .or(info.error.as_deref());
    let words = col()
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .gap(2.0)
        .child(match_text::view(
            t,
            &info.title,
            &found.title,
            type_::INTERFACE,
            t.ink,
        ))
        .children((!info.description.is_empty()).then(|| {
            match_text::view(
                t,
                &info.description,
                &found.description,
                type_::META,
                t.muted,
            )
            .wrap()
        }))
        .child(
            text(if info.installed {
                "Installed"
            } else {
                "Not installed"
            })
            .font(type_::META)
            .color(t.faint),
        )
        .children(problem.map(|problem| alert::view(t, problem)));
    let item = row()
        .key(format!("ext/{}/row", info.name))
        .w_full()
        .gap(12.0)
        .px(12.0)
        .py(10.0)
        .items_start()
        .justify_between()
        .child(words)
        .child(extensions::switch(
            s,
            info,
            format!("ext/{}/dialog-switch", info.name),
        ));
    // A folder whose half has a page opens it, as web's row does.
    let item = if crate::extensions::details(s, &info.name).is_some() {
        let name = info.name.clone();
        item.hover_fill(t.raised)
            .on_press(move |s: &mut State| s.settings.extensions.selected = Some(name.clone()))
    } else {
        item
    };
    if rule {
        item.border_sides([0.0, 0.0, 1.0, 0.0], t.edge_soft)
    } else {
        item
    }
}
