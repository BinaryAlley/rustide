//! The [`EvaluationQueue`], [`EvaluationEnd`] and [`QueuedEvaluation`] types.

use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

use rustide_debug_adapter::{AdapterRequest, AdapterResponse, CallFrameId, DebugAdapterClient, DebugAdapterError};
use rustide_host_protocol::EvaluationStep;

use crate::{
    DebugSessionEvent, DebugSessionStep, EVALUATED_MEMBER_LIMIT, ExpressionAnswer, FinishedPlan, PendingDebugAnswer, PlanAnswer,
    open_expression::{ExpressionProgress, OpenExpression},
    pause_watch::PauseWatch,
    pending_debug_answer::AnswerPurpose,
    plan_runner::{PlanProgress, PlanRunner},
};

/// What a session has the debugger evaluate in a pause: one evaluation at a time, in the order in which they were asked for. The debugger runs them one after
/// the other anyway, and one that it was not asked for yet can be taken back (EXPREAD-013).
#[derive(Debug, Default)]
pub(crate) struct EvaluationQueue {
    /// The one that the debugger is at.
    running: Option<RunningEvaluation>,
    /// Those that wait, the next one first.
    waiting: VecDeque<QueuedEvaluation>,
    /// How many evaluations have begun.
    count: u64,
}

/// Why evaluations end without the debugger's answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EvaluationEnd {
    /// The program goes on.
    RanOn,
    /// The session is over.
    SessionEnded,
}

/// Something that is to be evaluated.
#[derive(Debug)]
enum QueuedEvaluation {
    /// An expression as the user typed it (IMMEDIATE-003).
    Expression {
        /// How far it is.
        open: OpenExpression,
        /// The request that asks for its value.
        request: AdapterRequest,
    },
    /// The plan of an expression (EXPREAD-013).
    Plan {
        /// The number that whoever asked gave it.
        number: u64,
        /// What carries it out.
        runner: PlanRunner,
    },
}

/// The evaluation that the debugger is at.
#[derive(Debug)]
struct RunningEvaluation {
    /// Which evaluation of the session it is.
    evaluation: u64,
    /// The number of the request that waits for its answer.
    sequence: u64,
    /// When the debugger was asked that.
    asked_at: Instant,
    /// What is evaluated.
    evaluated: QueuedEvaluation,
}

impl EvaluationQueue {
    /// Returns whether an expression of the user is evaluated or waits.
    pub(crate) fn has_expression(&self) -> bool {
        self.running.iter().map(|running| &running.evaluated).chain(&self.waiting).any(QueuedEvaluation::is_expression)
    }

    /// Adds `expression`, which the user has typed, with the owner's number `number`, to be evaluated in the frame `frame_id`.
    pub(crate) fn add_expression(&mut self, number: u64, expression: String, frame_id: CallFrameId) {
        let request = AdapterRequest::evaluate(expression, frame_id);
        self.waiting.push_back(QueuedEvaluation::Expression { open: OpenExpression { number, value: None }, request });
    }

    /// Adds `plan` with the owner's number `number`, to be carried out in the frame `frame_id`.
    pub(crate) fn add_plan(&mut self, number: u64, plan: EvaluationStep, frame_id: CallFrameId) {
        self.waiting.push_back(QueuedEvaluation::Plan { number, runner: PlanRunner::new(plan, frame_id) });
    }

    /// Takes the user's expression out, and returns whether there was one. When it runs already, `client` is told that its answer is not wanted any more, which
    /// can be on its way and is dropped then.
    pub(crate) fn remove_expression(&mut self, client: &DebugAdapterClient) -> bool {
        if let Some(running) = self.running.take_if(|running| running.evaluated.is_expression()) {
            client.cancel(running.sequence);
            return true;
        }
        self.waiting.iter().position(QueuedEvaluation::is_expression).and_then(|place| self.waiting.remove(place)).is_some()
    }

    /// Takes the plan `number` out if it waits, and returns whether it did.
    pub(crate) fn remove_plan(&mut self, number: u64) -> bool {
        let is_wanted = |queued: &QueuedEvaluation| matches!(queued, QueuedEvaluation::Plan { number: other, .. } if *other == number);
        self.waiting.iter().position(is_wanted).and_then(|place| self.waiting.remove(place)).is_some()
    }

    /// Begins with the next evaluation when none runs, asking `client` about the pause that `pause` tells of, and adds to `step` what follows.
    pub(crate) fn go_on(&mut self, client: &DebugAdapterClient, pause: &PauseWatch, step: &mut DebugSessionStep) {
        while self.running.is_none()
            && let Some(mut evaluated) = self.waiting.pop_front()
        {
            if let Some(request) = evaluated.begin(step) {
                self.count = self.count.saturating_add(1);
                self.running = Some(RunningEvaluation::ask(self.count, evaluated, request, client, pause, step));
            }
        }
    }

