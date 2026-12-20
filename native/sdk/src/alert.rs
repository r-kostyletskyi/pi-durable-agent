//! Web's `Alert` (`components/ui/alert.tsx`) in its default tone: a failure the person should notice, as a
//! danger wash with words in the danger colour.

use rune::{El, text};

use crate::theme::{Theme, text as type_};

pub fn view(t: &Theme, words: &str) -> El {
    text(words.to_owned())
        .role("alert")
        .wrap()
        .font(type_::META)
        .color(t.danger)
        .fill(t.danger.alpha(0.1))
        .px(12.0)
        .py(8.0)
}

/// Web's `Alert tone="warn"`: something to know, not a failure.
pub fn warn(t: &Theme, words: &str) -> El {
    text(words.to_owned())
        .role("status")
        .wrap()
        .font(type_::META)
        .color(t.warn)
        .fill(t.warn.alpha(0.1))
        .px(12.0)
        .py(8.0)
}
