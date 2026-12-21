//! Finding text in the screen and its scrollback: Ghostty's search, its pick moving the view and the selection,
//! and the hits on the screen marked.

use libghostty_vt::point::Space;
use libghostty_vt::search::{MatchBuffer, Search};

use super::Screen;

impl Screen {
    /// Looks for `needle` (ASCII letters in either case); an empty one ends the search. Answers how many hits.
    pub fn find(&mut self, needle: &str) -> usize {
        if needle.is_empty() {
            self.unfind();
            return 0;
        }
        let search = match self.search.take() {
            Some(search) => Some(search),
            None => Search::new(&self.term).ok(),
        };
        let Some(mut search) = search else {
            return 0;
        };
        let total = (|| {
            search.set_needle(&mut self.term, needle)?;
            search.run(&self.term)?;
            search.total_matches()
        })()
        .unwrap_or(0);
        self.search = Some(search);
        self.found = (total > 0).then_some((0, total));
        self.stale = true;
        total
    }

    /// Picks the next hit, toward older output, or the one before; the view scrolls to it and it is selected.
    pub fn step(&mut self, older: bool) {
        let Some(search) = self.search.as_mut() else {
            return;
        };
        let total = search.total_matches().unwrap_or(0);
        let picked = if older {
            search.select_next(&self.term)
        } else {
            search.select_prev(&self.term)
        };
        if let Ok(Some(hit)) = picked
            && let (Ok(index), Ok(selection)) = (hit.index(), hit.selection())
        {
            let _ = self.term.set_selection(Some(selection));
            self.found = Some((index, total));
        }
        self.stale = true;
    }

    pub fn unfind(&mut self) {
        self.search = None;
        self.found = None;
        self.stale |= !self.marks.is_empty();
        self.marks.clear();
    }

    /// The hits on the screen now, as rows and column ranges.
    pub(super) fn mark(&mut self) {
        let Some(search) = self.search.as_mut() else {
            return;
        };
        let _ = search.feed(&self.term);
        let mut buffer = MatchBuffer::new();
        let mut marks = Vec::new();
        if let Ok(hits) = search.viewport_matches(&self.term, &mut buffer) {
            for hit in hits {
                let (Ok(Some(start)), Ok(Some(end))) = (
                    self.term.point_from_grid_ref(hit.start(), Space::Viewport),
                    self.term.point_from_grid_ref(hit.end(), Space::Viewport),
                ) else {
                    continue;
                };
                for row in start.y..=end.y.min(u32::from(self.lines)) {
                    let Ok(row) = u16::try_from(row) else {
                        continue;
                    };
                    let first = if u32::from(row) == start.y {
                        start.x
                    } else {
                        0
                    };
                    let last = if u32::from(row) == end.y {
                        end.x
                    } else {
                        self.cols
                    };
                    marks.push((row, first, last));
                }
            }
        }
        if marks != self.marks {
            self.marks = marks;
            self.stale = true;
        }
    }
}
