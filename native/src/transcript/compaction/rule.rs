use rune::{El, el};

use crate::theme::Theme;

/// The line beside a compaction pill.
pub fn view(t: &Theme) -> El {
    el().h(1.0).grow(1.0).fill(t.edge_soft)
}
