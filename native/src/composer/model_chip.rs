//! The model chip beside the attach button (web's `toolbar/model-chip.tsx`): the model's short name and its
//! thinking level in the level's colour; pressing it opens the picker.

use rune::{El, icon, row, text};

use super::model_menu;
use crate::State;
use crate::theme::text as type_;
use crate::ui::icons::{CHEVRON_DOWN, SPARKLES};

/// A model's own name, without its provider: web's `shortName`, the last part of `provider/id`.
pub fn short_name(model: Option<&str>) -> &str {
    model.map_or("", |model| model.rsplit('/').next().unwrap_or(model))
}

/// Web's `max-w-48` on the name.
const NAME_MAX: f32 = 192.0;

pub fn view(s: &State) -> El {
    let t = &s.theme;
    let (model, level) = model_menu::current(s);
    let open = s.picker.is_open();
    let ink = if open { t.ink } else { t.muted };
    // One row, so that the name is what gives way when the toolbar is narrow (a phone with Stop beside it).
    row()
        .key("model-chip")
        .role("button")
        .label("Model")
        .help("Choose the model")
        .shrink()
        .min_w(0.0)
        .px(8.0)
        .py(4.0)
        .gap(6.0)
        .center_y()
        .fill(if open {
            t.raised
        } else {
            rune::Color::TRANSPARENT
        })
        .hover_fill(t.raised)
        // Focus stays in the message, as the other buttons beside it.
        .focusable(true)
        .keyboard_focus_only()
        .press_on_return()
        .on_press(model_menu::toggle)
        .child(icon(&SPARKLES, 14.0).color(t.accent))
        .child(
            text(short_name(model.as_deref()).to_owned())
                .font(type_::INTERFACE.mono())
                .color(ink)
                .truncate()
                .max_w(NAME_MAX)
                .shrink()
                .min_w(0.0),
        )
        .children(level.map(|level| {
            text(level.clone())
                .font(type_::INTERFACE)
                .color(t.thinking(&level))
        }))
        .child(icon(&CHEVRON_DOWN, 14.0).color(ink))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_chip_shows_the_models_own_name_without_its_provider() {
        assert_eq!(
            short_name(Some("anthropic/claude-sonnet-4-5")),
            "claude-sonnet-4-5"
        );
        assert_eq!(short_name(Some("openrouter/anthropic/sonnet")), "sonnet");
        assert_eq!(short_name(Some("plain")), "plain");
        assert_eq!(short_name(None), "");
    }
}
