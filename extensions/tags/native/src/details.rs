//! The Extensions dialog's page (web's `details.tsx`): make a tag with a name and a colour, recolour, rename or
//! drop one. A session's own menu is where they are put on.

use pi_durable_agent_native_sdk::icon_button::{self, ICON_SM};
use pi_durable_agent_native_sdk::rune::{
    El, Icon, Key, KeyEvent, TextEdit, Tx, col, el, row, text, text_input,
};
use pi_durable_agent_native_sdk::rune_kit::ButtonVariant;
use pi_durable_agent_native_sdk::serde_json::json;
use pi_durable_agent_native_sdk::spinner::spinner;
use pi_durable_agent_native_sdk::text_button::{plain, primary};
use pi_durable_agent_native_sdk::theme::{Theme, text as type_};
use pi_durable_agent_native_sdk::{DetailsCx, Host, alert};

use crate::{COLORS, Tag, Tags, TagsState, hue, send};

/// `refs.ts`'s `MAX_NAME`: short enough to sit in a row.
const MAX_NAME: usize = 24;

// Lucide's icons, as `lucide-react` 1.88.0 ships them (ISC, `LICENSE.lucide`).
static PENCIL: Icon = Icon {
    name: "lucide-pencil",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"><path d="M21.174 6.812a1 1 0 0 0-3.986-3.987L3.842 16.174a2 2 0 0 0-.5.83l-1.321 4.352a.5.5 0 0 0 .623.622l4.353-1.32a2 2 0 0 0 .83-.497z"/><path d="m15 5 4 4"/></g>"#,
};
static TRASH_2: Icon = Icon {
    name: "lucide-trash-2",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"><path d="M10 11v6"/><path d="M14 11v6"/><path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6"/><path d="M3 6h18"/><path d="M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"/></g>"#,
};

/// What the page is typing and picking.
pub struct Form {
    name: TextEdit,
    color: &'static str,
    /// The tag whose colour is being picked.
    editing: Option<String>,
    /// The tag being renamed, and its new name.
    renaming: Option<String>,
    rename: TextEdit,
}

impl Default for Form {
    fn default() -> Self {
        Self {
            name: TextEdit::default(),
            color: "mauve",
            editing: None,
            renaming: None,
            rename: TextEdit::default(),
        }
    }
}

/// A change from the page landed: what it was typed or picked for is done.
pub fn landed(held: &mut Tags, name: &str) {
    let form = &mut held.form;
    match name {
        "create" => {
            form.name = TextEdit::default();
            // The next tag starts on the next hue, so a list of them is not one colour.
            let at = COLORS.iter().position(|color| *color == form.color);
            form.color = COLORS[at.map_or(0, |at| (at + 1) % COLORS.len())];
        }
        "rename" => form.renaming = None,
        "recolor" => form.editing = None,
        _ => {}
    }
}

fn form_of<S: Host>(s: &mut S) -> &mut Form {
    &mut s.store_mut().get_mut::<Tags>().form
}

fn add<S: Host>(s: &mut S) {
    let held = s.store_mut().get_mut::<Tags>();
    let name = held.form.name.text.trim().to_owned();
    if name.is_empty() || held.changes > 0 {
        return;
    }
    let color = held.form.color;
    send(s, "create", None, json!({ "name": name, "color": color }));
}

fn save_name<S: Host>(s: &mut S) {
    let held = s.store_mut().get_mut::<Tags>();
    let name = held.form.rename.text.trim().to_owned();
    let Some(id) = held.form.renaming.clone() else {
        return;
    };
    if name.is_empty() || held.changes > 0 {
        return;
    }
    send(s, "rename", None, json!({ "id": id, "name": name }));
}

