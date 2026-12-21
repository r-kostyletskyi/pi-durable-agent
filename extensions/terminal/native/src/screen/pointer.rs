//! The pointer on the screen: selecting text and copying it, reporting the mouse to a program that asked for it,
//! and the link under a click.

use libghostty_vt::grid_ref::GridRef;
use libghostty_vt::point::{Coordinate, Point, Space};
use libghostty_vt::{Error, fmt::Formatter, key, mouse};

use super::Screen;

/// What ends an address in plain text, besides a space.
const CLOSERS: &[char] = &['"', '\'', '<', '>', '`', '(', ')', '[', ']', '{', '}'];

impl Screen {
    /// Whether the program on the screen reads the mouse (nvim's `mouse=a`, htop, tmux).
    pub fn tracking(&self) -> bool {
        self.term.is_mouse_tracking().unwrap_or(false)
    }

    /// The mouse as the program reads it, at the cell `at`: cells are the unit, so the encoder's cell is one by one.
    pub fn report(
        &mut self,
        action: mouse::Action,
        button: Option<mouse::Button>,
        (col, row): (u16, u16),
        mods: key::Mods,
    ) -> String {
        let size = mouse::EncoderSize {
            screen_width: u32::from(self.cols),
            screen_height: u32::from(self.lines),
            cell_width: 1,
            cell_height: 1,
            padding_top: 0,
            padding_bottom: 0,
            padding_right: 0,
            padding_left: 0,
        };
        let pressed =
            matches!(action, mouse::Action::Press | mouse::Action::Motion) && button.is_some();
        if self
            .mice
            .set_options_from_terminal(&self.term)
            .set_size(size)
            .is_err()
        {
            return String::new();
        }
        self.mice
            .set_any_button_pressed(pressed)
            .set_track_last_cell(true);
        self.mouse
            .set_action(action)
            .set_button(button)
            .set_mods(mods)
            .set_position(mouse::Position {
                x: f32::from(col) + 0.5,
                y: f32::from(row) + 0.5,
            });
        let mut out = Vec::new();
        if self.mice.encode_to_vec(&self.mouse, &mut out).is_err() {
            return String::new();
        }
        String::from_utf8_lossy(&out).into_owned()
    }

    fn at(&self, (col, row): (u16, u16)) -> Result<GridRef<'_>, Error> {
        self.term.grid_ref(Point::Viewport(Coordinate {
            x: col.min(self.cols.saturating_sub(1)),
            y: u32::from(row.min(self.lines.saturating_sub(1))),
        }))
    }

    /// A press that selects: a word on the second click, a line on the third; the first drops the selection and
    /// remembers where a drag starts.
    pub fn press(&mut self, at: (u16, u16), clicks: u32) {
        let _ = self.pressed(at, clicks);
        self.stale = true;
    }

    fn pressed(&mut self, at: (u16, u16), clicks: u32) -> Result<(), Error> {
        let start = self.at(at)?;
        let anchor = self.term.point_from_grid_ref(start, Space::Screen)?;
        let picked = match clicks {
            2 => self.term.select_word(start).finish()?,
            3.. => self.term.select_line(start).finish()?,
            _ => None,
        };
        self.term.set_selection(picked)?;
        self.anchor = anchor;
        Ok(())
    }

    /// A drag from the press to `at`: the cells between, or the block they span when `block`.
    pub fn extend(&mut self, at: (u16, u16), block: bool) {
        let Some(anchor) = self.anchor else {
            return;
        };
        let picked = (|| {
            let start = self.term.grid_ref(Point::Screen(anchor))?;
            let end = self.at(at)?;
            self.term
                .set_selection(Some(self.term.select(start, end, block)))?;
            Ok::<(), Error>(())
        })();
        if picked.is_ok() {
            self.stale = true;
        }
    }

    pub fn clear(&mut self) {
        self.anchor = None;
        if self
            .term
            .selection()
            .is_ok_and(|selection| selection.is_some())
        {
            let _ = self.term.set_selection(None);
            self.stale = true;
        }
    }

    /// The selection as plain text, its trailing spaces trimmed.
    pub fn selected(&self) -> Option<String> {
        let selection = self.term.selection().ok()??;
        let mut formatter = Formatter::new(&self.term).ok()?;
        formatter.set_selection(Some(selection)).ok()?;
        let text = String::from_utf8_lossy(&formatter.format_alloc(None).ok()?).into_owned();
        (!text.is_empty()).then_some(text)
    }

    /// The link under the cell `at`: the program's own (OSC 8), else an address written in the row.
    pub fn link(&self, at: (u16, u16)) -> Option<String> {
        let cell = self.at(at).ok()?;
        let mut buf = vec![0u8; 2048];
        if let Ok(len @ 1..) = cell.hyperlink_uri(&mut buf) {
            buf.truncate(len);
            return String::from_utf8(buf).ok();
        }
        // The logical line: an address the screen wrapped goes on in the next row.
        let wrapped = |row: u16| {
            self.at((0, row))
                .and_then(|cell| cell.row())
                .and_then(|row| row.is_wrapped())
                .unwrap_or(false)
        };
        let mut first = at.1;
        while first > 0 && wrapped(first - 1) {
            first -= 1;
        }
        let mut last = at.1;
        while last + 1 < self.lines && wrapped(last) {
            last += 1;
        }
        let mut line = String::new();
        let mut cells = Vec::new();
        let mut glyph = ['\0'; 8];
        for row in first..=last {
            for col in 0..self.cols {
                let count = self
                    .at((col, row))
                    .and_then(|cell| cell.graphemes(&mut glyph))
                    .unwrap_or(0);
                if count == 0 {
                    cells.push((col, row));
                    line.push(' ');
                }
                for ch in glyph.iter().take(count) {
                    cells.push((col, row));
                    line.push(*ch);
                }
            }
        }
        address(&line, &cells, at)
    }
}

/// The `http(s)://` address in `line` that covers the cell `at`; `cells` is each character's cell.
fn address(line: &str, cells: &[(u16, u16)], at: (u16, u16)) -> Option<String> {
    let chars: Vec<char> = line.chars().collect();
    let here = cells.iter().position(|&cell| cell == at)?;
    let bound = |ch: &char| ch.is_whitespace() || CLOSERS.contains(ch);
    let start = chars[..here].iter().rposition(bound).map_or(0, |at| at + 1);
    let end = chars[here..]
        .iter()
        .position(bound)
        .map_or(chars.len(), |at| here + at);
    let word: String = chars.get(start..end)?.iter().collect();
    let from = word.find("https://").or_else(|| word.find("http://"))?;
    // A sentence's last mark is not the address's.
    let found = word[from..].trim_end_matches(['.', ',', ';', ':', '!', '?']);
    (found.len() > "http://".len()).then(|| found.to_owned())
}

#[cfg(test)]
mod tests {
    use super::address;

    fn at(line: &str, col: u16) -> Option<String> {
        let cells: Vec<(u16, u16)> = (0..line.chars().count() as u16)
            .map(|col| (col, 0))
            .collect();
        address(line, &cells, (col, 0))
    }

    #[test]
    fn an_address_is_the_run_under_the_click_without_the_sentence_around_it() {
        let line = "see (https://example.com/a?b=1). or not";
        assert_eq!(at(line, 10).as_deref(), Some("https://example.com/a?b=1"));
        assert_eq!(at(line, 1), None);
        assert_eq!(at("http://x.io, next", 3).as_deref(), Some("http://x.io"));
    }
}
