//! What the sheet holds (web's `settings-content.tsx`): the open session's model and folder, the extensions'
//! switches, the server's addresses, and the footer's buttons for the dialogs and the restart.

use rune::{El, ScrollSpec, col, el, row, text};

use super::{appearance, extensions, extensions_dialog, server};
use crate::State;
use crate::theme::{Theme, text as type_};
use crate::ui::icon_button::{self, ICON};
use crate::ui::icons::{PALETTE, PUZZLE, ROTATE_CW};

/// Web's `<section className="flex flex-col gap-1.5 p-3">`: a small heading over its rows.
pub fn section(t: &Theme, title: &str, rows: Vec<El>) -> El {
    col()
        .key(format!("settings/{title}"))
        .w_full()
        .gap(6.0)
        .padding(12.0)
        .child(text(title.to_owned()).font(type_::META).color(t.faint))
        .children(rows)
}

/// Web's `Separator`: a hairline in the soft edge.
pub fn separator(t: &Theme, key: &str) -> El {
    el().key(key.to_owned()).w_full().h(1.0).fill(t.edge_soft)
}

/// A label that does not shrink and a value in mono that is cut when it does not fit.
pub fn line(t: &Theme, label: &str, value: &str) -> El {
    row()
        .key(format!("settings/{label}"))
        .w_full()
        .gap(12.0)
        .items_baseline()
        .justify_between()
        .child(text(label.to_owned()).font(type_::META).color(t.faint))
        .child(
            text(value.to_owned())
                .font(type_::CODE)
                .color(t.muted)
                .truncate()
                .shrink()
                .min_w(0.0),
        )
}

pub fn view(s: &State) -> El {
    let t = &s.theme;
    let session = s
        .current
        .and_then(|id| s.rows.iter().find(|row| row.id == id));
    let mut sections = vec![section(
        t,
        "Session",
        vec![
            line(
                t,
                "model",
                session.and_then(|row| row.model.as_deref()).unwrap_or(""),
            ),
            line(
                t,
                "folder",
                session.and_then(|row| row.cwd.as_deref()).unwrap_or(""),
            ),
        ],
    )];
    sections.extend(extensions::toggles(s));
    sections.extend(
        crate::extensions::settings_sections(s)
            .into_iter()
            .map(|(title, drawn)| section(t, title, vec![drawn])),
    );
    sections.push(server::addresses(s));
    // A hairline between sections, as web's `Separator`.
    let mut body = col().w_full();
    for (at, one) in sections.into_iter().enumerate() {
        if at > 0 {
            body = body.child(separator(t, &format!("settings/rule/{at}")));
        }
        body = body.child(one);
    }
    col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(
            col()
                .key("settings-scroll")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec::default())
                .child(body),
        )
        .child(footer(t))
}

fn footer(t: &Theme) -> El {
    row()
        .w_full()
        .gap(4.0)
        .px(12.0)
        .py(8.0)
        .center_y()
        .border_sides([1.0, 0.0, 0.0, 0.0], t.edge_soft)
        .child(
            icon_button::view(t, "settings-extensions", "Extensions", &PUZZLE, ICON, None)
                .on_press(extensions_dialog::open),
        )
        .child(
            icon_button::view(
                t,
                "settings-appearance",
                "Appearance: theme",
                &PALETTE,
                ICON,
                None,
            )
            .on_press(appearance::open),
        )
        .child(el().grow(1.0))
        .child(
            icon_button::view(
                t,
                "settings-restart",
                "Restart the server: running work resumes",
                &ROTATE_CW,
                ICON,
                None,
            )
            .on_press(server::restart),
        )
}
