use rune::{El, text};

use crate::theme::{Theme, text as type_};

/// Pi's raw thinking: italic and muted, with a rule in the thinking colour down its left.
pub fn view(t: &Theme, words: &str) -> El {
    // Pi's thinking often ends in "\n\n", which would draw as blank lines.
    text(words.trim())
        .font(type_::UI.italic())
        .color(t.muted)
        .wrap()
        .w_full()
        .fill(t.sunken)
        .border_sides([0.0, 0.0, 0.0, 2.0], t.spark.alpha(0.3))
        .px(12.0)
        .py(10.0)
}
