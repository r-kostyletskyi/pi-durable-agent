//! The model picker's dialog (web's `model-menu-dialog.tsx`): `rune-kit`'s `Dialog`, full screen on a phone
//! and a 576-point card from `sm` up, with the scoped and all tabs (`SegmentedControl`, web's `Tabs`), a
//! search, the models, the thinking levels and OK.

use std::borrow::Cow;
use std::rc::Rc;

use rune::{Cx, El, GrowthSpec, Key, KeyEvent, ScrollSpec, Tx, col, el, icon, row, text};
use rune_kit::{ButtonVariant, ControlSize, SegmentedControl, TextInput};

use super::model_menu::{self, Menu, Tab};
use crate::State;
use crate::format::tokens;
use crate::protocol::ModelChoice;
use crate::theme::{Theme, text as type_};
use crate::ui::dialog::{self, Spec};
use crate::ui::icons::{CHECK, MINUS, PLUS, SEARCH};
use crate::ui::text_button::{answer, plain, primary};

/// A 36 rem card (`sm:max-w-xl`), held to 88% of the window's height by `ui/dialog.rs`.
const WIDTH: f32 = 576.0;
const HEIGHT: f32 = 576.0;
/// A row: two lines of text and its padding.
const ROW: f32 = 52.0;
const ROW_KEY: &str = "model-row";

fn row_key(key: &str) -> String {
    format!("{ROW_KEY}/{key}")
}

pub fn view(s: &State, cx: &Cx<State>, layer: &mut Vec<El>) {
    let Some(menu) = s.picker.menu() else { return };
    let t = &s.theme;
    let (current, level) = model_menu::current(s);
    let (current, level) = (current.as_deref(), level.as_deref());
    let picked = menu.picked().cloned();
    let thinking = menu.thinking_level(current, level);
    let levels = menu.levels(current);
    let appliable = menu.appliable(current, level);
    let is_default = menu.is_default(current, level);

    // Enter and the arrows are the search's and the list's, as web's `Command` takes them: a press of Enter on
    // Make default or on a tab at the top is that button's own.
    let browse = col()
        .key("model-browse")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .on_key_preview(keys)
        .child(search(s, cx.touch_controls()))
        .child(list(s, menu));
    let body = col()
        .key("model-menu")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(browse)
        .child(thinking_section(
            t,
            &levels,
            &thinking,
            picked.clone(),
            is_default,
        ));

    let ok = answer(primary(t, "OK"), "OK", true)
        .disabled(!appliable)
        .on_press({
            let (picked, thinking) = (picked.clone(), thinking.clone());
            move |s: &mut State| {
                if let Some(picked) = &picked {
                    model_menu::apply(s, picked, &thinking);
                }
            }
        });
    let footer = row()
        .gap(8.0)
        .child(
            answer(plain("Cancel", ButtonVariant::GhostMuted), "Cancel", false)
                .on_press(|s: &mut State| model_menu::close(s))
                .build(t.kit())
                .key("model-cancel"),
        )
        .child(ok.build(t.kit()).key("model-ok"));

    layer.push(dialog::layer(
        s,
        cx,
        Spec {
            key: "model-dialog",
            title: "Model",
            description: "",
            actions: vec![tabs(t, menu)],
            width: WIDTH,
            height: Some(HEIGHT),
            // Back to the message, as web's `restoreComposerFocus("close")`.
            focus_return: "draft",
        },
        body,
        Some(footer),
        |s: &mut State| model_menu::close(s),
    ));
}

/// The scoped and all tabs, beside the close button.
fn tabs(t: &Theme, menu: &Menu) -> El {
    SegmentedControl::new(&["scoped", "all"], Some(usize::from(menu.tab == Tab::All)))
        .key("model-tabs")
        .label("Models")
        .as_tabs()
        .fit()
        .on_pick(|s: &mut State, at: usize, _: &mut Tx| {
            if let Some(menu) = s.picker.menu_mut() {
                menu.tab = if at == 1 { Tab::All } else { Tab::Scoped };
            }
        })
        .build(t.kit())
}

