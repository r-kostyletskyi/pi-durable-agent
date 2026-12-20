use rune::{El, col};

use super::turn;
use crate::theme::Theme;

/// The room above the oldest loaded turn while more history exists: a flick upward runs into it
/// instead of stopping dead at the top, and the page that lands goes in below it. At least 60% of
/// the viewport tall, its turns at the bottom and fading out upward, as web's `min-h-[60svh]` and mask.
pub fn view(t: &Theme, viewport: f32) -> El {
    col()
        .w_full()
        .min_h(viewport * 0.6)
        .justify_end()
        .mask_fade_y(0.7, 0.0)
        .gap(20.0)
        .child(turn(t))
        .child(turn(t))
}
