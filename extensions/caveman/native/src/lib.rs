//! The native half of `web.tsx`: the caveman chip in the status bar, and its popover with the switch.

use pi_durable_agent_native_sdk::rune::{Color, El, Icon, Tx, col, el, icon, row, text};
use pi_durable_agent_native_sdk::rune_kit::{Placement, Popover};
use pi_durable_agent_native_sdk::session_switch::{self, SessionSwitch};
use pi_durable_agent_native_sdk::theme::text as type_;
use pi_durable_agent_native_sdk::{Half, Host, StatusItem, Store, popover, switch};

/// Lucide's `stone`, as `lucide-react` 1.88.0 ships it (ISC, `LICENSE.lucide`).
static STONE: Icon = Icon {
    name: "lucide-stone",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"><path d="M11.264 2.205A4 4 0 0 0 6.42 4.211l-4 8a4 4 0 0 0 1.359 5.117l6 4a4 4 0 0 0 4.438 0l6-4a4 4 0 0 0 1.576-4.592l-2-6a4 4 0 0 0-2.53-2.53z"/><path d="M11.99 22 14 12l7.822 3.184"/><path d="M14 12 8.47 2.302"/></g>"#,
};

/// Web's `w-64`.
const WIDTH: f32 = 256.0;

struct Caveman {
    voice: SessionSwitch,
    open: bool,
}

impl Default for Caveman {
    fn default() -> Self {
        Self {
            voice: SessionSwitch::new("caveman"),
            open: false,
        }
    }
}

fn voice(store: &mut Store) -> &mut SessionSwitch {
    &mut store.get_mut::<Caveman>().voice
}

fn press<S: Host>(s: &mut S, _tx: &mut Tx) {
    let held = s.store_mut().get_mut::<Caveman>();
    held.open = !held.open;
    if held.open {
        session_switch::read(s, voice);
    }
}

fn view<S: Host>(s: &S, layer: &mut Vec<El>) -> Option<El> {
    s.session()?;
    let held = s.store().get::<Caveman>()?;
    let on = held.voice.on()?;
    let t = s.theme();
    let ink = if on { t.accent } else { t.faint.alpha(0.6) };
    let chip = row()
        .key("caveman")
        .role("button")
        .label("Caveman voice")
        .help(format!("Caveman voice: {}", if on { "on" } else { "off" }))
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
        .child(icon(&STONE, 14.0).color(ink))
        .child(text("caveman").font(type_::CODE).color(ink));
    let body = || {
        col()
            .w_full()
            .child(
                row()
                    .w_full()
                    .center_y()
                    .gap(12.0)
                    .child(
                        text("Caveman voice")
                            .font(type_::CODE)
                            .color(t.ink)
                            .grow(1.0),
                    )
                    .child(switch::view(
                        t,
                        "caveman-switch".to_owned(),
                        "Caveman voice".to_owned(),
                        on,
                        move |s: &mut S| session_switch::toggle(s, !on, voice),
                    )),
            )
            .child(el().w_full().h(1.0).mt(8.0).fill(t.edge_soft))
            .child(
                text(
                    "Terse replies, every technical fact kept. Applies to every conversation you start, \
                     never to subagents.",
                )
                .font(type_::CODE)
                .color(t.faint)
                .wrap()
                .w_full()
                .pt(8.0),
            )
    };
    let popover = Popover::new("caveman-popover")
        .label("Caveman voice")
        .trigger(chip)
        .open(held.open)
        .placement(Placement::Top)
        .width(WIDTH)
        .close_on_escape(true)
        .focus_return(true)
        .on_close(|s: &mut S| s.store_mut().get_mut::<Caveman>().open = false);
    Some(popover::lazy(popover, held.open, body).build(t.kit(), layer))
}

pub fn half<S: Host>() -> Half<S> {
    Half {
        // Ahead of the bar's other items, beside its sibling: the two voices read as one pair.
        status: vec![StatusItem {
            id: "caveman",
            slot: "end",
            order: -1,
            view: view::<S>,
        }],
        poll: Some(|s, tx| session_switch::poll(s, tx, voice)),
        ..Half::default()
    }
}