fn search(s: &State, touch: bool) -> El {
    let t = &s.theme;
    let Some(menu) = s.picker.menu() else {
        return el();
    };
    let field = TextInput::new(&menu.query)
        .label("Search models")
        .placeholder("Search models")
        .leading_icon(&SEARCH)
        .width(None)
        .on_edit_opt(|s: &mut State| s.picker.menu_mut().map(|menu| &mut menu.query));
    // The keys must work at once, but a phone would put its keyboard over the list: there the dialog itself
    // takes them and the search waits for a tap.
    let field = if touch { field } else { field.autofocus() };
    el().w_full().px(12.0).py(8.0).child(
        el().key("model-search")
            .w_full()
            .child(field.build(t.kit())),
    )
}

fn list(s: &State, menu: &Menu) -> El {
    let t = &s.theme;
    // The rows shown are worked out once for the view, here; the list is asked for a key per row on every
    // commit and for the rows that are on screen, and each asks this and not the filter again.
    let shown: Rc<[String]> = menu.shown().iter().map(|model| model.key()).collect();
    let count = shown.len();
    let keys = Rc::clone(&shown);
    let rows = col()
        .key("model-rows")
        .w_full()
        .px(6.0)
        .pb(6.0)
        .growth(GrowthSpec::default())
        .virtual_rows(
            count,
            ROW,
            move |_: &State, at| {
                Cow::Owned(keys.get(at).map(|key| row_key(key)).unwrap_or_default())
            },
            move |s: &State, at| {
                let Some(menu) = s.picker.menu() else {
                    return col();
                };
                let (current, _) = model_menu::current(s);
                shown
                    .get(at)
                    .and_then(|key| menu.find(key))
                    .map_or_else(col, |model| model_row(s, menu, model, current.as_deref()))
            },
        );
    let empty = (count == 0).then(|| {
        text("No model matches.")
            .font(type_::INTERFACE)
            .color(t.faint)
            .px(8.0)
            .py(8.0)
    });
    col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .child(rows)
        .children(empty)
}

fn model_row(s: &State, menu: &Menu, model: &ModelChoice, current: Option<&str>) -> El {
    let t = &s.theme;
    let key = model.key();
    let marked = menu.chosen.as_deref() == Some(key.as_str());
    let is_default =
        menu.models.default.as_ref().is_some_and(|default| {
            default.provider == model.provider && default.model_id == model.id
        });
    let sub = format!(
        "{} · {}{}",
        model.provider,
        tokens(model.context_window),
        if is_default { " · default" } else { "" }
    );
    let words = col()
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .child(
            text(model.name.clone())
                .font(type_::INTERFACE)
                .color(t.ink)
                .truncate(),
        )
        .child(text(sub).font(type_::META).color(t.faint).truncate());
    let scoped = menu.is_scoped(model);
    let change = (menu.tab == Tab::All).then(|| {
        let (mark, label, add) = if scoped {
            (&MINUS, "Remove from scoped models", false)
        } else {
            (&PLUS, "Add to scoped models", true)
        };
        let target = model.clone();
        el().key(format!("{}/scope", row_key(&key)))
            .role("button")
            .label(label)
            .help(label)
            .w(28.0)
            .h(28.0)
            .center()
            .hover_fill(t.sunken)
            .press_on_return()
            .on_press(move |s: &mut State| model_menu::set_scoped(s, &target, add))
            .child(icon(mark, 16.0).color(t.faint))
    });
    let (chosen, applied) = (key.clone(), model.clone());
    row()
        .key(row_key(&key))
        .role("button")
        .label(model.name.clone())
        .w_full()
        .gap(8.0)
        .pl(8.0)
        .pr(6.0)
        .py(6.0)
        .center_y()
        .fill(if marked {
            t.raised
        } else {
            rune::Color::TRANSPARENT
        })
        .hover_fill(if marked {
            t.raised
        } else {
            t.raised.alpha(0.5)
        })
        .on_press(move |s: &mut State| {
            if let Some(menu) = s.picker.menu_mut() {
                menu.chosen = Some(chosen.clone());
            }
        })
        .on_double_press(move |s: &mut State| apply_model(s, &applied))
        .child(words)
        .children((current == Some(key.as_str())).then(|| icon(&CHECK, 16.0).color(t.accent)))
        .children(change)
}

/// Applies `model` at the level the dialog shows: a double press, and Enter.
fn apply_model(s: &mut State, model: &ModelChoice) {
    let (_, level) = model_menu::current(s);
    let Some(menu) = s.picker.menu() else { return };
    let (model, level) = menu.target(model, level.as_deref());
    model_menu::apply(s, &model, &level);
}

