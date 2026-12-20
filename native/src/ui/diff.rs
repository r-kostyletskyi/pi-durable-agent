//! An edit as a card (web's `ui/diff/diff-card.tsx`): the file above with its counts, then the lines
//! with their numbers, highlighted as code, the words that changed marked brighter. Unified or split,
//! by the `diff_layout` preference when the column has room for two sides. The lines are `rune-kit`'s
//! `DiffView`, fed the patch `diff::edit_patch` makes of the tool's display diff.

use rune::tok::TextStyle;
use rune::{El, col, row, text};
use rune_kit::diff::{DiffLook, DiffMode, DiffState, DiffView, parse};

use super::markdown::syntax_theme;
use crate::State;
use crate::diff::{DiffLayout, edit_patch};
use crate::protocol::ClientEntry;
use crate::theme::{Theme, text as type_, text::LEADING_DIFF, text::tabular};
use crate::width::Width;

/// Narrower than this, two columns are each too narrow to read: the card keeps one.
const SPLIT_FROM: f32 = 560.0;
/// What the card gives up of the transcript's column: the rows' 16 pt padding on each side, the
/// group's 1 pt border on each, and the body's indent (42 pt) and margin (14 pt).
const COLUMN_PADDING: f32 = 32.0;
const AROUND_THE_CARD: f32 = 2.0 + 42.0 + 14.0;

/// The width of a card in a transcript column `viewport` points wide: web measures the card itself
/// (`use-room.ts`); this is the same box from the column.
pub fn card_width(viewport: f32, width: Width) -> f32 {
    (viewport - COLUMN_PADDING).min(width.column().unwrap_or(f32::MAX)) - AROUND_THE_CARD
}

/// The mode a card of `width` points shows in, as the `layout` preference asks.
pub fn mode_for(layout: DiffLayout, width: f32) -> DiffMode {
    if layout == DiffLayout::Split && width >= SPLIT_FROM {
        DiffMode::Split
    } else {
        DiffMode::Unified
    }
}

/// Makes the state the card of the result entry `entry` draws from: parsing is done once, when its
/// step is open and its result is there.
pub fn prepare(s: &mut State, entry: u64, diff: &str, path: Option<&str>) {
    if s.diffs.contains_key(&entry) {
        return;
    }
    let Some(adapted) = edit_patch(diff) else {
        return;
    };
    let mut files = parse(&adapted.patch);
    // The patch names its file `edit`; the path is what picks the language.
    for file in &mut files {
        file.old_path = path.map(str::to_owned);
        file.new_path = path.map(str::to_owned);
    }
    let mut state = DiffState::new(files);
    state.set_mode(mode_for(s.diff_layout, card_width(s.viewport.0, s.width)));
    s.diffs.insert(entry, state);
}

/// The diff of the result of call `call_id`, and the entry that holds it.
fn result_of<'a>(entries: &'a [ClientEntry], call_id: &str) -> Option<(u64, &'a str)> {
    entries.iter().find_map(|entry| match entry {
        ClientEntry::ToolResult {
            id,
            call_id: call,
            diff: Some(diff),
            ..
        } if call == call_id => Some((*id, diff.as_str())),
        _ => None,
    })
}

/// The reader opened the step of call `call_id`: its card is made now if its result is here, else
/// when it arrives (`arrived`).
pub fn wanted(s: &mut State, call_id: &str, path: Option<String>) {
    match result_of(&s.conversation.entries, call_id).map(|(entry, diff)| (entry, diff.to_owned()))
    {
        Some((entry, diff)) => prepare(s, entry, &diff, path.as_deref()),
        None => {
            s.awaiting.insert(call_id.to_owned(), path);
        }
    }
}

/// Makes the cards of steps that were opened before their result came, now it has. True when one was made.
pub fn arrived(s: &mut State) -> bool {
    if s.awaiting.is_empty() {
        return false;
    }
    let found: Vec<(String, u64, String)> = s
        .awaiting
        .keys()
        .filter_map(|call| {
            result_of(&s.conversation.entries, call)
                .map(|(entry, diff)| (call.clone(), entry, diff.to_owned()))
        })
        .collect();
    for (call, entry, diff) in &found {
        let path = s.awaiting.remove(call).flatten();
        prepare(s, *entry, diff, path.as_deref());
    }
    !found.is_empty()
}

