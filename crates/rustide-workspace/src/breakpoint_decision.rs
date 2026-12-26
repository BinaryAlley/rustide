//! The [`BreakpointDecision`] type, with what it needs and what comes of it.

use std::{
    collections::{BTreeMap, VecDeque},
    mem,
};

use rustide_debug_adapter::{AdapterResponse, CallFrame, DebuggedThreadId};

use crate::{
    BreakpointId, BreakpointPart, LineBreakpoint,
    breakpoint_message::{MessageName, MessagePiece},
    breakpoint_progress::BreakpointProgress,
    debugger_words::in_one_line,
};

/// What a session remembers of each breakpoint.
pub(crate) type ProgressByBreakpoint = BTreeMap<BreakpointId, BreakpointProgress>;

/// Goes through the breakpoints at the place where the program stands, one after the other, and finds out which are hit, what they write and whether the
/// program pauses (BREAKPOINT-081 to BREAKPOINT-084).
///
/// It asks the debugger nothing itself. [`Self::advance`] returns what has to be asked next, and [`Self::take_answer`] takes the answer. The first thing that
/// cannot be evaluated ends it, and the program pauses.
#[derive(Debug)]
pub(crate) struct BreakpointDecision {
    /// Where the program stands.
    place: StopPlace,
    /// The breakpoints that were not looked at yet.
    upcoming: VecDeque<LineBreakpoint>,
    /// What the debugger was asked last, until it has answered.
    asked: Option<Asked>,
    /// What is left of the message that is being written, and what was written of it.
    message: Option<(VecDeque<MessagePiece>, String)>,
    /// What has come of it so far.
    outcome: DecisionOutcome,
}

/// Where the program stands while it is decided whether it pauses.
#[derive(Debug, Clone, Default)]
pub(crate) struct StopPlace {
    /// The thread that came to the breakpoints.
    pub(crate) thread_id: Option<DebuggedThreadId>,
    /// The newest frames of its call stack, at least the one with the breakpoints.
    pub(crate) frames: Vec<CallFrame>,
    /// The name of the program's process.
    pub(crate) process_name: Option<String>,
    /// The number of the program's process.
    pub(crate) process_id: Option<u32>,
    /// What the debugger has said of the expression of the only breakpoint there, when it evaluates that itself: that it holds, or why it could not be
    /// evaluated. It is `None` when the session has to have the expressions evaluated.
    pub(crate) told_condition: Option<Result<(), String>>,
}

/// What a [`BreakpointDecision`] needs next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum DecisionNeed {
    /// The value of an expression in the newest frame.
    Value(String),
    /// The threads of the program with their names.
    Threads,
    /// Nothing: every breakpoint was looked at.
    Nothing,
}

/// What came of a [`BreakpointDecision`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct DecisionOutcome {
    /// Whether the program pauses there.
    pub(crate) should_pause: bool,
    /// The messages, in order.
    pub(crate) messages: Vec<String>,
    /// Which part of a breakpoint could not be evaluated, and why.
    pub(crate) failure: Option<(BreakpointPart, String)>,
    /// Whether a breakpoint was hit.
    pub(crate) has_hits: bool,
    /// The breakpoints that have taken effect.
    pub(crate) effective: Vec<BreakpointId>,
}

/// What the debugger was asked.
#[derive(Debug)]
enum Asked {
    /// The value of the expression of the breakpoint.
    Condition(LineBreakpoint),
    /// The value of an expression in the message.
    MessageValue,
    /// The name of the thread, for the message.
    ThreadName,
}

impl BreakpointDecision {
    /// Creates the decision about `breakpoints`, which are those at `place` that can be hit.
    pub(crate) fn new(breakpoints: Vec<LineBreakpoint>, place: StopPlace) -> Self {
        Self { place, upcoming: breakpoints.into(), asked: None, message: None, outcome: DecisionOutcome::default() }
    }

    /// Returns the frame with the breakpoints, in which expressions are evaluated.
    pub(crate) fn frame(&self) -> Option<&CallFrame> {
        self.place.frames.first()
    }

    /// Returns what has come of it.
    pub(crate) fn into_outcome(self) -> DecisionOutcome {
        self.outcome
    }

    /// Goes on as far as possible without the debugger, keeps what the session is to remember in `progress`, and returns what the debugger has to be asked.
    pub(crate) fn advance(&mut self, progress: &mut ProgressByBreakpoint) -> DecisionNeed {
        loop {
            if let Some(need) = self.write_message() {
                return need;
            }
            let Some(breakpoint) = self.upcoming.pop_front() else { return DecisionNeed::Nothing };
            let Some(expression) = &breakpoint.settings.expression else {
                self.hit(breakpoint, progress);
                continue;
            };
            match self.place.told_condition.take() {
                Some(Ok(())) => self.hit(breakpoint, progress),
                Some(Err(reason)) => self.fail(BreakpointPart::Condition, &reason),
                None => {
                    let need = DecisionNeed::Value(expression.text().to_owned());
                    self.asked = Some(Asked::Condition(breakpoint));
                    return need;
                }
            }
        }
    }

