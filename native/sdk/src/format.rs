//! Counts, prices and durations as the transcript says them, ported from `web/src/lib/format.ts`.

use rune::time::LocalTime;

/// A token count as one short word: 947, 1k, 1.5k, 46k, 250k, 1M, 1.5M. Exact under a thousand;
/// one decimal of k under ten thousand, whole k to a million, one decimal of M past it. A rounding
/// that reaches the next unit says it there, so 999_999 is "1M", not "1000k".
pub fn tokens(count: f64) -> String {
    let value = count.max(0.0).round();
    if value < 1000.0 {
        return format!("{value}");
    }
    if value < 1_000_000.0 {
        let thousands = if value < 10_000.0 {
            trim(value / 1000.0)
        } else {
            format!("{}", (value / 1000.0).round())
        };
        return if thousands == "1000" {
            "1M".to_owned()
        } else {
            format!("{thousands}k")
        };
    }
    format!("{}M", trim(value / 1_000_000.0))
}

/// Dollars as one short word: nothing spent is "$0", under a dollar keeps the fractions that say
/// it was spent at all ("$0.004"), and past a dollar the cents are enough ("$1.50").
pub fn cost(dollars: f64) -> String {
    if dollars == 0.0 {
        return "$0".to_owned();
    }
    format!("${}", to_fixed(dollars, if dollars < 1.0 { 3 } else { 2 }))
}

/// One decimal, without a trailing ".0": 1.5, 1, 12.
fn trim(value: f64) -> String {
    let one = to_fixed(value, 1);
    one.strip_suffix(".0").map_or(one.clone(), str::to_owned)
}

/// JavaScript's `toFixed` for a positive number. Both round by the exact value, but where that value
/// is exactly halfway (1.25, 0.0625) JavaScript takes the larger neighbour and Rust the even one.
fn to_fixed(value: f64, places: usize) -> String {
    let exact = format!("{value:.60}");
    let tie = exact.split_once('.').is_some_and(|(_, fraction)| {
        fraction.as_bytes().get(places) == Some(&b'5')
            && fraction[places + 1..].bytes().all(|digit| digit == b'0')
    });
    // The next number up is no tie and rounds up, as JavaScript does.
    format!("{:.places$}", if tie { value.next_up() } else { value })
}

pub fn duration(ms: f64) -> String {
    let seconds = (ms / 1000.0).round().max(0.0) as u64;
    if seconds < 60 {
        return format!("{seconds}s");
    }
    let minutes = seconds / 60;
    if minutes < 60 {
        return format!("{minutes}m {}s", seconds % 60);
    }
    format!("{}h {}m", minutes / 60, minutes % 60)
}

