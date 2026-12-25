//! The [`StandstillWatch`] type.

use std::time::Duration;

/// How many answers in a row, without a sign of life of the program between them, show that it stands still (DEBUGRUN-130).
const STANDSTILL_ANSWER_COUNT: u32 = 20;

/// Finds out whether a program that runs in the words of the debugger stands still because of it (DEBUGRUN-130).
///
/// The debugger lists the calls of a program that stands still, and refuses those of one that runs, but for a moment now and then. So the session asks for them
/// again and again, and this counts the answers.
#[derive(Debug, Default)]
pub(crate) struct StandstillWatch {
    /// Whether the debugger was asked to pause the program, and the program has not been seen to run since. Only such a program can stand still.
    is_suspected: bool,
    /// How often a look was begun, by which an answer to an earlier one is known.
    number: u64,
    /// What is known since the program was let run; `None` while nobody looks.
    look: Option<StandstillLook>,
}

/// What is known of a program since it was let run.
#[derive(Debug, Default)]
struct StandstillLook {
    /// The processor time that the program had used when the first of the counted answers was asked for.
    processor_time: Option<Duration>,
    /// How many answers have come since without a sign of life.
    answer_count: u32,
    /// Whether the program was found to stand still.
    is_standing_still: bool,
}

impl StandstillWatch {
    /// Takes that the debugger is asked to pause the program.
    pub(crate) const fn suspect(&mut self) {
        self.is_suspected = true;
    }

    /// Takes that the program was let run, and returns whether somebody has to look at it from now on. When somebody does already, nothing changes.
    pub(crate) fn begin(&mut self) -> bool {
        if !self.is_suspected || self.look.is_some() {
            return false;
        }
        self.number = self.number.saturating_add(1);
        self.look = Some(StandstillLook::default());
        true
    }

    /// Takes that nobody has to look any more, because the program is paused, has ended, or cannot be judged. What is suspected of it stays.
    pub(crate) fn end(&mut self) {
        self.look = None;
    }

    /// Returns the number of the present look; `None` while nobody looks.
    pub(crate) fn number(&self) -> Option<u64> {
        self.look.as_ref().map(|_| self.number)
    }

    /// Returns whether the program stands still.
    pub(crate) fn is_standing_still(&self) -> bool {
        self.look.as_ref().is_some_and(|look| look.is_standing_still)
    }

    /// Takes that the program has used `processor_time` by now. When it has used some since the first of the counted answers, the count begins anew.
    pub(crate) fn take_processor_time(&mut self, processor_time: Duration) {
        let Some(look) = &mut self.look else { return };
        if look.processor_time == Some(processor_time) {
            look.is_standing_still |= look.answer_count >= STANDSTILL_ANSWER_COUNT;
        } else {
            *look = StandstillLook { processor_time: Some(processor_time), ..StandstillLook::default() };
        }
    }

    /// Takes that the debugger has reported something of the program, which begins the count anew.
    pub(crate) fn take_report(&mut self) {
        if let Some(look) = &mut self.look {
            *look = StandstillLook::default();
        }
    }

    /// Takes that the debugger has listed the calls for the look `number`, and returns whether that is the present one, which goes on.
    pub(crate) fn take_calls(&mut self, number: u64) -> bool {
        let is_present = self.number() == Some(number);
        if let Some(look) = self.look.as_mut().filter(|_| is_present) {
            look.answer_count = look.answer_count.saturating_add(1);
        }
        is_present
    }

    /// Takes that the debugger has refused the calls for the look `number`. When that is the present one, the program runs, and nobody has to look any more.
    pub(crate) fn take_refusal(&mut self, number: u64) {
        if self.number() == Some(number) {
            self.look = None;
            self.is_suspected = false;
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/standstill_watch.rs"]
mod tests;
