use rune::{El, row};
use rune_kit::Spinner;

use super::rule;
use crate::theme::Theme;
use crate::transcript::badge::{Tone, badge};
use crate::transcript::icons::LAYERS;

/// A compaction that is running now, at the end of the transcript: where its marker lands once it is done.
pub fn view(t: &Theme, retrying: bool) -> El {
    let (tone, said) = if retrying {
        (Tone::Warn, "compaction failed, retrying")
    } else {
        (Tone::Raised, "compacting earlier messages")
    };
    let ink = if retrying { t.warn } else { t.ink };
    row()
        .w_full()
        .gap(12.0)
        .center_y()
        .child(rule::view(t))
        .child(
            badge(t, tone, said, Some(&LAYERS), false)
                .child(Spinner::new().size(12.0).color(ink).build(t.kit())),
        )
        .child(rule::view(t))
}
