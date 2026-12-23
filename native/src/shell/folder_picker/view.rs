//! The picker's dialog: `rune-kit`'s `Dialog` (the whole window on a phone, a card from `sm` up), the Up button and the
//! breadcrumb, two lists, and the footer with Show hidden, Cancel and Open.

use pi_durable_agent_native_sdk as sdk;
use std::rc::Rc;

use rune::{Cx, El, GrowthSpec, ScrollSpec, Tx, col, el, icon, row, text};
use rune_kit::{ButtonVariant, Checkbox};

use super::key as press_key;
use super::{
    Browse, FolderPicker, close, crumbs, dir_key, go, open_in, set_hidden, toggle_favourite,
};
use crate::State;
use crate::api::Dir;
use crate::theme::{SM, Theme, text as type_};
use crate::ui::dialog::{self, Spec};
use crate::ui::icon_button;
use crate::ui::icons::{ARROW_UP, FOLDER, HOUSE, LAPTOP, STAR};
use crate::ui::text_button::{answer, plain, primary};

/// Web's `sm:max-w-3xl` and `sm:h-[min(44rem,88dvh)]`.
const WIDTH: f32 = 768.0;
const HEIGHT: f32 = 704.0;
/// Web's `w-44`: the left list.
const LEFT: f32 = 176.0;
/// Web's `size-9`, the Up button.
const UP: f32 = 36.0;
/// A folder of the right list: `py-1.5` around a line of `text-interface`.
const RIGHT_ROW: f32 = 34.5;

const LEFT_PANE: &str = "pick/left";
const RIGHT_PANE: &str = "pick/right";

/// The dialog's layer over the whole window, when the picker is open.
pub fn layer(s: &State, cx: &Cx<State>) -> Option<El> {
    let FolderPicker::Open(browse) = &s.folder_picker else {
        return None;
    };
    let t = &s.theme;
    let body = col()
        .key("pick")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(toolbar(t, browse))
        .child(lists(s, browse));
    Some(dialog::layer(
        s,
        cx,
        Spec {
            key: "folder-picker",
            title: "New session: pick a folder",
            description: "",
            actions: Vec::new(),
            width: WIDTH,
            height: Some(HEIGHT),
            focus_return: "home-new",
        },
        body,
        Some(footer(s, browse, cx.window_size().0 < SM)),
        |s: &mut State| close(s),
    ))
}

/// The Up button and the path as a breadcrumb: a press on a part goes there, the last is where it is.
fn toolbar(t: &Theme, browse: &Browse) -> El {
    let parent = browse.page.as_ref().and_then(|page| page.parent.clone());
    let up = icon_button::view(t, "pick/up", "Up", &ARROW_UP, UP, None)
        .fill(t.raised)
        .on_press(move |s: &mut State| {
            if let Some(parent) = &parent {
                go(s, parent, false);
            }
        });
    let trail = crumbs(browse.picked());
    let last = trail.len().saturating_sub(1);
    let parts = trail
        .into_iter()
        .enumerate()
        .flat_map(|(at, (name, path))| {
            let separator = (at > 0).then(|| text("›").font(type_::CODE).color(t.faint).mx(4.0));
            let part = if at == last {
                text(name).font(type_::CODE).color(t.ink)
            } else {
                text(name)
                    .font(type_::CODE)
                    .color(t.muted)
                    .role("button")
                    .focusable(true)
                    .keyboard_focus_only()
                    .press_on_return()
                    .hover_fill(t.raised)
                    .on_press(move |s: &mut State| go(s, &path, false))
            };
            separator.into_iter().chain(std::iter::once(part))
        });
    row()
        .w_full()
        .px(16.0)
        .py(12.0)
        .gap(8.0)
        .center_y()
        .child(up)
        .child(
            row()
                .key("pick/crumbs")
                .grow(1.0)
                .min_w(0.0)
                .px(8.0)
                .py(6.0)
                .center_y()
                .fill(t.sunken)
                .clip_rounded(0.0)
                .children(parts),
        )
}

