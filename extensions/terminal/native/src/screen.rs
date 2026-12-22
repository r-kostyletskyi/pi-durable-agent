//! One tab's screen: Ghostty's terminal fed with what the shell sent, and its rows as Rune's grid draws them.
//! Only rows Ghostty marks dirty are built again; an unchanged row keeps its `Rc`, so Rune keeps its shaping.

use std::rc::Rc;

use libghostty_vt::color::{Palette, Rgb};
use libghostty_vt::effect::{self, ClipboardMime};
use libghostty_vt::paste::Options;
use libghostty_vt::point::Coordinate;
use libghostty_vt::render::{CellIterator, Dirty, RenderState, RowIterator};
use libghostty_vt::screen::CellWide;
use libghostty_vt::search::Search;
use libghostty_vt::style::{Style, Underline};
use libghostty_vt::terminal::{CursorStyle, ScrollViewport, Terminal};
use libghostty_vt::{Error, report::SizeReportSize};
use libghostty_vt::{key, mouse};
use pi_durable_agent_native_sdk::rune::{Color, GridRow, Span, TextStyle};
use pi_durable_agent_native_sdk::theme::{Flavour, Theme};

use crate::keys::Press;

mod find;
mod pointer;

/// Lines kept above the screen.
const SCROLLBACK: usize = 10_000;
const BOLD: f32 = 600.0;

/// What Ghostty asks the shell to be told: answers to queries, and pastes.
struct Replies {
    out: Vec<u8>,
    size: SizeReportSize,
}

impl effect::OnPtyWrite for Replies {
    fn on_pty_write(&mut self, _: &Terminal<'_>, data: &[u8]) {
        self.out.extend_from_slice(data);
    }
}

impl effect::OnSize for Replies {
    fn on_size(&mut self, _: &Terminal<'_>) -> Option<SizeReportSize> {
        Some(self.size)
    }
}

impl effect::OnDeviceAttributes for Replies {
    fn on_device_attributes(&mut self, _: &Terminal<'_>) -> Option<effect::DeviceAttributes> {
        Some(effect::DeviceAttributes {
            primary: effect::PrimaryDeviceAttributes::new(
                effect::ConformanceLevel::VT220,
                &[effect::DeviceAttributeFeature::ANSI_COLOR],
            ),
            secondary: effect::SecondaryDeviceAttributes {
                device_type: effect::DeviceType::VT220,
                firmware_version: 1,
                rom_cartridge: 0,
            },
            tertiary: effect::TertiaryDeviceAttributes::default(),
        })
    }
}

pub struct Screen {
    term: Terminal<'static>,
    render: RenderState<'static>,
    row_iter: RowIterator<'static>,
    cell_iter: CellIterator<'static>,
    encoder: key::Encoder<'static>,
    event: key::Event<'static>,
    mice: mouse::Encoder<'static>,
    mouse: mouse::Event<'static>,
    plain: Style,
    flavour: Option<Flavour>,
    /// Where a selecting drag began, in the screen's rows (scrollback included), so it holds while the view scrolls.
    anchor: Option<Coordinate>,
    search: Option<Search<'static>>,
    /// The match picked last, as `(index, total)`; index 0 is the newest.
    pub found: Option<(usize, usize)>,
    /// The search's hits on the screen: row, first column, last column.
    marks: Vec<(u16, u16, u16)>,
    /// A change Ghostty does not mark (the selection, the hits): every row is built again.
    stale: bool,
    selected: Color,
    hit: Color,
    pub rows: Vec<Rc<GridRow>>,
    /// The cursor's cell, while it shows on the screen.
    pub cursor: Option<(u16, u16)>,
    /// The cursor's shape the program asked for (DECSCUSR); a block is drawn into the row, a bar or an underline over it.
    pub shape: CursorStyle,
    pub cursor_color: Color,
    pub background: Color,
    pub cols: u16,
    pub lines: u16,
    /// Wheel travel not yet a whole line.
    scroll: f32,
}

/// Rune's colour as Ghostty's: the theme's colours go in through their sRGB hex.
fn rgb(color: Color) -> Rgb {
    let hex = color.hex();
    let byte = |at: usize| u8::from_str_radix(hex.get(at..at + 2).unwrap_or("00"), 16).unwrap_or(0);
    Rgb {
        r: byte(1),
        g: byte(3),
        b: byte(5),
    }
}

fn color(rgb: Rgb) -> Color {
    Color::srgb_u8(rgb.r, rgb.g, rgb.b)
}

