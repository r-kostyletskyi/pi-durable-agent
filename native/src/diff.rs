//! An edit's diff as the tool writes it, turned into a unified patch for `rune-kit`'s diff view.
//! Ported from `web/src/lib/diff.ts`.

/// How an edit is laid out: one column of lines, or the old and the new side by side
/// (`web/src/lib/diff-layout.ts`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DiffLayout {
    #[default]
    Unified,
    Split,
}

impl DiffLayout {
    pub const ALL: [Self; 2] = [Self::Unified, Self::Split];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Unified => "unified",
            Self::Split => "split",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "unified" => Some(Self::Unified),
            "split" => Some(Self::Split),
            _ => None,
        }
    }
}

/// An edit's patch, the lines it adds and removes, and the server's truncation notice, if any.
#[derive(Debug, PartialEq)]
pub struct EditPatch {
    pub patch: String,
    pub added: usize,
    pub removed: usize,
    pub note: Option<String>,
}

/// JavaScript's `Number.MAX_SAFE_INTEGER`.
const SAFE: i64 = 9_007_199_254_740_991;

struct Hunk {
    old_start: i64,
    new_start: i64,
    old_count: i64,
    new_count: i64,
    lines: Vec<String>,
}

/// `^([+\- ]) *(\d+) (.*)$`: the sign, the line's number and its text.
fn numbered(row: &str) -> Option<(char, i64, &str)> {
    let sign = row
        .chars()
        .next()
        .filter(|c| matches!(c, '+' | '-' | ' '))?;
    let rest = row[1..].trim_start_matches(' ');
    let digits = rest
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(rest.len());
    let number = rest[..digits].parse::<u64>().ok()?;
    let text = rest[digits..].strip_prefix(' ')?;
    Some((sign, i64::try_from(number).ok()?, text))
}

/// `^ +\.\.\.$`: where the tool skipped lines.
fn is_skip(row: &str) -> bool {
    row.strip_suffix("...")
        .is_some_and(|spaces| !spaces.is_empty() && spaces.bytes().all(|b| b == b' '))
}

/// `^ … \d+ more lines$`: the tool cut the diff short.
fn is_cut(row: &str) -> bool {
    row.strip_prefix(" … ")
        .and_then(|rest| rest.strip_suffix(" more lines"))
        .is_some_and(|count| !count.is_empty() && count.bytes().all(|b| b.is_ascii_digit()))
}

/// Pi's numbered display diff as a partial unified patch, without filling in omitted context. `None`
/// for anything that is not one, or whose numbering does not add up: better no diff than a wrong one.
// shortcut: display diffs carry no end-of-file newline metadata; read the stored patch if that is ever needed.
pub fn edit_patch(diff: &str) -> Option<EditPatch> {
    let mut patch = Patch {
        old_end: 1,
        new_end: 1,
        ..Patch::default()
    };
    let rows: Vec<&str> = diff.split('\n').collect();
    for (index, raw) in rows.iter().copied().enumerate() {
        if raw.is_empty() && index == rows.len() - 1 {
            continue;
        }
        if patch.note.is_some() {
            return None;
        }
        if is_skip(raw) {
            patch.finish();
        } else if is_cut(raw) {
            patch.note = Some(raw.trim().to_owned());
            patch.finish();
        } else {
            let (sign, number, text) = numbered(raw)?;
            patch.line(sign, number, text)?;
        }
    }
    patch.finish();
    if patch.hunks.is_empty() || patch.added + patch.removed == 0 {
        return None;
    }
    Some(EditPatch {
        patch: format!("--- edit\n+++ edit\n{}\n", patch.hunks.join("\n")),
        added: patch.added as usize,
        removed: patch.removed as usize,
        note: patch.note,
    })
}

#[derive(Default)]
struct Patch {
    hunks: Vec<String>,
    current: Option<Hunk>,
    added: i64,
    removed: i64,
    note: Option<String>,
    /// Where the last hunk ended on each side: the next one must not start before.
    old_end: i64,
    new_end: i64,
}

impl Patch {
    fn finish(&mut self) {
        let Some(hunk) = self.current.take() else {
            return;
        };
        self.hunks.push(format!(
            "@@ -{},{} +{},{} @@\n{}",
            hunk.old_start - i64::from(hunk.old_count == 0),
            hunk.old_count,
            hunk.new_start - i64::from(hunk.new_count == 0),
            hunk.new_count,
            hunk.lines.join("\n")
        ));
        self.old_end = hunk.old_start + hunk.old_count;
        self.new_end = hunk.new_start + hunk.new_count;
    }

