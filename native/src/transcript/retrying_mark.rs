//! The model's attempt failed and the run waits to try again: why, and how long until it does (web's
//! `RetryingMark`).

use rune::{El, row};

use super::compaction::rule;
use crate::State;
use crate::format::duration;
use crate::protocol::Retry;
use crate::transcript::badge::{Tone, badge};
use crate::ui::icons::ROTATE_CW;

pub fn view(s: &State, retry: &Retry) -> El {
    let t = &s.theme;
    let said = if s.now < retry.at {
        format!("model failed, retrying in {}", duration(retry.at - s.now))
    } else {
        "retrying".to_owned()
    };
    row()
        .w_full()
        .gap(12.0)
        .center_y()
        .child(rule::view(t))
        .child(badge(t, Tone::Warn, said, Some(&ROTATE_CW), false).help(retry.error.clone()))
        .child(rule::view(t))
}
