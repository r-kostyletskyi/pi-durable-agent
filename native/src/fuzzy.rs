//! How well a title matches what was typed: `web/src/lib/fuzzy.ts` in Rust, on the cases of
//! `test/fuzzy.test.ts`. Offsets are in characters, where web's are in UTF-16 units: the two agree for
//! everything but characters outside the Basic Multilingual Plane.

const START_BONUS: f64 = 4.0;
const NEAR_PENALTY: f64 = 1.0;
const GAP_PENALTY: f64 = 2.0;

/// How well a title matches, and which characters did.
#[derive(Debug, PartialEq)]
pub struct FuzzyMatch {
    pub score: f64,
    /// `[start, end)` offsets in the title, ascending and never overlapping.
    pub ranges: Vec<(usize, usize)>,
}

fn index_from(text: &[char], needle: &[char], from: usize) -> Option<usize> {
    if needle.is_empty() {
        return Some(from.min(text.len()));
    }
    (from..text.len()).find(|&at| text[at..].starts_with(needle))
}

fn word_match(text: &[char], word: &[char]) -> Option<(f64, Vec<usize>)> {
    if let Some(at) = index_from(text, word, 0) {
        let starts_word = at == 0 || text[at - 1] == ' ' || text[at - 1] == '-';
        let bonus = if starts_word { START_BONUS } else { 0.0 };
        return Some((
            word.len() as f64 + bonus - at as f64 * 0.1,
            (at..at + word.len()).collect(),
        ));
    }
    // No substring: the letters may still come in order, further apart meaning a worse match.
    let (mut cursor, mut score, mut previous) = (0, 0.0, None);
    let mut hits = Vec::new();
    for letter in word {
        let found =
            index_from(text, std::slice::from_ref(letter), cursor).filter(|&at| at < text.len())?;
        score += 1.0;
        score -= if previous.is_some_and(|previous| found == previous + 1) {
            0.0
        } else {
            NEAR_PENALTY
        };
        score -= GAP_PENALTY.min((found - cursor) as f64);
        cursor = found + 1;
        previous = Some(found);
        hits.push(found);
    }
    Some((score, hits))
}

fn to_ranges(mut hits: Vec<usize>) -> Vec<(usize, usize)> {
    hits.sort_unstable();
    hits.dedup();
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    for index in hits {
        match ranges.last_mut() {
            Some(last) if last.1 == index => last.1 = index + 1,
            _ => ranges.push((index, index + 1)),
        }
    }
    ranges
}

/// How well a title matches the search box, and which characters matched; `None` means it does not match,
/// so it is not shown. An empty query matches everything with the same score. Every word of the query has to
/// match, in any order, so "log fix" finds "Fix login".
pub fn fuzzy_match(title: &str, query: &str) -> Option<FuzzyMatch> {
    let query = query.to_lowercase();
    let words: Vec<Vec<char>> = query
        .split_whitespace()
        .map(|word| word.chars().collect())
        .collect();
    if words.is_empty() {
        return Some(FuzzyMatch {
            score: 0.0,
            ranges: Vec::new(),
        });
    }
    let text: Vec<char> = title.to_lowercase().chars().collect();
    let mut score = 0.0;
    let mut hits = Vec::new();
    for word in &words {
        let (word_score, word_hits) = word_match(&text, word)?;
        score += word_score;
        hits.extend(word_hits);
    }
    // Lowercasing a character can change its length, and the offsets would then point one off.
    let ranges = if text.len() == title.chars().count() {
        to_ranges(hits)
    } else {
        Vec::new()
    };
    Some(FuzzyMatch { score, ranges })
}

/// A piece of a title: its text, and whether the search matched it.
#[derive(Debug, PartialEq, Eq)]
pub struct Segment<'a> {
    pub text: &'a str,
    pub hit: bool,
}

