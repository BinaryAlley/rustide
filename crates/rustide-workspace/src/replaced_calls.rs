//! The [`ReplacedCalls`] and [`CallSearch`] types: how the calls of the stopped program are found at an exception (DEBUGRUN-129).

use rustide_debug_adapter::{AdapterRequest, CallFrame, DebuggedThreadId};

use crate::{LISTED_FRAME_LIMIT, PausedFrames};

/// How many times the debugger is asked at most for the calls of the stopped program.
const SEARCH_LIMIT: u32 = 32;

/// How many of the newest calls are those with which the runtime throws, when the debugger lists calls out of the text of an exception.
const THROWING_CALL_COUNT: usize = 2;

/// How the names of the runtime's calls begin that handle exceptions.
const EXCEPTION_HANDLING: &str = "System.Runtime.EH.";

/// The name of a call that has no source, as far as is known, and whose own name the debugger does not tell.
const UNNAMED_CALL: &str = "[External Code]";

/// The calls that the debugger has read out of the text of an exception, in place of those of the stopped program.
///
/// It does so whenever the first call of the part that it is asked for has no line, as long as the text has a call at that place. So the calls that are passed
/// over until it lists others are calls without a source.
#[derive(Debug)]
pub(crate) struct ReplacedCalls {
    /// The thread that they are of.
    thread_id: DebuggedThreadId,
    /// The calls out of the text, the newest first.
    from_text: Vec<CallFrame>,
    /// How many of them there are, when the debugger told it.
    total_count: Option<u64>,
    /// How many of the newest calls of the stopped program are passed over.
    passed_count: u32,
}

/// How far the search for the calls of the stopped program has come.
#[derive(Debug)]
pub(crate) enum CallSearch {
    /// It is over, with what is known of the calls.
    Over(PausedFrames),
    /// The debugger has to be asked once more ([`ReplacedCalls::request`]).
    GoesOn(ReplacedCalls),
}

impl ReplacedCalls {
    /// Begins the search with `frames`, the first answer about the calls of `thread_id`. It is over at once unless they come out of the text of an exception.
    pub(crate) fn search(thread_id: DebuggedThreadId, frames: PausedFrames) -> CallSearch {
        match frames {
            PausedFrames::Listed { frames: from_text, total_count } if are_from_text(&from_text) => {
                CallSearch::GoesOn(Self { thread_id, from_text, total_count, passed_count: 1 })
            }
            other @ (PausedFrames::Listed { .. } | PausedFrames::Refused { .. } | PausedFrames::Unknown) => CallSearch::Over(other),
        }
    }

    /// Returns the next request for the calls of the stopped program.
    pub(crate) const fn request(&self) -> AdapterRequest {
        let frame_limit = LISTED_FRAME_LIMIT.saturating_sub(self.passed_count);
        AdapterRequest::StackTrace { thread_id: self.thread_id, first_frame: self.passed_count, frame_limit }
    }

    /// Goes on with `answer`, what the debugger has answered to [`Self::request`].
    pub(crate) fn take(self, answer: PausedFrames) -> CallSearch {
        let PausedFrames::Listed { frames, total_count } = answer else { return self.give_up() };
        if are_from_text(&frames) {
            // Behind the last call of the text there is nothing left to put in place of the others.
            let can_go_on = self.passed_count < SEARCH_LIMIT && self.passed() < self.from_text.len();
            return if can_go_on { CallSearch::GoesOn(Self { passed_count: self.passed_count.saturating_add(1), ..self }) } else { self.give_up() };
        }
        if frames.iter().all(|frame| frame.source.is_none()) {
            return self.give_up();
        }
        CallSearch::Over(self.with_stopped(frames, total_count))
    }

    /// Returns [`Self::passed_count`] as a number of items.
    fn passed(&self) -> usize {
        usize::try_from(self.passed_count).unwrap_or(usize::MAX)
    }

    /// Ends the search with the calls out of the text.
    fn give_up(self) -> CallSearch {
        CallSearch::Over(PausedFrames::Listed { frames: self.from_text, total_count: self.total_count })
    }

    /// Returns the calls of the stopped program: `frames`, which the debugger has listed behind those that were passed over, of `total_count` calls in all. The
    /// ones with which the runtime throws are left out.
    fn with_stopped(self, frames: Vec<CallFrame>, total_count: Option<u64>) -> PausedFrames {
        let passed = self.passed();
        let is_throwing = |frame: &CallFrame| frame.source.is_none() && frame.name.starts_with(EXCEPTION_HANDLING);
        let listed_throwing_count = if passed <= THROWING_CALL_COUNT { frames.iter().take_while(|frame| is_throwing(frame)).count() } else { 0 };
        // The debugger knows a call by its place, so the identifier of the call of the text at the same place is that of the one that was passed over.
        let unnamed = self.from_text.into_iter().take(passed).skip(THROWING_CALL_COUNT).map(|replaced| CallFrame {
            id: replaced.id,
            name: UNNAMED_CALL.to_owned(),
            source: None,
            line: 0,
            column: 0,
            end_line: 0,
            end_column: 0,
            module_id: String::new(),
        });
        let most = usize::try_from(LISTED_FRAME_LIMIT).unwrap_or(usize::MAX);
        let frames = unnamed.chain(frames.into_iter().skip(listed_throwing_count)).take(most).collect();
        let left_out = u64::try_from(passed.min(THROWING_CALL_COUNT).saturating_add(listed_throwing_count)).unwrap_or(u64::MAX);
        PausedFrames::Listed { frames, total_count: total_count.map(|total| total.saturating_sub(left_out)) }
    }
}

/// Returns whether the debugger has read `frames` out of a text, which tells the file and the line of each, and neither its module nor its column.
fn are_from_text(frames: &[CallFrame]) -> bool {
    !frames.is_empty() && frames.iter().all(|frame| frame.source.is_some() && frame.line > 0 && frame.column == 0 && frame.module_id.is_empty())
}

#[cfg(test)]
#[path = "../tests/unit/replaced_calls.rs"]
mod tests;