fn thinking_section(
    t: &Theme,
    levels: &[String],
    shown: &str,
    picked: Option<ModelChoice>,
    is_default: bool,
) -> El {
    let selected = levels.iter().position(|level| level == shown);
    // Levels that cannot all be read in the room (a phone's width) keep their words whole and scroll sideways.
    let mut tabs = SegmentedControl::new(levels, selected)
        .key("thinking")
        .label("Thinking")
        .as_tabs()
        .fit();
    for (at, level) in levels.iter().enumerate() {
        tabs = tabs.segment_active_ink(at, level_ink(t, level));
    }
    let tabs = tabs
        .on_pick({
            let levels = levels.to_vec();
            move |s: &mut State, at: usize, _: &mut Tx| {
                if let (Some(menu), Some(level)) = (s.picker.menu_mut(), levels.get(at)) {
                    menu.thinking = Some(level.clone());
                }
            }
        })
        .build(t.kit());
    // Enter on a level applies, as web's `Tabs` does with `onKeyDown`.
    let tabs = el().w_full().on_key_preview(enter).child(tabs);
    let label = if is_default {
        "Default for new sessions"
    } else {
        "Make default"
    };
    let make_default = plain(label, ButtonVariant::Ghost)
        .control_size(ControlSize::Small)
        .label_with(move |_, ink| text(label).font(type_::META).color(ink))
        .help("New sessions start with this model and thinking level")
        .disabled(is_default || picked.is_none())
        .on_press({
            let level = shown.to_owned();
            move |s: &mut State| {
                if let Some(picked) = &picked {
                    model_menu::make_default(s, picked, &level);
                }
            }
        })
        .build(t.kit())
        .key("model-default");
    col()
        .w_full()
        .gap(4.0)
        .px(12.0)
        .py(8.0)
        .border_sides([1.0, 0.0, 0.0, 0.0], t.edge_soft)
        .child(
            row()
                .w_full()
                .center_y()
                .child(text("Thinking").font(type_::META).color(t.faint))
                .child(el().grow(1.0))
                .child(make_default),
        )
        .child(tabs)
}

/// The search's and the list's keys: the arrows, Home and End move the mark, Enter applies the marked model.
fn keys(s: &mut State, event: &KeyEvent, tx: &mut Tx) -> bool {
    let mods = event.mods;
    if mods.cmd || mods.ctrl || mods.alt || mods.logo {
        return false;
    }
    let Some(menu) = s.picker.menu_mut() else {
        return false;
    };
    match event.key {
        Key::Down | Key::Up => menu.move_mark(event.key == Key::Down),
        Key::Home | Key::End => menu.mark_end(event.key == Key::End),
        Key::Enter => return enter(s, event, tx),
        _ => return false,
    }
    if let Some(key) = menu.chosen.as_deref() {
        tx.scroll_into_view(row_key(key));
    }
    true
}

/// Enter applies the marked model, where web's `applyOnEnter` is: the search, the list and the thinking levels.
fn enter(s: &mut State, event: &KeyEvent, _: &mut Tx) -> bool {
    let mods = event.mods;
    if event.key != Key::Enter || mods.shift || mods.cmd || mods.ctrl || mods.alt || mods.logo {
        return false;
    }
    let Some(menu) = s.picker.menu() else {
        return false;
    };
    if menu.query.is_composing() {
        return false;
    }
    let Some(picked) = menu.picked().cloned() else {
        return false;
    };
    apply_model(s, &picked);
    true
}

/// A level the theme colours is that colour when selected; one it does not (`off`, a level a newer server adds)
/// is ink, as web's `thinkingTab`.
fn level_ink(t: &Theme, level: &str) -> rune::Color {
    t.thinking_color(level).unwrap_or(t.ink)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::Flavour;

    #[test]
    fn a_selected_level_is_in_its_colour_and_off_or_an_unknown_one_in_ink() {
        let t = Theme::new(Flavour::Mocha);
        assert_eq!(level_ink(&t, "high"), t.think_high);
        assert_eq!(level_ink(&t, "xhigh"), t.think_xhigh);
        assert_eq!(level_ink(&t, "off"), t.ink);
        assert_eq!(level_ink(&t, "ultra"), t.ink);
        // The chip's text for a level without a colour stays faint.
        assert_eq!(t.thinking("off"), t.faint);
    }
}
