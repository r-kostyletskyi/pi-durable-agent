//! How a message joins a run that is going: web's `toolbar/send-modes.ts` and the rules around it in
//! `composer.tsx`.

use crate::protocol::QueuedMode;

/// Steer reaches the agent after its next tool round, Queue after its answer, Interrupt stops the run
/// and goes at once.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SendMode {
    #[default]
    Steer,
    FollowUp,
    Interrupt,
}

pub const MODES: [SendMode; 3] = [SendMode::Steer, SendMode::FollowUp, SendMode::Interrupt];

impl SendMode {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Steer => "Steer",
            Self::FollowUp => "Queue",
            Self::Interrupt => "Interrupt",
        }
    }

    pub const fn hint(self) -> &'static str {
        match self {
            Self::Steer => "read after the current step",
            Self::FollowUp => "read when this run ends",
            Self::Interrupt => "stop the run now, then send",
        }
    }

    /// The `mode` of `POST /api/messages`.
    const fn wire(self) -> &'static str {
        match self {
            Self::Steer => "steer",
            Self::FollowUp => "followUp",
            Self::Interrupt => "interrupt",
        }
    }

    /// The mode a waiting message was sent in, for taking it back into the composer.
    pub const fn of_queued(mode: QueuedMode) -> Self {
        match mode {
            QueuedMode::Steer => Self::Steer,
            QueuedMode::FollowUp => Self::FollowUp,
        }
    }
}

/// What goes in the send's body: a mode means something only while a run is going.
pub fn wire(mode: SendMode, busy: bool) -> Option<&'static str> {
    busy.then(|| mode.wire())
}

/// The mode once the run's state is known: an Interrupt is for the run it was chosen in, so with no
/// run going the next one starts on Steer again.
pub fn settled(mode: SendMode, busy: bool) -> SendMode {
    match mode {
        SendMode::Interrupt if !busy => SendMode::Steer,
        mode => mode,
    }
}

/// The mode after a message went: an Interrupt was spent on it; Steer and Queue stay chosen.
pub fn after_send(mode: SendMode) -> SendMode {
    match mode {
        SendMode::Interrupt => SendMode::Steer,
        mode => mode,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mode_is_sent_only_while_a_run_is_going() {
        assert_eq!(wire(SendMode::FollowUp, true), Some("followUp"));
        assert_eq!(wire(SendMode::Interrupt, true), Some("interrupt"));
        assert_eq!(wire(SendMode::Steer, true), Some("steer"));
        assert_eq!(wire(SendMode::FollowUp, false), None);
    }

    #[test]
    fn an_interrupt_is_for_one_run_and_the_other_modes_stay_chosen() {
        assert_eq!(settled(SendMode::Interrupt, true), SendMode::Interrupt);
        assert_eq!(settled(SendMode::Interrupt, false), SendMode::Steer);
        assert_eq!(settled(SendMode::FollowUp, false), SendMode::FollowUp);
        assert_eq!(after_send(SendMode::Interrupt), SendMode::Steer);
        assert_eq!(after_send(SendMode::FollowUp), SendMode::FollowUp);
    }

    #[test]
    fn a_queued_message_comes_back_in_the_mode_it_was_sent_in() {
        assert_eq!(
            SendMode::of_queued(QueuedMode::FollowUp),
            SendMode::FollowUp
        );
        assert_eq!(SendMode::of_queued(QueuedMode::Steer), SendMode::Steer);
    }
}