/// The title cut at the matched ranges (offsets in characters), ready to be drawn with the hits picked out.
pub fn segments<'a>(title: &'a str, ranges: &[(usize, usize)]) -> Vec<Segment<'a>> {
    let bytes: Vec<usize> = title
        .char_indices()
        .map(|(at, _)| at)
        .chain(std::iter::once(title.len()))
        .collect();
    let byte = |char_at: usize| bytes.get(char_at).copied().unwrap_or(title.len());
    let mut parts = Vec::new();
    let mut at = 0;
    for &(start, end) in ranges {
        if start > at {
            parts.push(Segment {
                text: &title[byte(at)..byte(start)],
                hit: false,
            });
        }
        parts.push(Segment {
            text: &title[byte(start)..byte(end)],
            hit: true,
        });
        at = end;
    }
    if byte(at) < title.len() {
        parts.push(Segment {
            text: &title[byte(at)..],
            hit: false,
        });
    }
    parts
}

/// The score alone, when the order of the list is all that is wanted.
pub fn fuzzy_score(title: &str, query: &str) -> Option<f64> {
    fuzzy_match(title, query).map(|found| found.score)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn score(title: &str, query: &str) -> Option<f64> {
        fuzzy_score(title, query)
    }

    fn ranges(title: &str, query: &str) -> Vec<(usize, usize)> {
        fuzzy_match(title, query).unwrap().ranges
    }

    #[test]
    fn an_empty_query_matches_everything_alike() {
        assert_eq!(score("Anything", ""), Some(0.0));
        assert_eq!(score("Anything", "   "), Some(0.0));
    }

    #[test]
    fn a_substring_matches_case_aside() {
        assert!(score("Fix login button", "LOGIN").is_some());
    }

    #[test]
    fn letters_in_order_match_and_adjacent_ones_score_higher() {
        let (near, far) = (score("fx button", "fx"), score("f x button", "fx"));
        assert!(near.is_some() && far.is_some());
        assert!(near > far);
    }

    #[test]
    fn letters_out_of_order_do_not_match() {
        assert_eq!(score("Fix login button", "nigol"), None);
        assert_eq!(score("Fix login button", "zzz"), None);
    }

    #[test]
    fn a_word_start_ranks_above_a_match_in_the_middle() {
        assert!(score("login fix", "fix") > score("prefixlogin", "fix"));
        assert!(
            score("login-fix", "fix") > score("prefixlogin", "fix"),
            "a hyphen starts a word too"
        );
    }

    #[test]
    fn every_word_of_the_query_is_needed_in_any_order() {
        assert!(score("Fix login button", "log fix").is_some());
        assert_eq!(score("Fix login button", "log fix deploy"), None);
    }

    #[test]
    fn the_ranges_point_at_what_matched() {
        assert_eq!(ranges("Fix login", "login"), [(4, 9)]);
        assert_eq!(ranges("fx button", "fx"), [(0, 2)]);
        assert_eq!(
            ranges("fix button", "fbtn"),
            [(0, 1), (4, 5), (6, 7), (9, 10)]
        );
        assert_eq!(ranges("Fix login", ""), []);
    }

    #[test]
    fn a_title_is_cut_at_its_hits_by_characters_not_bytes() {
        let cut = |title: &str, ranges: &[(usize, usize)]| {
            segments(title, ranges)
                .into_iter()
                .map(|part| (part.text.to_owned(), part.hit))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            cut("Fix login", &[(4, 9)]),
            [("Fix ".to_owned(), false), ("login".to_owned(), true)]
        );
        assert_eq!(cut("Fix", &[]), [("Fix".to_owned(), false)]);
        assert_eq!(
            cut("é-fix-é", &[(2, 5)]),
            [
                ("é-".to_owned(), false),
                ("fix".to_owned(), true),
                ("-é".to_owned(), false)
            ]
        );
    }

    #[test]
    fn the_scores_are_the_ones_web_computes() {
        // Read off `fuzzy.ts` itself, so a drift in either shows.
        let near = |title: &str, query: &str, expected: f64| {
            let got = score(title, query).unwrap();
            assert!((got - expected).abs() < 1e-9, "{title}/{query}: {got}");
        };
        near("composer", "comp", 8.0);
        near("web/composer.tsx", "comp", 3.6);
        near("a-b", "ab", -1.0);
        near("fix button", "fbtn", -5.0);
        near("src/web/app.tsx", "wapp", -2.0);
        near("compact", "cpt", -4.0);
        near("Fix login", "log fix", 13.6);
        near("a   b c", "abc", -3.0);
        assert_eq!(score("abc", "ca"), None);
    }
}