    /// Takes `result`, the debugger's answer for the evaluation `evaluation`, unless that one is over, and goes on: with that evaluation when it needs more,
    /// and with the next one otherwise. `client`, `pause` and `step` are those of [`Self::go_on`].
    pub(crate) fn take(
        &mut self,
        evaluation: u64,
        result: Result<AdapterResponse, DebugAdapterError>,
        client: &DebugAdapterClient,
        pause: &PauseWatch,
        step: &mut DebugSessionStep,
    ) {
        if let Some(RunningEvaluation { asked_at, mut evaluated, .. }) = self.running.take_if(|running| running.evaluation == evaluation)
            && let Some(request) = evaluated.take(result, asked_at.elapsed(), step)
        {
            self.running = Some(RunningEvaluation::ask(evaluation, evaluated, request, client, pause, step));
        }
        self.go_on(client, pause, step);
    }

    /// Ends every evaluation as `end` tells, and adds that to `step`. `client` is told that the answer to the one that runs is not wanted any more; there is
    /// none when the debugger ends too (DEBUGRUN-027).
    pub(crate) fn end(&mut self, end: EvaluationEnd, client: Option<&DebugAdapterClient>, step: &mut DebugSessionStep) {
        let running = self.running.take();
        if let (Some(client), Some(running)) = (client, &running) {
            client.cancel(running.sequence);
        }
        for evaluated in running.map(|running| running.evaluated).into_iter().chain(self.waiting.drain(..)) {
            evaluated.end(end, step);
        }
    }
}

impl RunningEvaluation {
    /// Sends `request` for `evaluated`, the evaluation `evaluation`, to `client`, adds its answer to what `step` waits for, and returns the evaluation as it
    /// runs now. The answer is wanted only while the pause of `pause` lasts.
    fn ask(
        evaluation: u64,
        evaluated: QueuedEvaluation,
        request: AdapterRequest,
        client: &DebugAdapterClient,
        pause: &PauseWatch,
        step: &mut DebugSessionStep,
    ) -> Self {
        let response = client.request(request);
        let sequence = response.sequence();
        step.pending.push(PendingDebugAnswer::about_pause(AnswerPurpose::Evaluating { evaluation }, response, pause.clone()));
        Self { evaluation, sequence, asked_at: Instant::now(), evaluated }
    }
}

impl QueuedEvaluation {
    /// Returns whether the user typed this.
    const fn is_expression(&self) -> bool {
        matches!(self, Self::Expression { .. })
    }

    /// Begins, and returns what to ask the debugger; `None` when it is over already, which `step` is told.
    fn begin(&mut self, step: &mut DebugSessionStep) -> Option<AdapterRequest> {
        match self {
            Self::Expression { request, .. } => Some(request.clone()),
            Self::Plan { number, runner } => asked_or_finished(*number, runner.start(), step),
        }
    }

    /// Takes `result`, what the debugger answered after `elapsed`, and returns what to ask it next; `None` when the evaluation is over, which `step` is told.
    fn take(&mut self, result: Result<AdapterResponse, DebugAdapterError>, elapsed: Duration, step: &mut DebugSessionStep) -> Option<AdapterRequest> {
        match self {
            Self::Expression { open, .. } => match open.take(result) {
                ExpressionProgress::NeedsMembers(set) => Some(AdapterRequest::Variables { set, first: 0, count: EVALUATED_MEMBER_LIMIT }),
                ExpressionProgress::Done(answer) => {
                    step.events.push(DebugSessionEvent::ExpressionEvaluated { number: open.number, answer });
                    None
                }
            },
            Self::Plan { number, runner } => asked_or_finished(*number, runner.take(result, elapsed), step),
        }
    }

    /// Ends without an answer, and tells `step` why.
    fn end(self, end: EvaluationEnd, step: &mut DebugSessionStep) {
        match self {
            Self::Expression { open, .. } => {
                let answer = match end {
                    EvaluationEnd::RanOn => ExpressionAnswer::RanOn,
                    EvaluationEnd::SessionEnded => ExpressionAnswer::SessionEnded,
                };
                step.events.push(DebugSessionEvent::ExpressionEvaluated { number: open.number, answer });
            }
            Self::Plan { number, .. } => {
                let answer = match end {
                    EvaluationEnd::RanOn => PlanAnswer::RanOn,
                    EvaluationEnd::SessionEnded => PlanAnswer::SessionEnded,
                };
                step.finished_plans.push(FinishedPlan { number, answer });
            }
        }
    }
}

/// Returns what the plan `number`, which is as far as `progress`, asks next; `None` when it is over, which `step` is told.
fn asked_or_finished(number: u64, progress: PlanProgress, step: &mut DebugSessionStep) -> Option<AdapterRequest> {
    match progress {
        PlanProgress::Asks(request) => Some(request),
        PlanProgress::Done(answer) => {
            step.finished_plans.push(FinishedPlan { number, answer });
            None
        }
    }
}
