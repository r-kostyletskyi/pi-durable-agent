//! Counts, prices and durations as the transcript says them, ported from `web/src/lib/format.ts`.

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

#[cfg(test)]
mod tests {
    use super::*;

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
