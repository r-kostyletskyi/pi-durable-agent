//! The native half of `web.tsx`: the ponytail chip in the status bar, and its popover with the switch.

use pi_durable_agent_native_sdk::rune::{Color, El, Icon, Tx, col, el, icon, row, text};
use pi_durable_agent_native_sdk::rune_kit::{Placement, Popover};
use pi_durable_agent_native_sdk::session_switch::{self, SessionSwitch};
use pi_durable_agent_native_sdk::theme::text as type_;
use pi_durable_agent_native_sdk::{Half, Host, StatusItem, Store, popover, switch};

/// `web/icon.tsx`'s unicorn. Lucide has no horse, so the body is Tabler Icons' `horse` (Copyright (c) 2020-2026
/// Paweł Kuna, MIT, https://github.com/tabler/tabler-icons), with the horn and its notch added.
static UNICORN: Icon = Icon {
    name: "ponytail-unicorn",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"><path d="M7 10l-.85 8.507a1.357 1.357 0 0 0 1.35 1.493h.146a2 2 0 0 0 1.857 -1.257l.994 -2.486a2 2 0 0 1 1.857 -1.257h1.292a2 2 0 0 1 1.857 1.257l.994 2.486a2 2 0 0 0 1.857 1.257h.146a1.37 1.37 0 0 0 1.364 -1.494l-.864 -9.506h-8c0 -3 -3 -5 -6 -5l-3 6l2 2l3 -2"/><path d="M22 14v-2a3 3 0 0 0 -3 -3"/><path d="M8.7 6.7 8.2 1.9"/><path d="M7.7 5.1 8.9 5.6"/></g>"#,
};

/// Web's `w-64`.
const WIDTH: f32 = 256.0;

struct Ponytail {
    voice: SessionSwitch,
    open: bool,
}

impl Default for Ponytail {
    fn default() -> Self {
        Self {
            voice: SessionSwitch::new("ponytail"),
            open: false,
        }
    }
}

fn voice(store: &mut Store) -> &mut SessionSwitch {
    &mut store.get_mut::<Ponytail>().voice
}

fn press<S: Host>(s: &mut S, _tx: &mut Tx) {
    let held = s.store_mut().get_mut::<Ponytail>();
    held.open = !held.open;
    if held.open {
        session_switch::read(s, voice);
    }
}

fn view<S: Host>(s: &S, layer: &mut Vec<El>) -> Option<El> {
    s.session()?;
    let held = s.store().get::<Ponytail>()?;
    let on = held.voice.on()?;
    let t = s.theme();
    let ink = if on { t.ok } else { t.faint.alpha(0.6) };
    let chip = row()
        .key("ponytail")
        .role("button")
        .label("Ponytail mode")
        .help(format!("Ponytail mode: {}", if on { "on" } else { "off" }))
        .px(6.0)
        .py(2.0)
        .gap(6.0)
        .center_y()
        .fill(if held.open {
            t.sunken
        } else {
            Color::TRANSPARENT
        })
        .hover_fill(t.sunken)
        .focusable(true)
        .keyboard_focus_only()
        .press_on_return()
        .on_press(press::<S>)
        .child(icon(&UNICORN, 14.0).color(ink))
        .child(text("ponytail").font(type_::CODE).color(ink));
    let body = || {
        col()
            .w_full()
            .child(
                row()
                    .w_full()
                    .center_y()
                    .gap(12.0)
                    .child(
                        text("Ponytail mode")
                            .font(type_::CODE)
                            .color(t.ink)
                            .grow(1.0),
                    )
                    .child(switch::view(
                        t,
                        "ponytail-switch".to_owned(),
                        "Ponytail mode".to_owned(),
                        on,
                        move |s: &mut S| session_switch::toggle(s, !on, voice),
                    )),
            )
            .child(el().w_full().h(1.0).mt(8.0).fill(t.edge_soft))
            .child(
                text(
                    "The smallest change that works. Applies to every conversation, subagents included.",
                )
                .font(type_::CODE)
                .color(t.faint)
                .wrap()
                .w_full()
                .pt(8.0),
            )
    };
    let popover = Popover::new("ponytail-popover")
        .label("Ponytail mode")
        .trigger(chip)
        .open(held.open)
        .placement(Placement::Top)
        .width(WIDTH)
        .close_on_escape(true)
        .focus_return(true)
        .on_close(|s: &mut S| s.store_mut().get_mut::<Ponytail>().open = false);
    Some(popover::lazy(popover, held.open, body).build(t.kit(), layer))
}

pub fn half<S: Host>() -> Half<S> {
    Half {
        // Ahead of the bar's other items, beside its sibling: the two voices read as one pair.
        status: vec![StatusItem {
            id: "ponytail",
            slot: "end",
            order: -1,
            view: view::<S>,
        }],
        poll: Some(|s, tx| session_switch::poll(s, tx, voice)),
        ..Half::default()
    }
}