    /// Adds one numbered line, or `None` when its number does not follow the ones before it.
    fn line(&mut self, sign: char, number: i64, text: &str) -> Option<()> {
        if !(1..=SAFE).contains(&number) {
            return None;
        }
        let shift = self.added - self.removed;
        let hunk = self.current.get_or_insert_with(|| Hunk {
            old_start: if sign == '+' { number - shift } else { number },
            new_start: if sign == '+' { number } else { number + shift },
            old_count: 0,
            new_count: 0,
            lines: Vec::new(),
        });
        let expected = if sign == '+' {
            hunk.new_start + hunk.new_count
        } else {
            hunk.old_start + hunk.old_count
        };
        if hunk.old_start.abs() > SAFE
            || hunk.new_start.abs() > SAFE
            || hunk.old_start < self.old_end
            || hunk.new_start < self.new_end
            || number != expected
        {
            return None;
        }
        hunk.lines.push(format!("{sign}{text}"));
        hunk.old_count += i64::from(sign != '+');
        hunk.new_count += i64::from(sign != '-');
        self.added += i64::from(sign == '+');
        self.removed += i64::from(sign == '-');
        Some(())
    }
}

/// The counts of `edit_patch`, for a summary that does not need the patch.
pub fn diff_counts(diff: &str) -> Option<(usize, usize)> {
    edit_patch(diff).map(|adapted| (adapted.added, adapted.removed))
}

#[cfg(test)]
mod tests {
    use super::*;

    // The shape pi-durable's edit tool writes: sign, padded number, space, text.
    const DIFF: &str = "  9 const a = 1;\n-10 const name = 'old';\n+10 const name = 'new';\n+11 const extra = true;\n 11 export {};\n    ...";

    #[test]
    fn it_keeps_the_numbers_and_the_text_of_the_edit() {
        let adapted = edit_patch(DIFF).unwrap();
        assert!(
            adapted.patch.contains("@@ -9,3 +9,4 @@"),
            "{}",
            adapted.patch
        );
        assert!(adapted.patch.contains(
            "\n-const name = 'old';\n+const name = 'new';\n+const extra = true;\n export {};\n"
        ));
        assert_eq!(diff_counts(DIFF), Some((2, 1)));
    }

    #[test]
    fn it_carries_the_line_shift_across_omitted_context_without_inventing_it() {
        let adapted = edit_patch(
            "    ...\n-10 old\n+10 new\n+11 extra\n 11 after\n    ...\n 30 later\n-31 gone\n 32 end\n    ...",
        )
        .unwrap();
        assert!(
            adapted.patch.contains("@@ -10,2 +10,3 @@"),
            "{}",
            adapted.patch
        );
        assert!(
            adapted.patch.contains("@@ -30,3 +31,2 @@"),
            "{}",
            adapted.patch
        );
    }

    #[test]
    fn it_handles_an_empty_side_including_the_start_of_a_file() {
        for (diff, header, added, removed) in [
            ("+1 first\n+2 second", "@@ -0,0 +1,2 @@", 2, 0),
            ("-1 first\n-2 second", "@@ -1,2 +0,0 @@", 0, 2),
            ("    ...\n+20 inserted", "@@ -19,0 +20,1 @@", 1, 0),
            ("    ...\n-20 removed", "@@ -20,1 +19,0 @@", 0, 1),
        ] {
            let adapted = edit_patch(diff).unwrap();
            assert!(adapted.patch.contains(header), "{diff}: {}", adapted.patch);
            assert_eq!((adapted.added, adapted.removed), (added, removed));
        }
    }

    #[test]
    fn it_preserves_blank_lines_indentation_and_text_that_looks_like_diff_metadata() {
        let diff = "-1 \tпривіт 😀  \n-2 \n-3 --- old\n-4 @@ header\n+1 \tвітаю 🦄  \n+2 \n+3 +++ new\n+4 ...";
        let adapted = edit_patch(diff).unwrap();
        assert!(
            adapted.patch.contains(
                "-\tпривіт 😀  \n-\n---- old\n-@@ header\n+\tвітаю 🦄  \n+\n++++ new\n+...\n"
            ),
            "{}",
            adapted.patch
        );
    }

    #[test]
    fn it_keeps_the_servers_cut_notice_outside_the_patch() {
        let adapted = edit_patch("-1 old\n-2 other\n+1 new\n … 19 more lines").unwrap();
        assert_eq!(adapted.note.as_deref(), Some("… 19 more lines"));
        assert!(!adapted.patch.contains("more lines"));
        assert!(
            adapted.patch.contains("@@ -1,2 +1,1 @@"),
            "{}",
            adapted.patch
        );
    }

    #[test]
    fn it_rejects_malformed_text_and_inconsistent_numbering() {
        for diff in [
            "",
            "    ...",
            "-1 old\nunknown",
            "-1 old\n+2 new",
            "-0 old\n+0 new",
            "-1 old\n 4 jump",
            "-10 old\n+10 new\n    ...\n-5 earlier",
            "-1 old\n\n+1 new",
            "-1 old\n … 2 more lines\n+1 new",
            "-9007199254740992 old",
        ] {
            assert_eq!(edit_patch(diff), None, "{diff:?}");
            assert_eq!(diff_counts(diff), None, "{diff:?}");
        }
    }
}