/// A star, a folder's name: one row of the left list. `folder` is what Enter starts a session in.
fn left_row(t: &Theme, key: String, folder: &str, label: &str, mark: El, on: bool) -> El {
    let to = folder.to_owned();
    let (own, folder_key, remembered) = (key.clone(), folder.to_owned(), key.clone());
    let name = row()
        .key(key)
        .role("button")
        .label(label.to_owned())
        .grow(1.0)
        .min_w(0.0)
        .px(0.0)
        .center_y()
        .focusable(true)
        .keyboard_focus_only()
        .press_on_return()
        .on_press(move |s: &mut State| go(s, &to, false))
        .on_focus_change({
            let folder = folder.to_owned();
            move |s: &mut State, focused: bool, _: &mut Tx| {
                if focused && let FolderPicker::Open(browse) = &mut s.folder_picker {
                    browse.selected = Some(folder.clone());
                    // Shift+Tab from the other list comes back to this row.
                    browse.left_at = Some(remembered.clone());
                }
            }
        })
        .on_key(move |s: &mut State, event: &rune::KeyEvent, tx: &mut Tx| {
            press_key(s, tx, event, &own, &folder_key, false)
        })
        .child(
            text(label.to_owned())
                .font(type_::INTERFACE)
                .color(if on { t.ink } else { t.muted })
                .max_lines(1),
        );
    row()
        .w_full()
        .px(8.0)
        .py(6.0)
        .gap(8.0)
        .center_y()
        .fill(if on {
            t.raised
        } else {
            rune::Color::TRANSPARENT
        })
        .hover_fill(t.raised)
        .child(mark)
        .child(name)
}

fn star(t: &Theme, folder: &str, favourite: bool, loaded: bool) -> El {
    let ink = if favourite { t.warn } else { t.muted };
    let mark = el()
        .key(format!("pick/star/{folder}"))
        .role("button")
        .label("Favourite")
        .help("Favourite")
        .w(16.0)
        .h(16.0)
        .center()
        .child(icon(&STAR, 16.0).color(ink));
    if loaded {
        let folder = folder.to_owned();
        mark.focusable(true)
            .keyboard_focus_only()
            .press_on_return()
            .on_press(move |s: &mut State| toggle_favourite(s, &folder))
    } else {
        mark
    }
}

fn section(t: &Theme, title: &str) -> El {
    text(title.to_owned())
        .font(type_::META)
        .color(t.faint)
        .px(8.0)
        .pt(8.0)
        .pb(4.0)
}

fn lists(s: &State, browse: &Browse) -> El {
    let t = &s.theme;
    let home = browse.page.as_ref().map(|page| page.home.clone());
    let kept = browse.kept();
    let active = |folder: &str| folder == browse.picked() || kept == Some(folder);
    let mut left = col()
        .key(LEFT_PANE)
        .w_full()
        .gap(2.0)
        .pr(4.0)
        .child(left_row(
            t,
            "pick/left/home".to_owned(),
            home.as_deref().unwrap_or(""),
            "Home",
            icon(&HOUSE, 16.0).color(t.muted),
            kept.is_some() && kept == home.as_deref(),
        ))
        .child(left_row(
            t,
            "pick/left/root".to_owned(),
            "/",
            "Computer",
            icon(&LAPTOP, 16.0).color(t.muted),
            kept == Some("/"),
        ));
    let favourites: Vec<&String> = browse
        .favourites
        .iter()
        .filter(|folder| browse.offered(folder))
        .collect();
    if !favourites.is_empty() {
        left = left.child(section(t, "Favourites"));
        for folder in favourites {
            left = left.child(left_row(
                t,
                format!("pick/fav/{folder}"),
                folder,
                folder.rsplit('/').next().unwrap_or(folder),
                star(t, folder, true, browse.favourites_loaded),
                active(folder),
            ));
        }
    }
    let recents = browse.recents();
    if !recents.is_empty() {
        left = left.child(section(t, "Recent"));
        for folder in recents {
            left = left.child(left_row(
                t,
                format!("pick/recent/{folder}"),
                folder,
                folder.rsplit('/').next().unwrap_or(folder),
                star(t, folder, false, browse.favourites_loaded),
                active(folder),
            ));
        }
    }

    // The pane takes the keys itself too: a folder with no row has nothing else to stand on, and Left and Enter must
    // still work there.
    let pane = col()
        .key(RIGHT_PANE)
        .w_full()
        .padding(4.0)
        .focusable(true)
        .keyboard_focus_only()
        .on_key(|s: &mut State, event: &rune::KeyEvent, tx: &mut Tx| {
            press_key(s, tx, event, RIGHT_PANE, "", true)
        });
    let pane = if browse.error {
        pane.child(
            text("Cannot read that folder.")
                .font(type_::META)
                .color(t.danger)
                .px(8.0)
                .py(6.0)
                .border(1.0, t.danger.alpha(0.5)),
        )
    } else {
        let dirs: Rc<[Dir]> = browse.subs().into();
        let keys = Rc::clone(&dirs);
        let (theme, kept) = (*t, kept.map(str::to_owned));
        pane.child(col().w_full().growth(GrowthSpec::default()).virtual_rows(
            dirs.len(),
            RIGHT_ROW,
            move |_: &State, i| dir_key(&keys[i].path).into(),
            move |_: &State, i| dir_row(&theme, &dirs[i], kept.as_deref() == Some(&dirs[i].path)),
        ))
    };
    let rows = pane;
    row()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(8.0)
        .px(16.0)
        .child(scroll("pick/left-scroll", left).w(LEFT))
        .child(
            scroll("pick/right-scroll", rows)
                .grow(1.0)
                .border(1.0, t.edge_soft),
        )
}