impl Screen {
    pub fn new(cols: u16, lines: u16, cell: (f32, f32)) -> Result<Screen, Error> {
        let mut term = Terminal::new(cols, lines)?;
        term.set_scrollback_max_lines(Some(SCROLLBACK))?
            .set_terminfo_name("xterm-256color")?;
        term.register_effects(Replies {
            out: Vec::new(),
            size: size_report(cols, lines, cell),
        })?
        .with_on_pty_write()?
        .with_on_size()?
        .with_on_device_attributes()?;
        Ok(Screen {
            term,
            render: RenderState::new()?,
            row_iter: RowIterator::new()?,
            cell_iter: CellIterator::new()?,
            encoder: key::Encoder::new()?,
            event: key::Event::new()?,
            mice: mouse::Encoder::new()?,
            mouse: mouse::Event::new()?,
            plain: Style::default(),
            flavour: None,
            anchor: None,
            search: None,
            found: None,
            marks: Vec::new(),
            stale: false,
            selected: Color::TRANSPARENT,
            hit: Color::TRANSPARENT,
            rows: Vec::new(),
            cursor: None,
            shape: CursorStyle::Block,
            cursor_color: Color::TRANSPARENT,
            background: Color::TRANSPARENT,
            cols,
            lines,
            scroll: 0.0,
        })
    }

    /// Feeds what the shell sent; answers what it asked, unless this is a replay of what it asked long ago.
    pub fn feed(&mut self, data: &[u8], replay: bool) -> String {
        self.term.vt_write(data);
        let replies = self.replies();
        if replay { String::new() } else { replies }
    }

    fn replies(&mut self) -> String {
        match self.term.effect_handler_mut::<Replies>() {
            Ok(handler) => String::from_utf8_lossy(&std::mem::take(&mut handler.out)).into_owned(),
            Err(_) => String::new(),
        }
    }

    pub fn resize(&mut self, cols: u16, lines: u16, cell: (f32, f32)) {
        if (cols, lines) == (self.cols, self.lines) {
            return;
        }
        let size = size_report(cols, lines, cell);
        if self
            .term
            .resize(cols, lines, size.cell_width, size.cell_height)
            .is_ok()
        {
            (self.cols, self.lines) = (cols, lines);
            if let Ok(handler) = self.term.effect_handler_mut::<Replies>() {
                handler.size = size;
            }
        }
    }

    /// What a key sends to the shell, encoded for the modes the shell asked for.
    pub fn key(&mut self, press: &Press) -> String {
        self.encoder.set_options_from_terminal(&self.term);
        self.event
            .set_action(key::Action::Press)
            .set_key(press.key)
            .set_mods(press.mods)
            .set_consumed_mods(press.consumed)
            .set_utf8(press.text.clone());
        if let Some(base) = press.unshifted {
            self.event.set_unshifted_codepoint(base);
        }
        let mut out = Vec::new();
        if self.encoder.encode_to_vec(&self.event, &mut out).is_err() {
            return String::new();
        }
        // Typing goes back to the live screen and drops the selection, as every terminal does.
        let _ = self.term.scroll_viewport(ScrollViewport::Bottom);
        self.clear();
        String::from_utf8_lossy(&out).into_owned()
    }

    /// Text pasted: bracketed when the shell asked for it, its newlines as returns otherwise.
    pub fn paste(&mut self, text: &str) -> String {
        let mimes = [ClipboardMime::new(b"text/plain")];
        // As web's xterm: a multi-line paste is not held back for a question.
        let options = Options::new().with_allow_unsafe(true);
        let pasted = self
            .term
            .paste(options, &mimes, |_, out| out.write_all(text.as_bytes()));
        let _ = self.term.scroll_viewport(ScrollViewport::Bottom);
        if pasted.is_ok() {
            self.replies()
        } else {
            String::new()
        }
    }

    /// Wheel travel in points over the cell `at`: a program that reads the mouse gets wheel buttons, the main screen
    /// scrolls its scrollback, and a full-screen program that does not read the mouse gets arrow keys.
    pub fn wheel(&mut self, dy: f32, cell_h: f32, at: (u16, u16)) -> String {
        self.scroll += dy / cell_h;
        let lines = self.scroll.trunc();
        self.scroll -= lines;
        if lines == 0.0 {
            return String::new();
        }
        let count = lines.abs() as usize;
        if self.tracking() {
            // Content follows the fingers: moving it down is the wheel turned up.
            let button = if lines > 0.0 {
                mouse::Button::Four
            } else {
                mouse::Button::Five
            };
            return (0..count)
                .map(|_| self.report(mouse::Action::Press, Some(button), at, key::Mods::empty()))
                .collect();
        }
        let alternate = self
            .term
            .active_screen()
            .is_ok_and(|screen| screen == libghostty_vt::screen::Screen::Alternate);
        if !alternate {
            let _ = self
                .term
                .scroll_viewport(ScrollViewport::Delta(-(lines as isize)));
            return String::new();
        }
        let arrow = if lines > 0.0 { "\u{1b}OA" } else { "\u{1b}OB" };
        arrow.repeat(count)
    }

