//! A diff as web's `ui/diff/` draws one: `rune-kit`'s `DiffView` in the colours of web's `diffOptions`, and the
//! counts beside a file's name. The app's edit cards and a half's own diffs use the same look.

use rune::{El, row, text};
use rune_kit::diff::DiffLook;

use crate::theme::{Theme, text as type_, text::tabular};

/// Lines added in green and removed in red, a side with none left out.
pub fn counts(t: &Theme, added: usize, removed: usize) -> El {
    let font = tabular(type_::CODE);
    row()
        .gap(6.0)
        .children(
            (added > 0 || removed == 0).then(|| text(format!("+{added}")).font(font).color(t.ok)),
        )
        .children((removed > 0).then(|| text(format!("−{removed}")).font(font).color(t.danger)))
}

/// The diff in the colours of web's `diffOptions`, from the theme's roles.
pub fn look(t: &Theme) -> DiffLook {
    DiffLook::from_kit(t.kit())
        .bg(t.panel)
        .header(t.panel)
        .text(t.ink)
        .muted(t.muted)
        .faint(t.muted)
        .border(t.edge_soft)
        .hover(t.ink.alpha(0.06))
        // Pierre's tints: the line 20% of the hue (12% in a light flavour), its numbers 15% (9%), and the words
        // that changed the hue at 20% (15%) over the line.
        .added(
            t.tinted(t.ok, 0.2, 0.12),
            t.tinted(t.ok, 0.15, 0.09),
            t.ok.alpha(if t.flavour.dark() { 0.2 } else { 0.15 }),
        )
        .added_bar(t.ok)
        .added_number(t.ok)
        .removed(
            t.tinted(t.danger, 0.2, 0.12),
            t.tinted(t.danger, 0.15, 0.09),
            t.danger.alpha(if t.flavour.dark() { 0.2 } else { 0.15 }),
        )
        .removed_bar(t.danger)
        .removed_number(t.danger)
        .gap(t.raised)
        .separator(t.raised)
        .empty(t.sunken)
        .selected(t.info.alpha(0.16), t.info.alpha(0.3))
        .selection(t.info.alpha(0.3))
        .accent(t.info, t.on_accent)
}