/// A folder of the right list: Down and Up walk the list, Right opens it, Left goes up, Enter starts a session in it.
fn dir_row(t: &Theme, dir: &Dir, picked: bool) -> El {
    let (own, folder, pressed, focused) = (
        dir_key(&dir.path),
        dir.path.clone(),
        dir.path.clone(),
        dir.path.clone(),
    );
    row()
        .key(own.clone())
        .role("button")
        .label(dir.name.clone())
        .w_full()
        .h(RIGHT_ROW)
        .px(8.0)
        .gap(8.0)
        .center_y()
        .fill(if picked {
            t.raised
        } else {
            rune::Color::TRANSPARENT
        })
        .hover_fill(t.raised)
        .focusable(true)
        .keyboard_focus_only()
        .press_on_return()
        .on_press(move |s: &mut State| go(s, &pressed, false))
        .on_focus_change(move |s: &mut State, on: bool, _: &mut Tx| {
            if on && let FolderPicker::Open(browse) = &mut s.folder_picker {
                browse.selected = Some(focused.clone());
            }
        })
        .on_key(move |s: &mut State, event: &rune::KeyEvent, tx: &mut Tx| {
            press_key(s, tx, event, &own, &folder, true)
        })
        .child(icon(&FOLDER, 16.0).color(t.info))
        .child(
            text(dir.name.clone())
                .font(type_::INTERFACE)
                .color(t.ink)
                .max_lines(1)
                .shrink()
                .min_w(0.0),
        )
}

fn scroll(key: &str, content: El) -> El {
    col()
        .key(key)
        .min_h(0.0)
        .h_full()
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(content.growth(GrowthSpec::default()))
}

/// The extensions' options above the row of buttons (web's footer), each given the folder picked so far and why it
/// cannot go ahead; Open waits while one says so, or while their `place` runs.
fn footer(s: &State, browse: &Browse, narrow: bool) -> El {
    let t = &s.theme;
    let here = browse.here();
    let cwd = browse.fresh().then_some(here.as_str());
    let mut layer = Vec::new();
    let mut held = browse.opening;
    let options: Vec<El> = crate::extensions::new_session(s)
        .map(|(folder, option)| {
            let blocked = (option.blocked)(s);
            held |= blocked.is_some();
            let refused = match &browse.problem {
                Some((id, message)) if *id == option.id => Some(message.as_str()),
                _ => blocked.as_deref(),
            };
            let cx = sdk::PickerCx {
                cwd,
                refused,
                narrow,
            };
            row()
                .key(format!("pick/option/{folder}:{}", option.id))
                .w_full()
                .child((option.view)(s, &cx, &mut layer))
        })
        .collect();
    let open = answer(primary(t, "Open"), "Open", true)
        .disabled(held)
        .on_press(move |s: &mut State| open_in(s, &here))
        .build(t.kit())
        .key("pick/open");
    let buttons = row()
        .w_full()
        .gap(12.0)
        .center_y()
        .child(
            Checkbox::new(browse.hidden)
                .label("Show hidden")
                .on_toggle(move |s: &mut State| {
                    let now =
                        matches!(&s.folder_picker, FolderPicker::Open(browse) if browse.hidden);
                    set_hidden(s, !now);
                })
                .build(t.kit()),
        )
        .child(el().grow(1.0))
        .child(
            answer(plain("Cancel", ButtonVariant::Neutral), "Cancel", false)
                .on_press(|s: &mut State| close(s))
                .build(t.kit())
                .key("pick/cancel"),
        )
        .child(open);
    col()
        .w_full()
        .gap(8.0)
        .children(options)
        .child(buttons)
        .children(layer)
}