    /// Builds the rows Ghostty marks dirty, all of them when the theme moved. True when anything changed.
    pub fn draw(&mut self, t: &Theme, style: TextStyle) -> bool {
        if self.flavour != Some(t.flavour) {
            let _ = self.paint(t);
        }
        self.mark();
        self.build(style).unwrap_or(false)
    }

    fn paint(&mut self, t: &Theme) -> Result<(), Error> {
        let mut palette = Palette::default();
        for (slot, ansi) in palette.0.iter_mut().zip(t.ansi) {
            *slot = rgb(ansi);
        }
        self.term
            .set_default_fg_color(Some(rgb(t.ink)))?
            .set_default_bg_color(Some(rgb(t.sunken)))?
            .set_default_cursor_color(Some(rgb(t.accent)))?
            .set_default_color_palette(Some(palette))?;
        self.flavour = Some(t.flavour);
        // Web's `selectionBackground`; the hits in the warning tone, faint enough to read through.
        self.selected = t.raised;
        self.hit = t.warn.alpha(0.3);
        self.rows.clear();
        Ok(())
    }

    fn build(&mut self, style: TextStyle) -> Result<bool, Error> {
        let Screen {
            term,
            render,
            row_iter,
            cell_iter,
            plain,
            rows,
            cursor,
            shape,
            cursor_color,
            background,
            marks,
            stale,
            selected,
            hit,
            ..
        } = self;
        let snapshot = render.update(term)?;
        let dirty = snapshot.dirty()?;
        let lines = usize::from(snapshot.rows()?);
        let full = dirty == Dirty::Full || rows.len() != lines || *stale;
        let shown = snapshot.cursor()?;
        let caret = shown
            .viewport
            .filter(|_| shown.visible)
            .map(|at| (at.x, at.y));
        let same = caret == *cursor && shown.visual_style == *shape;
        if dirty == Dirty::Clean && !full && same {
            return Ok(false);
        }
        let colors = snapshot.colors()?;
        let (ink, ground) = (color(colors.foreground), color(colors.background));
        // The cursor is drawn into its row, inverse, so the character under it still reads: when it moves, its
        // old and new rows are built again even where Ghostty marks neither.
        let moved = if same {
            [None, None]
        } else {
            [cursor.map(|at| at.1), caret.map(|at| at.1)]
        };
        let block = colors.cursor.map_or(ink, color);
        let filled = caret.filter(|_| {
            matches!(
                shown.visual_style,
                CursorStyle::Block | CursorStyle::BlockHollow
            )
        });
        *background = ground;
        rows.resize_with(lines, || Rc::new(GridRow::new("", Vec::new(), style)));
        let mut iteration = row_iter.update(&snapshot)?;
        let mut y = 0;
        let mut text = String::new();
        let mut grapheme = String::new();
        while let Some(row) = iteration.next() {
            let at = u16::try_from(y).ok();
            if full || row.dirty()? || (at.is_some() && moved.contains(&at)) {
                text.clear();
                let mut spans: Vec<Span> = Vec::new();
                let mut fills: Vec<(u16, u16, Color)> = Vec::new();
                let mut pinned: Vec<(u16, u16, String, TextStyle, Color)> = Vec::new();
                let mut cells = cell_iter.update(row)?;
                let mut col: u16 = 0;
                while let Some(cell) = cells.next() {
                    let wide = cell.raw_cell()?.wide()?;
                    if matches!(wide, CellWide::SpacerTail | CellWide::SpacerHead) {
                        text.push(' ');
                        col += 1;
                        continue;
                    }
                    let width: u16 = if wide == CellWide::Wide { 2 } else { 1 };
                    let look = if cell.has_styling()? {
                        cell.style()?
                    } else {
                        *plain
                    };
                    let mut fg = cell.fg_color()?.map_or(ink, color);
                    let mut bg = cell.bg_color()?.map(color);
                    if look.inverse {
                        let under = bg.unwrap_or(ground);
                        bg = Some(fg);
                        fg = under;
                    }
                    if look.faint {
                        fg = fg.mix(ground, 0.45);
                    }
                    let y16 = at.unwrap_or(u16::MAX);
                    if filled == Some((col, y16)) {
                        bg = Some(block);
                        fg = ground;
                    } else if cell.is_selected()? {
                        bg = Some(*selected);
                    } else if marks
                        .iter()
                        .any(|&(row, first, last)| row == y16 && (first..=last).contains(&col))
                    {
                        bg = Some(*hit);
                    }
                    if let Some(bg) = bg {
                        match fills.last_mut() {
                            Some(last) if last.1 == col && last.2 == bg => last.1 = col + width,
                            _ => fills.push((col, col + width, bg)),
                        }
                    }
                    cell.graphemes_utf8(&mut grapheme)?;
                    let mut chars = grapheme.chars();
                    let single = match (chars.next(), chars.next()) {
                        (Some(ch), None) => Some(ch),
                        _ => None,
                    };
                    if look.invisible || grapheme.is_empty() || single == Some(' ') {
                        text.push(' ');
                    } else if width == 1 && single.is_some_and(on_grid) {
                        let start = text.len();
                        text.extend(single);
                        let mut span = Span::new(start, text.len());
                        span.color = Some(fg);
                        span.weight = look.bold.then_some(BOLD);
                        span.italic = look.italic;
                        span.underline = (look.underline != Underline::None).then_some(fg);
                        match spans.last_mut() {
                            Some(last)
                                if last.end as usize == start
                                    && last.color == span.color
                                    && last.weight == span.weight
                                    && last.italic == span.italic
                                    && last.underline == span.underline =>
                            {
                                last.end = span.end;
                            }
                            _ => spans.push(span),
                        }
                    } else {
                        // Wide glyphs, emoji and other scripts sit on their own cells, so a fallback font's
                        // advance cannot move the columns after them.
                        text.push(' ');
                        let mut own = style;
                        if look.bold {
                            own.weight = BOLD;
                        }
                        own.italic = look.italic;
                        pinned.push((col, width, grapheme.clone(), own, fg));
                    }
                    col += 1;
                }
                let kept = text.trim_end_matches(' ').len();
                text.truncate(kept);
                let wraps = row.raw_row()?.is_wrapped()?;
                let mut built = GridRow::new(text.clone(), spans, style).wraps(wraps);
                for (start, end, fill) in fills {
                    built = built.fill(start, end, fill);
                }
                for (col, width, glyph, own, fg) in pinned {
                    built = built.cell(col, width, glyph, own, fg);
                }
                if let Some(slot) = rows.get_mut(y) {
                    *slot = Rc::new(built);
                }
                row.set_dirty(false)?;
            }
            y += 1;
        }
        *cursor = caret;
        *shape = shown.visual_style;
        *cursor_color = block;
        *stale = false;
        snapshot.set_dirty(Dirty::Clean)?;
        Ok(true)
    }
}