/// Web's `Input`: the sunken box, `h-8 px-2`, in the interface size.
fn field(t: &Theme, input: El) -> El {
    row()
        .grow(1.0)
        .min_w(0.0)
        .h(32.0)
        .px(8.0)
        .center_y()
        .fill(t.sunken)
        .border(1.0, t.edge)
        .focus_within_ring(1.0, -1.0, t.accent)
        .child(input.w_full())
}

/// The hues, as the squares that pick one: the chosen one is ringed inside, the rest are dimmed until the pointer
/// is on them.
fn swatches<S: Host>(
    t: &Theme,
    key: &str,
    chosen: &str,
    pick: impl Fn(&mut S, &'static str) + Clone + 'static,
) -> El {
    row()
        .gap(6.0)
        .center_y()
        .flex_wrap()
        .children(COLORS.iter().map(|&color| {
            let pick = pick.clone();
            let swatch = el()
                .key(format!("{key}/{color}"))
                .w(16.0)
                .h(16.0)
                .role("button")
                .label(color)
                .help(color)
                .focusable(true)
                .keyboard_focus_only()
                .press_on_return()
                .on_press(move |s: &mut S| pick(s, color));
            if color == chosen {
                swatch.fill(hue(t, color)).border(2.0, t.ink)
            } else {
                swatch
                    .fill(hue(t, color).alpha(0.5))
                    .hover_fill(hue(t, color))
            }
        }))
}

fn add_form<S: Host>(t: &Theme, held: &Tags) -> El {
    let form = &held.form;
    let input = text_input(&form.name, type_::INTERFACE)
        .key("tags-name")
        .label("Tag name")
        .placeholder("Tag name", t.faint)
        .color(t.ink)
        .single_line()
        .max_len(MAX_NAME)
        .on_edit(|s: &mut S| &mut form_of::<S>(s).name)
        .on_submit(|s: &mut S, _| add(s));
    let ready = held.changes == 0 && !form.name.text.trim().is_empty();
    col()
        .w_full()
        .gap(6.0)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(field(t, input))
                .child(
                    primary(t, "Add")
                        .disabled(!ready)
                        .on_press(|s: &mut S| add(s))
                        .build(t.kit())
                        .key("tags-add"),
                ),
        )
        .child(
            row()
                .gap(8.0)
                .center_y()
                .child(text("Colour").font(type_::META).color(t.faint))
                .child(swatches(
                    t,
                    "tags-colour",
                    form.color,
                    |s: &mut S, color| {
                        form_of::<S>(s).color = color;
                    },
                )),
        )
}

fn rename_form<S: Host>(t: &Theme, held: &Tags, tag: &Tag) -> El {
    let input = text_input(&held.form.rename, type_::META)
        .key("tags-rename")
        .label(format!("New name for {}", tag.name))
        .color(t.ink)
        .single_line()
        .max_len(MAX_NAME)
        .on_edit(|s: &mut S| &mut form_of::<S>(s).rename)
        .on_submit(|s: &mut S, _| save_name(s))
        .on_key_preview(|s: &mut S, event: &KeyEvent, _: &mut Tx| {
            let escape = event.key == Key::Escape;
            if escape {
                form_of::<S>(s).renaming = None;
            }
            escape
        });
    let ready = held.changes == 0 && !held.form.rename.text.trim().is_empty();
    row()
        .grow(1.0)
        .min_w(0.0)
        .gap(4.0)
        .center_y()
        .child(field(t, input).h(24.0))
        .child(
            primary(t, "Save")
                .disabled(!ready)
                .on_press(|s: &mut S| save_name(s))
                .build(t.kit())
                .key("tags-rename-save"),
        )
        .child(
            plain("Cancel", ButtonVariant::GhostMuted)
                .on_press(|s: &mut S| form_of::<S>(s).renaming = None)
                .build(t.kit())
                .key("tags-rename-cancel"),
        )
}

fn sessions_with(state: &TagsState, tag: &str) -> usize {
    state
        .sessions
        .values()
        .filter(|held| held.iter().any(|id| id == tag))
        .count()
}

