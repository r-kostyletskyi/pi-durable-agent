//! The answer's statistics, above it: model and thinking level, then context, output, cost and time.
//! Context is the newest response's prompt; output and cost add up every response of the turn. Its
//! hint says it in full.

use rune::{El, row, text};
use rune_kit::Spinner;

use crate::State;
use crate::format::{cost, duration, tokens};
use crate::turns::Turn;

use crate::theme::text::{self as type_, tabular};

pub fn view(s: &State, turn: &Turn) -> El {
    let t = &s.theme;
    let stats = turn.stats.as_ref();
    let started_at = stats
        .and_then(|stats| stats.started_at)
        .or_else(|| turn.user.and_then(|user| user.at));
    let until = if turn.live {
        Some(s.now)
    } else {
        stats.and_then(|stats| stats.ended_at)
    };
    let time = started_at.zip(until).map(|(from, to)| duration(to - from));
    // Nothing cached is the common case for a first answer; the marker is worth the room only when it says something.
    let cached_percent = stats
        .filter(|stats| stats.context > 0.0 && stats.cached > 0.0)
        .map(|stats| (stats.cached / stats.context * 100.0).round());
    let mut spend: Vec<String> = Vec::new();
    let mut hint = None;
    if let Some(stats) = stats {
        spend.extend(cached_percent.map(|percent| format!("↻{percent}%")));
        spend.push(format!(
            "↑{} ↓{}",
            tokens(stats.context),
            tokens(stats.output)
        ));
        spend.extend((stats.cost > 0.0).then(|| cost(stats.cost)));
        let mut parts = vec![
            format!(
                "{} {}",
                stats.responses,
                if stats.responses == 1 {
                    "response"
                } else {
                    "responses"
                }
            ),
            format!("context {} tokens", thousands(stats.context)),
        ];
        parts.extend(cached_percent.map(|percent| {
            format!(
                "{percent}% of it came from the cache ({} tokens)",
                thousands(stats.cached)
            )
        }));
        parts.push(format!("output {} tokens", thousands(stats.output)));
        parts.extend((stats.cost > 0.0).then(|| format!("cost {}", cost(stats.cost))));
        hint = Some(parts.join(" · "));
    }
    spend.extend(time);
    let model = stats.map_or("working".to_owned(), |stats| {
        stats.thinking_level.map_or_else(
            || stats.model.to_owned(),
            |level| format!("{} · {level}", stats.model),
        )
    });
    let header = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .children(
            turn.live
                .then(|| Spinner::new().size(12.0).color(t.faint).build(t.kit())),
        )
        .child(
            text(model)
                .font(type_::CODE)
                .color(t.muted)
                .truncate()
                .grow(1.0)
                .shrink()
                .min_w(0.0),
        )
        .child(
            text(spend.join(" · "))
                .font(tabular(type_::CODE))
                .color(t.faint)
                .max_lines(1),
        );
    match hint {
        Some(hint) => header.help(hint),
        None => header,
    }
}

/// `toLocaleString()`'s grouping for a count: 12,345.
fn thousands(count: f64) -> String {
    let digits = format!("{}", count.round());
    let mut grouped = String::new();
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    grouped
}