/// A character the line can set in place: the mono face has it one cell wide.
fn on_grid(ch: char) -> bool {
    ch.is_ascii_graphic() || ('\u{a0}'..='\u{24f}').contains(&ch)
}

fn size_report(cols: u16, lines: u16, (w, h): (f32, f32)) -> SizeReportSize {
    SizeReportSize {
        rows: lines,
        columns: cols,
        cell_width: w.round() as u32,
        cell_height: h.round() as u32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys;
    use pi_durable_agent_native_sdk::rune::{Key, KeyEvent, Mods};

    fn screen() -> Screen {
        Screen::new(20, 4, (8.0, 18.0)).expect("a screen")
    }

    fn drawn(s: &mut Screen) {
        assert!(s.draw(&Theme::new(Flavour::Mocha), TextStyle::new(14.0, 400.0)));
    }

    #[test]
    fn a_line_the_shell_printed_is_a_row_with_the_cursor_after_it() {
        let mut s = screen();
        s.feed(b"hello \x1b[31mred\x1b[0m", false);
        drawn(&mut s);
        assert_eq!(s.rows[0].text(), "hello red");
        assert_eq!(s.cursor, Some((9, 0)));
        // The red word is its own span; the cursor's cell is filled, inverse.
        assert!(s.rows[0].spans().len() >= 2);
        assert_eq!(s.rows[0].fill_count(), 1);
    }

    #[test]
    fn a_bar_cursor_leaves_its_cell_unfilled_and_a_block_fills_it_again() {
        let mut s = screen();
        s.feed(b"hi", false);
        drawn(&mut s);
        assert_eq!(s.rows[0].fill_count(), 1);
        // vim's insert mode: DECSCUSR 6, a steady bar, at the same cell.
        s.feed(b"\x1b[6 q", false);
        drawn(&mut s);
        assert_eq!(s.shape, CursorStyle::Bar);
        assert_eq!(s.rows[0].fill_count(), 0);
        s.feed(b"\x1b[2 q", false);
        drawn(&mut s);
        assert_eq!(s.rows[0].fill_count(), 1);
    }

    #[test]
    fn a_replay_does_not_answer_the_queries_it_holds() {
        let mut s = screen();
        // Primary device attributes: a live query is answered, a replayed one is not.
        assert_eq!(s.feed(b"\x1b[c", true), "");
        assert!(s.feed(b"\x1b[c", false).starts_with("\x1b[?"));
    }

    #[test]
    fn keys_go_out_as_the_shell_reads_them() {
        let mut s = screen();
        let ctrl_c = KeyEvent {
            key: Key::Text("c".into()),
            mods: Mods {
                ctrl: true,
                ..Mods::default()
            },
        };
        let typed =
            |s: &mut Screen, ev: &KeyEvent| s.key(&keys::press(ev).expect("a key the shell gets"));
        assert_eq!(typed(&mut s, &ctrl_c), "\u{3}");
        let up = KeyEvent {
            key: Key::Up,
            mods: Mods::default(),
        };
        assert_eq!(typed(&mut s, &up), "\x1b[A");
        // Application cursor keys, as a full-screen program asks for them.
        s.feed(b"\x1b[?1h", false);
        assert_eq!(typed(&mut s, &up), "\x1bOA");
        // Kitty's disambiguate mode, as Neovim asks for it: a shifted character is its text, a Ctrl chord a CSI u.
        s.feed(b"\x1b[>1u", false);
        let colon = KeyEvent {
            key: Key::Text(":".into()),
            mods: Mods {
                shift: true,
                ..Mods::default()
            },
        };
        assert_eq!(typed(&mut s, &colon), ":");
        assert_eq!(typed(&mut s, &ctrl_c), "\x1b[99;5u");
    }

    #[test]
    fn a_double_click_selects_a_word_and_a_drag_the_cells_between() {
        let mut s = screen();
        s.feed(b"hello brave world", false);
        s.press((7, 0), 2);
        assert_eq!(s.selected().as_deref(), Some("brave"));
        s.press((0, 0), 1);
        assert_eq!(s.selected(), None);
        s.extend((4, 0), false);
        assert_eq!(s.selected().as_deref(), Some("hello"));
        // The selection is drawn: its cells are filled.
        drawn(&mut s);
        assert!(s.rows[0].fill_count() >= 1);
    }

    #[test]
    fn a_link_is_the_programs_own_else_the_address_written_under_the_click() {
        let mut s = screen();
        s.feed(
            b"\x1b]8;;https://a.example/x\x1b\\here\x1b]8;;\x1b\\ and\r\nsee https://b.example/y.",
            false,
        );
        assert_eq!(s.link((1, 0)).as_deref(), Some("https://a.example/x"));
        // The address runs past the 20 columns: the click on its second row finds all of it.
        assert_eq!(s.link((10, 1)).as_deref(), Some("https://b.example/y"));
        assert_eq!(s.link((1, 2)).as_deref(), Some("https://b.example/y"));
        assert_eq!(s.link((1, 1)), None);
    }

    #[test]
    fn find_counts_the_hits_and_selects_the_newest_first() {
        let mut s = screen();
        s.feed(b"one ERR\r\ntwo\r\nthree err", false);
        assert_eq!(s.find("err"), 2);
        s.step(true);
        assert_eq!(s.found, Some((0, 2)));
        assert_eq!(s.selected().as_deref(), Some("err"));
        s.step(true);
        assert_eq!(s.selected().as_deref(), Some("ERR"));
        s.unfind();
        assert_eq!(s.found, None);
    }

    #[test]
    fn the_mouse_goes_to_a_program_only_once_it_asks() {
        let mut s = screen();
        assert!(!s.tracking());
        // Button events, in SGR form.
        s.feed(b"\x1b[?1000h\x1b[?1006h", false);
        assert!(s.tracking());
        let sent = s.report(
            mouse::Action::Press,
            Some(mouse::Button::Left),
            (2, 1),
            key::Mods::empty(),
        );
        assert_eq!(sent, "\x1b[<0;3;2M");
    }

    #[test]
    fn a_paste_is_bracketed_when_the_shell_asked_for_it() {
        let mut s = screen();
        assert_eq!(s.paste("a\nb"), "a\rb");
        s.feed(b"\x1b[?2004h", false);
        assert_eq!(s.paste("a\nb"), "\x1b[200~a\nb\x1b[201~");
    }
}