fn tag_row<S: Host>(t: &Theme, held: &Tags, state: &TagsState, tag: &Tag) -> El {
    let id = tag.id.clone();
    let colour = if held.form.editing.as_ref() == Some(&tag.id) {
        let id = id.clone();
        swatches(
            t,
            &format!("tags-recolour/{id}"),
            &tag.color,
            move |s: &mut S, color| {
                send(s, "recolor", None, json!({ "id": id, "color": color }));
            },
        )
    } else {
        let id = id.clone();
        el().key(format!("tags-colour-of/{id}"))
            .w(12.0)
            .h(12.0)
            .fill(hue(t, &tag.color))
            .role("button")
            .label(format!("Colour of {}", tag.name))
            .help("Change the colour")
            .focusable(true)
            .keyboard_focus_only()
            .press_on_return()
            .on_press(move |s: &mut S| {
                let form = form_of::<S>(s);
                form.renaming = None;
                form.editing = Some(id.clone());
            })
    };
    let name = if held.form.renaming.as_ref() == Some(&tag.id) {
        rename_form::<S>(t, held, tag)
    } else {
        text(tag.name.clone())
            .font(type_::META)
            .color(t.ink)
            .max_lines(1)
            .grow(1.0)
            .min_w(0.0)
            .shrink()
    };
    let count = sessions_with(state, &tag.id);
    let (renamed, current) = (id.clone(), tag.name.clone());
    let rename = icon_button::view(
        t,
        &format!("tags-rename/{id}"),
        &format!("Rename {}", tag.name),
        &PENCIL,
        ICON_SM,
        None,
    )
    .on_press(move |s: &mut S, tx: &mut Tx| {
        let form = form_of::<S>(s);
        form.editing = None;
        form.renaming = Some(renamed.clone());
        form.rename = TextEdit::new(&current);
        form.rename.set_selection(0, current.len());
        tx.focus("tags-rename", true);
    });
    let removed = id.clone();
    let delete = icon_button::view(
        t,
        &format!("tags-delete/{id}"),
        &format!("Delete {}", tag.name),
        &TRASH_2,
        ICON_SM,
        None,
    )
    .on_press(move |s: &mut S| {
        send(s, "remove", None, json!({ "id": removed }));
    });
    row()
        .key(format!("tags-row/{id}"))
        .w_full()
        .min_h(24.0)
        .py(2.0)
        .gap(8.0)
        .center_y()
        .child(colour)
        .child(name)
        .children((count > 0).then(|| {
            text(count.to_string())
                .font(type_::META)
                .color(t.faint)
                .help("Sessions with it")
        }))
        .child(rename)
        .child(delete)
}

pub fn view<S: Host>(s: &S, cx: &DetailsCx) -> El {
    let t = s.theme();
    if !(cx.enabled && cx.installed) {
        return text("Turn the extension on to tag sessions.")
            .font(type_::META)
            .color(t.faint);
    }
    let Some(held) = s.store().get::<Tags>() else {
        return spinner(14.0, t.faint);
    };
    let list = match &held.state {
        None => text("Loading…").font(type_::META).color(t.faint),
        Some(state) if state.tags.is_empty() => {
            text("No tags yet.").font(type_::META).color(t.faint)
        }
        Some(state) => col().w_full().children(
            state
                .tags
                .iter()
                .map(|tag| tag_row::<S>(t, held, state, tag)),
        ),
    };
    col()
        .w_full()
        .gap(8.0)
        .children(
            held.error
                .as_deref()
                .map(|error| alert::view(t, error).key("tags-error")),
        )
        .child(add_form::<S>(t, held).key("tags-form"))
        .child(list.key("tags-list"))
        .child(
            text("Tags live on the server, so every device sees them. Deleting one takes it off every session that had it. A session's menu puts them on.")
                .font(type_::META)
                .color(t.faint)
                .wrap()
                .key("tags-note"),
        )
}