/// `words` as the start of a sentence: its first letter in capitals. Web's issues are lower case in the status bar,
/// where they stand alone, and the sidebar and the home page say them in a sentence.
pub fn sentence(words: &str) -> String {
    let mut chars = words.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

/// The last part of a folder's path, as web's `folderName`; "no folder" for a session that has none.
pub fn folder_name(cwd: Option<&str>) -> &str {
    match cwd {
        None | Some("") => "no folder",
        Some(cwd) => cwd.rsplit('/').next().unwrap_or(cwd),
    }
}

/// Elapsed time as one short unit, web's `ago`: "now", "5m", "2h", "3d", and a date such as "Jun 15" past a week.
/// Both times are Unix milliseconds. The date is in the OS's time zone, as web's is in the reader's.
// shortcut: English month names, until the shell reads the locale.
pub fn ago(at: f64, now: f64) -> String {
    ago_in(at, now, LocalTime::at)
}

/// `ago`, with the clock a date is read on: the OS's in the app, a fixed offset in a test.
fn ago_in(at: f64, now: f64, zone: impl Fn(i64) -> LocalTime) -> String {
    const MINUTE: f64 = 60_000.0;
    const HOUR: f64 = 60.0 * MINUTE;
    const DAY: f64 = 24.0 * HOUR;
    let elapsed = (now - at).max(0.0);
    if elapsed < MINUTE {
        "now".to_owned()
    } else if elapsed < HOUR {
        format!("{}m", (elapsed / MINUTE).floor())
    } else if elapsed < DAY {
        format!("{}h", (elapsed / HOUR).floor())
    } else if elapsed < 7.0 * DAY {
        format!("{}d", (elapsed / DAY).floor())
    } else {
        short_date(&zone(at as i64))
    }
}

/// "Jun 15": the day Unix milliseconds `at` fall on, in the OS's time zone (web's `month: "short", day: "numeric"`).
pub fn day(at: f64) -> String {
    short_date(&LocalTime::at(at as i64))
}

/// "Jun 15, 2026, 14:05": Unix milliseconds `at` in the OS's time zone, where web says `toLocaleString()`.
pub fn moment(at: f64) -> String {
    let local = LocalTime::at(at as i64);
    format!(
        "{}, {}, {:02}:{:02}",
        short_date(&local),
        local.year,
        local.hour,
        local.minute
    )
}

/// "21:43": the local time of Unix milliseconds `at` on a 24-hour dial, as the app writes it.
pub fn clock(at: f64) -> String {
    let local = LocalTime::at(at as i64);
    format!("{:02}:{:02}", local.hour, local.minute)
}

/// "Jun 15": the month and day of a local time.
fn short_date(local: &LocalTime) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    format!("{} {}", MONTHS[(local.month - 1) as usize], local.day)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utc(ms: i64) -> LocalTime {
        LocalTime::at_offset(ms, 0)
    }

    #[test]
    fn a_time_since_is_one_short_unit_and_a_date_after_a_week() {
        let now = 1_750_000_800_000.0; // 2025-06-15 15:20:00 UTC
        for (ago_ms, said) in [
            (0.0, "now"),
            (59_000.0, "now"),
            (60_000.0, "1m"),
            (59.0 * 60_000.0, "59m"),
            (3_600_000.0, "1h"),
            (23.0 * 3_600_000.0, "23h"),
            (86_400_000.0, "1d"),
            (6.0 * 86_400_000.0, "6d"),
            (7.0 * 86_400_000.0, "Jun 8"),
            (167.0 * 86_400_000.0, "Dec 30"),
        ] {
            assert_eq!(ago_in(now - ago_ms, now, utc), said, "{ago_ms}");
        }
        // A time ahead of the clock is now, not a negative age.
        assert_eq!(ago_in(now + 5_000.0, now, utc), "now");
        assert_eq!(short_date(&utc(951_782_400_000)), "Feb 29", "a leap day");
    }

    fn at_offset(hours: i32) -> impl Fn(i64) -> LocalTime {
        move |ms| LocalTime::at_offset(ms, hours * 3600)
    }

    #[test]
    fn a_date_is_the_day_in_the_readers_zone_not_in_utc() {
        let now = 1_750_000_800_000.0;
        // 2025-06-07 23:30 UTC, more than a week before `now`: already Jun 8 in Kyiv (UTC+3 in summer) and
        // still Jun 7 in Los Angeles (UTC-7).
        let at = 1_749_339_000_000.0;
        assert_eq!(ago_in(at, now, at_offset(0)), "Jun 7");
        assert_eq!(ago_in(at, now, at_offset(3)), "Jun 8");
        assert_eq!(ago_in(at, now, at_offset(-7)), "Jun 7");
        // 2025-06-08 00:30 UTC is the evening of the 7th in Los Angeles.
        assert_eq!(ago_in(at + 3_600_000.0, now, at_offset(-7)), "Jun 7");
        assert_eq!(ago_in(at + 3_600_000.0, now, at_offset(0)), "Jun 8");
        // A new year's first hour, in a zone ahead of UTC, is the new year's day.
        let eve = 1_767_222_000_000.0 - 3_600_000.0 * 0.5; // 2025-12-31 22:30 UTC
        assert_eq!(ago_in(eve, eve + 8.0 * 86_400_000.0, at_offset(2)), "Jan 1");
    }

    #[test]
    fn a_sentence_starts_with_a_capital() {
        assert_eq!(
            sentence("the server did not answer"),
            "The server did not answer"
        );
        assert_eq!(sentence("Already"), "Already");
        assert_eq!(sentence("ї"), "Ї");
        assert_eq!(sentence(""), "");
    }

    #[test]
    fn a_token_count_is_exact_under_a_thousand_and_rounds_into_the_next_unit() {
        for (count, said) in [
            (0.0, "0"),
            (947.0, "947"),
            (999.0, "999"),
            (-5.0, "0"),
            (999.6, "1k"),
            (1000.0, "1k"),
            (1250.0, "1.3k"),
            (1500.0, "1.5k"),
            (2250.0, "2.3k"),
            (9999.0, "10k"),
            (10_000.0, "10k"),
            (45_678.0, "46k"),
            (250_000.0, "250k"),
            (999_499.0, "999k"),
            (999_999.0, "1M"),
            (1_250_000.0, "1.3M"),
            (1_500_000.0, "1.5M"),
            (1_048_576.0, "1M"),
        ] {
            assert_eq!(tokens(count), said, "{count}");
        }
    }

    #[test]
    fn a_price_keeps_the_fractions_under_a_dollar_and_the_cents_above() {
        for (dollars, said) in [
            (0.0, "$0"),
            (0.0042, "$0.004"),
            (0.0625, "$0.063"),
            (0.5, "$0.500"),
            (1.0, "$1.00"),
            (1.5, "$1.50"),
            (12.345, "$12.35"),
        ] {
            assert_eq!(cost(dollars), said, "{dollars}");
        }
    }

    #[test]
    fn a_duration_names_its_two_largest_units() {
        assert_eq!(duration(400.0), "0s");
        assert_eq!(duration(59_000.0), "59s");
        assert_eq!(duration(61_000.0), "1m 1s");
        assert_eq!(duration(3_660_000.0), "1h 1m");
    }
}