/// A card follows the column when it grows wide enough for two sides, or narrow enough for one.
pub fn follow_width(s: &mut State) {
    let mode = mode_for(s.diff_layout, card_width(s.viewport.0, s.width));
    for state in s.diffs.values_mut() {
        if state.mode() != mode {
            state.set_mode(mode);
        }
    }
}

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
fn look(t: &Theme) -> DiffLook {
    DiffLook::from_kit(t.kit())
        .bg(t.sunken)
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

/// The tool's own text in a plain block, for a diff this client cannot read as one.
fn fallback(t: &Theme, diff: &str) -> El {
    col().w_full().scroll_x().child(
        text(diff.to_owned())
            .font(type_::CODE)
            .color(t.muted)
            .px(12.0)
            .py(8.0),
    )
}

pub fn view(s: &State, key: &str, entry: u64, diff: &str, path: Option<&str>) -> El {
    let t = &s.theme;
    let adapted = edit_patch(diff);
    let header = path.map(|path| {
        row()
            .w_full()
            .h(32.0)
            .px(12.0)
            .gap(12.0)
            .center_y()
            .border_sides([0.0, 0.0, 1.0, 0.0], t.edge_soft)
            .child(
                text(path.to_owned())
                    .font(type_::CODE)
                    .color(t.muted)
                    .truncate()
                    .grow(1.0)
                    .shrink()
                    .min_w(0.0),
            )
            .children(
                adapted
                    .as_ref()
                    .map(|adapted| counts(t, adapted.added, adapted.removed)),
            )
    });
    let held = adapted.as_ref().filter(|_| s.diffs.contains_key(&entry));
    let lines = match held {
        Some(_) => DiffView::new(
            move |s: &State| &s.diffs[&entry],
            move |s: &mut State| {
                s.diffs
                    .get_mut(&entry)
                    .expect("a card's state outlives the card")
            },
        )
        .key(format!("{key}/lines"))
        .look(look(t))
        .syntax_theme(syntax_theme(t))
        .code_font(TextStyle {
            line_height: LEADING_DIFF,
            ..type_::CODE
        })
        .header_height(0.0)
        .sticky_headers(false)
        .whole(true)
        .build(s, t.kit()),
        None => fallback(t, diff),
    };
    let note = held
        .and_then(|adapted| adapted.note.as_deref())
        .map(|note| {
            text(note.to_owned())
                .font(type_::CODE)
                .color(t.muted)
                .px(12.0)
                .py(8.0)
        });
    col()
        .w_full()
        .min_w(0.0)
        .fill(t.sunken)
        .border(1.0, t.edge_soft)
        .clip_rounded(0.0)
        .children(header)
        .child(lines)
        .children(note)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prefs::Prefs;

    #[test]
    fn two_sides_need_the_layout_asked_for_and_a_card_with_room_for_them() {
        assert_eq!(mode_for(DiffLayout::Unified, 2000.0), DiffMode::Unified);
        assert_eq!(mode_for(DiffLayout::Split, 559.0), DiffMode::Unified);
        assert_eq!(mode_for(DiffLayout::Split, 560.0), DiffMode::Split);
    }

    #[test]
    fn a_card_is_the_transcripts_column_less_what_is_around_it_and_never_wider_than_the_chat() {
        let comfortable = Width::Comfortable;
        assert_eq!(card_width(400.0, comfortable), 400.0 - 32.0 - 58.0);
        // The column stops growing at the chat width: a wide window does not make a card wider, unless the
        // width setting lets the column grow.
        assert_eq!(card_width(3000.0, comfortable), 736.0 - 58.0);
        assert_eq!(card_width(3000.0, Width::Wide), 1152.0 - 58.0);
        assert_eq!(card_width(3000.0, Width::Full), 3000.0 - 32.0 - 58.0);
        // 736 - 58 = 678 holds two sides; a phone's 390 - 90 = 300 does not.
        assert!(
            card_width(3000.0, comfortable) >= SPLIT_FROM
                && card_width(390.0, comfortable) < SPLIT_FROM
        );
    }

    #[test]
    fn a_card_is_made_once_with_the_path_that_picks_its_language_and_follows_the_column() {
        let mut s = State::with(Prefs::memory());
        s.diff_layout = DiffLayout::Split;
        s.viewport = (700.0, 600.0);
        let diff = "-1 old\n+1 new\n+2 more";
        prepare(&mut s, 7, diff, Some("src/a.rs"));
        let state = &s.diffs[&7];
        let file = &state.files()[0];
        assert_eq!(file.new_path.as_deref(), Some("src/a.rs"));
        assert_eq!((file.additions(), file.deletions()), (2, 1));
        assert_eq!(state.mode(), DiffMode::Split);

        // A second ask keeps the card the reader may have scrolled or folded.
        prepare(&mut s, 7, "-1 other", None);
        assert_eq!(s.diffs[&7].files()[0].additions(), 2);

        s.viewport = (400.0, 600.0);
        follow_width(&mut s);
        assert_eq!(s.diffs[&7].mode(), DiffMode::Unified);

        // Text that is no edit's diff makes no card: the view falls back to the tool's own words.
        prepare(&mut s, 8, "unrecognized", None);
        assert!(!s.diffs.contains_key(&8));
    }
}
