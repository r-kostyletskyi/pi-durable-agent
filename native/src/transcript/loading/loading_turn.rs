use rune::{El, col, row};
use rune_kit::Skeleton;

use crate::theme::Theme;

/// Where the first turn will land: the shape of a question and an answer, pulsing. An empty screen
/// that shows this is a conversation on its way, not a conversation with nothing in it.
pub fn view(t: &Theme) -> El {
    let bar = |height: f32, share: f32| {
        Skeleton::new()
            .height(height)
            .radius(0.0)
            .color(t.raised)
            .build(t.kit())
            .w_frac(share)
    };
    col()
        .w_full()
        .gap(20.0)
        .a11y_hidden()
        .child(row().w_full().justify_end().child(bar(36.0, 1.0 / 3.0)))
        .child(
            col()
                .w_full()
                .gap(8.0)
                .child(
                    row()
                        .gap(8.0)
                        .center_y()
                        .child(bar(12.0, 1.0).w(12.0))
                        .child(bar(10.0, 1.0).w(112.0)),
                )
                .child(bar(12.0, 1.0))
                .child(bar(12.0, 11.0 / 12.0))
                .child(bar(12.0, 0.75)),
        )
        .child(bar(28.0, 0.5))
        .child(
            col()
                .w_full()
                .gap(8.0)
                .child(bar(12.0, 1.0))
                .child(bar(12.0, 5.0 / 6.0)),
        )
}
