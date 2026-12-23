//! Asking for the entries above the oldest on screen, as one state machine. Web does it from a ref
//! and a scroll effect (`useConversation`'s `loadOlder`); here the phases are explicit so a failed
//! page cannot become a burst of asks (a failure is retried only on the reader's own scroll, and only
//! once `RETRY_AFTER` has passed), a reconnect starts over, and a reply to a request the state no
//! longer holds changes nothing. Time is an event's field, on `Tx::clock`.

use rune::machine::{Attempt, Effects, Seq};

/// How long a failed ask waits before the reader's scrolling may repeat it: a server that fails at
/// once would otherwise turn every frame of a momentum scroll near the top into a request.
pub const RETRY_AFTER: f64 = 2.0;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub enum Older {
    /// Older entries exist and nobody has asked for them.
    #[default]
    Idle,
    Loading(Attempt),
    /// The last ask got no page, at `at` seconds.
    Failed {
        at: f64,
    },
    /// The conversation's first entry is on screen: there is nothing older to ask for.
    Exhausted,
}

#[derive(Debug, Clone, Copy)]
pub enum Event {
    /// The stream's `hello`: whether it is for the conversation already on screen, and whether
    /// the log holds entries older than its page.
    Hello {
        same: bool,
        more: bool,
    },
    /// The transcript stands within two screens of its top; `by_user` says the reader scrolled there.
    NearTop {
        by_user: bool,
        now: f64,
    },
    Landed {
        attempt: Attempt,
        more: bool,
    },
    Missed {
        attempt: Attempt,
        now: f64,
    },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Effect {
    /// Fetch the page above the oldest entry, for this attempt.
    Fetch(Attempt),
}

pub fn step(seq: &mut Seq, state: &mut Older, event: Event) -> Effects<Effect> {
    match (*state, event) {
        // A reconnect repeats hello for the conversation on screen: a start already reached stays
        // reached, and a request on its way is still the one asked for.
        (Older::Exhausted, Event::Hello { same: true, .. })
        | (
            Older::Loading(_),
            Event::Hello {
                same: true,
                more: true,
            },
        ) => {}
        // Anything else starts over, a failure included: the reconnect says the server is back.
        (_, Event::Hello { more, .. }) => {
            *state = if more { Older::Idle } else { Older::Exhausted };
        }
        (Older::Idle, Event::NearTop { .. }) => return fetch(seq, state),
        (Older::Failed { at }, Event::NearTop { by_user: true, now })
            if now - at >= RETRY_AFTER =>
        {
            return fetch(seq, state);
        }
        (Older::Loading(held), Event::Landed { attempt, more }) if held == attempt => {
            *state = if more { Older::Idle } else { Older::Exhausted };
        }
        (Older::Loading(held), Event::Missed { attempt, now }) if held == attempt => {
            *state = Older::Failed { at: now };
        }
        _ => {}
    }
    Effects::none()
}

fn fetch(seq: &mut Seq, state: &mut Older) -> Effects<Effect> {
    let attempt = seq.next();
    *state = Older::Loading(attempt);
    Effects::one(Effect::Fetch(attempt))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fetched(effects: Effects<Effect>) -> Option<Attempt> {
        effects
            .into_iter()
            .next()
            .map(|Effect::Fetch(attempt)| attempt)
    }

    fn near(seq: &mut Seq, state: &mut Older, by_user: bool, now: f64) -> Option<Attempt> {
        fetched(step(seq, state, Event::NearTop { by_user, now }))
    }

    #[test]
    fn near_the_top_asks_once_until_the_page_lands_and_asks_again_while_more_remain() {
        let (mut seq, mut state) = (Seq::new(), Older::Idle);
        let first = near(&mut seq, &mut state, false, 0.0).unwrap();

        assert_eq!(state, Older::Loading(first));
        assert_eq!(
            near(&mut seq, &mut state, true, 0.0),
            None,
            "a page is on its way"
        );
        step(
            &mut seq,
            &mut state,
            Event::Landed {
                attempt: first,
                more: true,
            },
        );
        assert_eq!(state, Older::Idle);
        let second = near(&mut seq, &mut state, false, 0.1).unwrap();
        assert_ne!(first, second);
        step(
            &mut seq,
            &mut state,
            Event::Landed {
                attempt: second,
                more: false,
            },
        );
        assert_eq!(state, Older::Exhausted);
        assert_eq!(near(&mut seq, &mut state, true, 9.0), None);
    }

    #[test]
    fn a_failed_page_is_asked_again_only_on_the_readers_scroll_and_not_before_two_seconds() {
        let (mut seq, mut state) = (Seq::new(), Older::Idle);
        let attempt = near(&mut seq, &mut state, false, 0.0).unwrap();
        step(&mut seq, &mut state, Event::Missed { attempt, now: 10.0 });

        assert_eq!(state, Older::Failed { at: 10.0 });
        assert_eq!(
            near(&mut seq, &mut state, false, 20.0),
            None,
            "the layout the failure caused must not ask again, however late"
        );
        assert_eq!(
            near(&mut seq, &mut state, true, 10.5),
            None,
            "a momentum scroll right after the failure must not become a burst"
        );
        assert_eq!(state, Older::Failed { at: 10.0 });
        assert!(near(&mut seq, &mut state, true, 12.0).is_some());
    }

    #[test]
    fn an_answer_to_an_attempt_the_state_no_longer_holds_changes_nothing() {
        let (mut seq, mut state) = (Seq::new(), Older::Idle);
        let old = near(&mut seq, &mut state, false, 0.0).unwrap();
        // Another conversation opens while the page is on its way.
        step(
            &mut seq,
            &mut state,
            Event::Hello {
                same: false,
                more: true,
            },
        );
        let new = near(&mut seq, &mut state, false, 0.0).unwrap();

        step(
            &mut seq,
            &mut state,
            Event::Landed {
                attempt: old,
                more: false,
            },
        );
        step(
            &mut seq,
            &mut state,
            Event::Missed {
                attempt: old,
                now: 1.0,
            },
        );
        assert_eq!(state, Older::Loading(new));
    }

    #[test]
    fn a_reconnect_keeps_a_start_reached_and_a_request_on_its_way_and_rearms_after_a_failure() {
        let (mut seq, mut state) = (Seq::new(), Older::Exhausted);
        step(
            &mut seq,
            &mut state,
            Event::Hello {
                same: true,
                more: true,
            },
        );
        assert_eq!(state, Older::Exhausted);
        step(
            &mut seq,
            &mut state,
            Event::Hello {
                same: false,
                more: true,
            },
        );
        assert_eq!(state, Older::Idle);
        step(
            &mut seq,
            &mut state,
            Event::Hello {
                same: true,
                more: false,
            },
        );
        assert_eq!(state, Older::Exhausted);

        let (mut seq, mut state) = (Seq::new(), Older::Idle);
        let attempt = near(&mut seq, &mut state, false, 0.0).unwrap();
        step(
            &mut seq,
            &mut state,
            Event::Hello {
                same: true,
                more: true,
            },
        );
        assert_eq!(state, Older::Loading(attempt));

        step(&mut seq, &mut state, Event::Missed { attempt, now: 1.0 });
        step(
            &mut seq,
            &mut state,
            Event::Hello {
                same: true,
                more: true,
            },
        );
        assert_eq!(state, Older::Idle, "the server is back: ask again at once");
        assert!(near(&mut seq, &mut state, false, 1.1).is_some());
    }
}