    /// Takes `answer`, the debugger's answer to what [`Self::advance`] returned last, or the words with which it refused.
    pub(crate) fn take_answer(&mut self, answer: Result<AdapterResponse, String>, progress: &mut ProgressByBreakpoint) {
        match (self.asked.take(), answer) {
            (Some(Asked::Condition(breakpoint)), Ok(AdapterResponse::Value(value))) => {
                let Some(expression) = &breakpoint.settings.expression else { return };
                match progress.entry(breakpoint.id).or_default().does_hold(expression, &value.text) {
                    Ok(true) => self.hit(breakpoint, progress),
                    Ok(false) => {}
                    Err(reason) => self.fail(BreakpointPart::Condition, &reason),
                }
            }
            (Some(Asked::MessageValue), Ok(AdapterResponse::Value(value))) => self.write(&value.text),
            (Some(Asked::ThreadName), Ok(AdapterResponse::Threads(threads))) => {
                let name = threads.into_iter().find(|thread| Some(thread.id) == self.place.thread_id).map(|thread| thread.name);
                self.write(&name.unwrap_or_default());
            }
            (Some(asked), answer) => {
                let part = if matches!(asked, Asked::Condition(_)) { BreakpointPart::Condition } else { BreakpointPart::Message };
                self.fail(part, answer.err().as_deref().unwrap_or("The debugger gave no value."));
            }
            (None, _) => {}
        }
    }

    /// Takes that `breakpoint` is hit: it takes effect when the condition on its hits holds.
    fn hit(&mut self, breakpoint: LineBreakpoint, progress: &mut ProgressByBreakpoint) {
        let LineBreakpoint { id, settings, .. } = breakpoint;
        let known = progress.entry(id).or_default();
        self.outcome.has_hits = true;
        if !known.count_hit(settings.hit_condition) {
            return;
        }
        known.has_taken_effect = true;
        known.is_spent = settings.is_disabled_once_hit;
        self.outcome.effective.push(id);
        self.outcome.should_pause |= settings.action.as_ref().is_none_or(|action| !action.should_go_on);
        self.message = settings.action.map(|action| (action.message.pieces().iter().cloned().collect(), String::new()));
    }

    /// Takes that `part` of a breakpoint could not be evaluated, for `reason`: the program pauses, and nothing more is evaluated.
    fn fail(&mut self, part: BreakpointPart, reason: &str) {
        self.outcome.failure = Some((part, in_one_line(reason)));
        self.outcome.should_pause = true;
        self.upcoming.clear();
        self.message = None;
    }

    /// Writes `text` into the message.
    fn write(&mut self, text: &str) {
        if let Some((_, written)) = &mut self.message {
            written.push_str(text);
        }
    }

    /// Writes the message as far as possible without the debugger, and returns what the debugger has to be asked for the rest; `None` when there is none.
    fn write_message(&mut self) -> Option<DecisionNeed> {
        while let Some((pieces, written)) = &mut self.message {
            let Some(piece) = pieces.pop_front() else {
                let finished = in_one_line(&mem::take(written));
                self.outcome.messages.push(finished);
                self.message = None;
                break;
            };
            match piece {
                MessagePiece::Text(text) => written.push_str(&text),
                MessagePiece::Expression(expression) => {
                    self.asked = Some(Asked::MessageValue);
                    return Some(DecisionNeed::Value(expression));
                }
                MessagePiece::Name(MessageName::ThreadName) => {
                    self.asked = Some(Asked::ThreadName);
                    return Some(DecisionNeed::Threads);
                }
                MessagePiece::Name(name) => written.push_str(&self.place.text_of(name)),
            }
        }
        None
    }
}

impl StopPlace {
    /// Returns what is written for `name`; nothing for what the debugger has not told.
    fn text_of(&self, name: MessageName) -> String {
        let function = |index: usize| self.frames.get(index).map_or_default(|frame| frame.name.clone());
        match name {
            MessageName::Function => function(0),
            MessageName::Caller => function(1),
            MessageName::CallStack => self.frames.iter().map(|frame| frame.name.as_str()).collect::<Vec<_>>().join(" < "),
            MessageName::ThreadId => self.thread_id.map_or_default(|thread_id| thread_id.to_string()),
            MessageName::ProcessId => self.process_id.map_or_default(|process_id| process_id.to_string()),
            MessageName::ProcessName => self.process_name.clone().unwrap_or_default(),
            // The debugger is asked for it.
            MessageName::ThreadName => String::new(),
        }
    }
}
