//! The [`ExpressionService`] type.

use std::{
    collections::HashMap,
    fmt,
    future::{Future as _, poll_fn},
    mem,
    ops::Range,
    path::PathBuf,
    pin::Pin,
    rc::Rc,
    sync::Arc,
    task::Poll,
    time::Duration,
};

use gpui::{App, AppContext as _, AsyncApp, Context, Entity, EventEmitter, Global, Subscription, Task, WeakEntity};
use rustide_commands::CommandOrigin;
use rustide_host_protocol::{EvaluationPart, EvaluationStep, ExpressionConstruct, ReadExpressionOutcome, Utf16Offset};
use rustide_language::LanguageServiceError;
use rustide_text::{ByteOffset, TextBuffer};
use rustide_workspace::{ExpressionFailure, FinishedPlan, PlanAnswer, SourcePosition, in_one_line};

use crate::{
    AgentPermissions, DebugService, DebugServiceError, DebuggedVariables, EvaluatedExpression, ExpressionEnd, ExpressionFacts, ExpressionReader,
    ExpressionReaders, ExpressionToRead, LanguageKnowledge, PausePlace, PausePlaceError, PausedCall, PlainSyntax, RUN_PROGRAMS, SettingsRegistry,
    expression_readings::ExpressionReadings, main_document_well, pause_places::PausePlaces,
};

/// How long the language service may take before the expression goes to the debugger without it (EXPREAD-004).
pub(crate) const READING_LIMIT: Duration = Duration::from_secs(2);

/// The longest expression and the longest value, in UTF-16 units (EXPREAD-010).
const LONGEST_EXPRESSION: usize = 4_096;

/// What is read when a program pauses for the first time, so that the language service has worked out by then what every reading needs (EXPREAD-026).
const FIRST_EXPRESSION: &str = "0";

/// Why an expression is not read when nothing is left of the statement that it would be read at (EXPREAD-027).
const STATEMENT_DELETED: &str = "The statement that the program is paused at is not in the text any more, so the expression cannot be read there.";

/// The application's expression service.
struct MainExpressions(Entity<ExpressionService>);

impl Global for MainExpressions {}

/// Whether an expression that can change the program is evaluated (VARIABLES-116).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EffectsRule {
    /// It is, because the user asked for it.
    Run,
    /// It is not, and ends as [`ExpressionEnd::SkippedForEffects`].
    Skip,
    /// No expression is evaluated, with effects or without: it is only read, and ends as [`ExpressionEnd::OnlyRead`]. That is how to find out whether
    /// something can be set (EXPREAD-012).
    OnlyRead,
}

/// What a user wants to know or to set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpressionRequest {
    /// The expression as it was typed.
    pub expression: String,
    /// What was typed as its new value, or `None` when nothing is to be set. Setting counts as an effect for nobody: whoever asks for it wants it.
    pub value: Option<String>,
    /// What to do when the expression has effects.
    pub effects: EffectsRule,
    /// Who asked for it. What an agent asked for is checked again right before it runs (MCPOPTIONS-041).
    pub origin: CommandOrigin,
}

/// Says that what the language service knows is something else now, or that it answers again: what [`ExpressionService`] told before can be read anew, and what
/// had ended as [`ExpressionEnd::NeedsLanguageService`] can be tried again (EXPREAD-004).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReadingsOutdated;

/// Says, as long as somebody keeps it, that a window with expressions is open ([`ExpressionService::keep_ready`]).
#[derive(Debug)]
#[must_use = "the service gets ready only as long as this is kept"]
pub struct ExpressionNeed(#[expect(dead_code, reason = "that it exists says everything")] Rc<()>);

/// Evaluates what a user typed in the paused program: it has the language read it first, and then has the [`DebugService`] carry out the plan that the language
/// made (specs/debugger/reading-expressions.md). This is the way to a value for every window with expressions. Its contract:
///
/// - [`ExpressionService::evaluate`] takes an expression, or a value to set to one, and the call that it belongs to. It returns a number at once and never
///   waits. An [`EvaluatedExpression`] with that number is emitted exactly once, however it ends, and always after the number was returned.
/// - Expressions are evaluated in the order in which they were read, which need not be that in which they were asked for. Whoever needs an order asks for the
///   next one when the one before has ended.
/// - [`ExpressionService::withdraw`] gives one up of which nothing has run yet. A Continue, a step and the end of the session end all that are left.
/// - What an agent asked for runs only when it may run programs at the moment in which its turn comes, and ends as [`ExpressionEnd::Forbidden`] otherwise. What
///   has begun by then goes on (MCPOPTIONS-041).
/// - The text goes to nobody but the language and, when the syntax allows it and the language does not answer, the debugger. No plan is told, only
///   [`ExpressionFacts`] and the end (EXPREAD-002).
/// - After something that can have changed the program, the subscribers of the [`DebugService`] get [`DebuggedVariables::Outdated`].
/// - An expression is read at the statement of its call where that is in the text that the language service has, however the text was changed since the program
///   paused. [`ExpressionService::place_of_current_call`] tells that place to whoever needs it too (EXPREAD-027).
/// - What the language says is kept for the session. [`ReadingsOutdated`] tells when that has lost its worth.
/// - A window with expressions keeps an [`ExpressionNeed`] while it is open, so that its first expression does not have to wait long.
///
/// It registers no command and no state. A feature that offers it to agents asks for the permissions that running and reading a program need (VARIABLES-121).
pub struct ExpressionService {
    /// What carries out the plans.
    debug: Entity<DebugService>,
    /// The number that was given last.
    last_number: u64,
    /// What has not ended yet.
    open: HashMap<u64, OpenExpression>,
    /// The number of the start whose session everything here belongs to.
    session: Option<u64>,
    /// What the language has said.
    readings: ExpressionReadings,
    /// The readings that took too long, for which the service still waits. The same is not asked a second time meanwhile.
    late: HashMap<ExpressionToRead, Task<()>>,
    /// What was said too late in this pause and is no reading, with the reason to tell when there is one. It is not asked again in the pause, because whoever
    /// reads again would wait for the same as before, without an end.
    late_failures: HashMap<ExpressionToRead, Option<ExpressionFailure>>,
    /// The reading that gets the language service ready, with the number of the start of the session that it was made for; no task when it was not needed.
    first_reading: Option<(u64, Option<Task<()>>)>,
    /// Kept by the service and by each window with expressions.
    need: Rc<()>,
    /// How often the knowledge of the language services had changed when it was looked at last, and whether they lacked the solution then.
    knowledge: (u64, bool),
    /// Where the paused program is in the open documents.
    places: PausePlaces,
    /// What keeps the service told.
    _subscriptions: Vec<Subscription>,
}

/// An expression that has not ended yet.
#[derive(Debug)]
struct OpenExpression {
    /// The call that it belongs to.
    call: PausedCall,
    /// What the user wants.
    request: ExpressionRequest,
    /// What reads the expression, when a language does.
    reader: Option<Arc<dyn ExpressionReader>>,
    /// What the language says of it, once it has.
    facts: Option<ExpressionFacts>,
    /// The reading that is under way; `None` once the debugger has the plan.
    reading: Option<Task<()>>,
    /// Whether it has run as an assignment that told no value, so that only what it has set is still read (EXPREAD-022). However that ends, it has run.
    has_set: bool,
    /// Why it does not run any more, when it was withdrawn because an agent that asked for it may not run programs any more.
    refusal: Option<String>,
}

impl EventEmitter<EvaluatedExpression> for ExpressionService {}

impl EventEmitter<ReadingsOutdated> for ExpressionService {}

impl ExpressionService {
    /// Returns the service of `app`, which has none until it is needed.
    pub fn global(app: &mut App) -> Entity<Self> {
        if let Some(main) = app.try_global::<MainExpressions>() {
            return main.0.clone();
        }
        let debug = DebugService::global(app);
        let service = app.new(|context| {
            let mut subscriptions = vec![
                context.subscribe(&debug, |this: &mut Self, _, finished: &FinishedPlan, event_context| this.take_answer(finished, event_context)),
                context.observe(&debug, |this, _, observer_context| this.follow_pause(observer_context)),
                context.observe_global::<LanguageKnowledge>(Self::follow_knowledge),
                context.observe_global::<SettingsRegistry>(Self::follow_permissions),
                context.observe_global::<AgentPermissions>(Self::follow_permissions),
            ];
            let documents = main_document_well(context);
            subscriptions.extend(documents.map(|well| context.observe(&well, |this, _, observer_context| this.follow_documents(observer_context))));
            Self {
                debug,
                last_number: 0,
                open: HashMap::new(),
                session: None,
                readings: ExpressionReadings::default(),
                late: HashMap::new(),
                late_failures: HashMap::new(),
                first_reading: None,
                need: Rc::new(()),
                knowledge: knowledge_of(context),
                places: PausePlaces::default(),
                _subscriptions: subscriptions,
            }
        });
        app.set_global(MainExpressions(service.clone()));
        service
    }

    /// Has `request` evaluated in `call` of the paused program, and returns the number that its [`EvaluatedExpression`] will have. It can run code of the
    /// program.
    ///
    /// # Errors
    ///
    /// Returns [`DebugServiceError::NoSession`] without a session, [`DebugServiceError::Session`] when the program is not paused, and
    /// [`DebugServiceError::PauseOver`] when it is in another pause than `call`. Nothing is emitted then.
    pub fn evaluate(&mut self, call: PausedCall, request: ExpressionRequest, context: &mut Context<'_, Self>) -> Result<u64, DebugServiceError> {
        let statement = self.statement_now(call, context)?;
        self.enter_session(call.start);
        self.last_number = self.last_number.saturating_add(1);
        let number = self.last_number;
        let is_too_long = |text: &str| text.encode_utf16().nth(LONGEST_EXPRESSION).is_some();
        let has_long_text = is_too_long(&request.expression) || request.value.as_deref().is_some_and(is_too_long);
        let reader = statement.as_ref().and_then(|statement| ExpressionReaders::reader_for(context, &statement.path));
        let asked = reader.as_ref().zip(statement).map(|(reader, statement)| statement.into_question(reader.as_ref(), &request));
        self.open.insert(number, OpenExpression { call, request, reader, facts: None, reading: None, has_set: false, refusal: None });
        match asked {
            _ if has_long_text => {
                let words = format!("An expression and a value can have at most {LONGEST_EXPRESSION} characters each.");
                self.end(number, ExpressionEnd::Failed(ExpressionFailure::Refused { words }), context);
            }
            Some(Ok(asked)) => self.read(number, asked, context),
            Some(Err(end)) => self.fall_back(number, end, context),
            None => self.fall_back(number, ExpressionEnd::NeedsLanguageService, context),
        }
        Ok(number)
    }

    /// Returns where the statement of the current call of the paused program is now, in the text of its open document (EXPREAD-027).
    ///
    /// # Errors
    ///
    /// Returns a [`PausePlaceError`] when there is no such place.
    pub fn place_of_current_call(&self, app: &App) -> Result<PausePlace, PausePlaceError> {
        let debug = self.debug.read(app);
        self.places.of_frame(debug.current_frame().ok_or(PausePlaceError::NoCall)?, debug, app)
    }

    /// Returns where the statement of `call` is for the language service, or `None` when the debugger knows no source of the call. A file that is not open is
    /// as it was when the program paused.
    ///
    /// # Errors
    ///
    /// Returns what [`DebugService::statement_of`] returns.
    fn statement_now(&self, call: PausedCall, app: &App) -> Result<Option<StatementNow>, DebugServiceError> {
        let debug = self.debug.read(app);
        let Some((frame, (path, line, column))) = debug.frame_of(call)?.zip(debug.statement_of(call)?) else { return Ok(None) };
        let place = match self.places.of_frame(frame, debug, app) {
            Ok(place) => {
                let position = SourcePosition::of(place.offset, &place.text);
                Some((position.line.saturating_sub(1), position.column.unwrap_or(1).saturating_sub(1)))
            }
            Err(PausePlaceError::Deleted) => None,
            // The language service has the file from the disk or says itself what is wrong with the place.
            Err(PausePlaceError::NoCall | PausePlaceError::NoSource | PausePlaceError::NotOpen | PausePlaceError::StillRead | PausePlaceError::NoSuchLine) => {
                Some((line, column))
            }
        };
        Ok(Some(StatementNow { path, place }))
    }

    /// Gives up the expression `number`, which ends as [`ExpressionEnd::Withdrawn`] when nothing of it has run yet. The debugger does not give up what the
    /// program is at, so one that runs ends with its answer. Nothing happens for one that has ended.
    pub fn withdraw(&mut self, number: u64, context: &mut Context<'_, Self>) {
        match self.open.get(&number) {
            Some(OpenExpression { reading: Some(_), .. }) => self.end(number, ExpressionEnd::Withdrawn, context),
            Some(_) => self.debug.update(context, |debug, debug_context| debug.withdraw_plan(number, debug_context)),
            None => {}
        }
    }

    /// Returns what the syntax of `expression` shows in the language of `call`, without the language service, and [`PlainSyntax::Other`] where no language
    /// reads expressions or the pause of `call` is over. That is how to tell whether one that the compiler finds wrong could change the program
    /// (VARIABLES-115).
    pub fn plain_syntax(&self, call: PausedCall, expression: &str, app: &App) -> PlainSyntax {
        self.reader_of(call, app).map_or(PlainSyntax::Other, |known| known.plain_syntax(expression))
    }

    /// Returns whether `expression` looks in the language of `call` like something that has a place for a value, without the language service: a name, a member
    /// or an element (VARIABLES-118). It is `false` where no language reads expressions or the pause of `call` is over.
    pub fn looks_settable(&self, call: PausedCall, expression: &str, app: &App) -> bool {
        self.reader_of(call, app).is_some_and(|known| known.looks_settable(expression))
    }

    /// Returns what reads the expressions of `call`, unless its pause is over.
    fn reader_of(&self, call: PausedCall, app: &App) -> Option<Arc<dyn ExpressionReader>> {
        let (path, ..) = self.debug.read(app).statement_of(call).ok().flatten()?;
        ExpressionReaders::reader_for(app, &path)
    }

    /// Says that a window with expressions is open, as long as what this returns is kept: at the first pause of each session the language service is made ready
    /// then, before the first expression comes (EXPREAD-026).
    pub fn keep_ready(&mut self, context: &mut Context<'_, Self>) -> ExpressionNeed {
        let need = ExpressionNeed(Rc::clone(&self.need));
        self.make_ready(context);
        need
    }

    /// Finds out what `asked`, the expression `number`, means: from what is kept, or from the language service.
    fn read(&mut self, number: u64, asked: ExpressionToRead, context: &mut Context<'_, Self>) {
        // Until the solution is loaded, the language service takes every name of another file for an error.
        if LanguageKnowledge::lacks_solution(context) || self.late.contains_key(&asked) {
            return self.fall_back(number, ExpressionEnd::NeedsLanguageService, context);
        }
        if let Some(outcome) = self.readings.find(&asked) {
            return self.go_on(number, &outcome, context);
        }
        if let Some(failure) = self.late_failures.get(&asked).cloned() {
            return self.go_on_without(number, failure, context);
        }
        let Some(open) = self.open.get_mut(&number) else { return };
        let Some(reader) = open.reader.clone() else { return };
        // The user's own expression makes the language service ready.
        self.first_reading.get_or_insert((open.call.start, None));
        open.reading = Some(context.spawn(async move |service, task_context| read_in_time(service, number, asked, reader, task_context).await));
    }

    /// Takes `answered`, which the language service said of `asked`, the expression `number`, when its knowledge had changed `change_count` times. Returns what
    /// to ask in its place when the text has changed meanwhile, at the place where the statement is by then.
    fn take_reading(
        &mut self,
        number: u64,
        asked: ExpressionToRead,
        change_count: u64,
        answered: Result<ReadExpressionOutcome, LanguageServiceError>,
        context: &mut Context<'_, Self>,
    ) -> Option<ExpressionToRead> {
        let open = self.open.get(&number)?;
        let reader = open.reader.as_ref()?;
        if reader.document_version(&asked.path) != asked.version {
            // When the pause is over, the expression has ended with it.
            let again = self.statement_now(open.call, context).ok()??.into_question(reader.as_ref(), &open.request);
            return again.map_err(|end| self.fall_back(number, end, context)).ok();
        }
        match self.kept_reading(asked, change_count, answered, context) {
            Ok(outcome) => self.go_on(number, &outcome, context),
            Err(failure) => self.go_on_without(number, failure, context),
        }
        None
    }

    /// Goes on with the expression `number`, for which the language service has given no reading: tells the `failure` when there is one to tell.
    fn go_on_without(&mut self, number: u64, failure: Option<ExpressionFailure>, context: &mut Context<'_, Self>) {
        match failure {
            Some(told) => self.end(number, ExpressionEnd::Failed(told), context),
            None => self.fall_back(number, ExpressionEnd::NeedsLanguageService, context),
        }
    }

    /// Returns what the language service `answered` to `asked`, and keeps it unless its knowledge has changed since `change_count`.
    ///
    /// # Errors
    ///
    /// Returns what to tell the user in place of an answer that cannot be used, or `None` when the language service has nothing to say of the expression.
    fn kept_reading(
        &mut self,
        asked: ExpressionToRead,
        change_count: u64,
        answered: Result<ReadExpressionOutcome, LanguageServiceError>,
        context: &App,
    ) -> Result<Arc<ReadExpressionOutcome>, Option<ExpressionFailure>> {
        let outcome = match answered {
            Ok(ReadExpressionOutcome::UnknownPlace {} | ReadExpressionOutcome::Cancelled {}) | Err(LanguageServiceError::Outdated) => return Err(None),
            Err(LanguageServiceError::Unavailable { reason }) => {
                tracing::warn!(reason, "an expression is evaluated without the language service");
                return Err(None);
            }
            Ok(ReadExpressionOutcome::Failed { message }) | Err(LanguageServiceError::Failed { message }) => {
                return Err(Some(ExpressionFailure::Refused { words: in_one_line(&message) }));
            }
            Ok(outcome) => outcome,
        };
        if let Err(error) = outcome.check_plan() {
            tracing::warn!(%error, "the language service made a plan that is not carried out");
            return Err(Some(ExpressionFailure::NotEvaluable));
        }
        let outcome = Arc::new(outcome);
        if LanguageKnowledge::change_count(context) == change_count {
            self.readings.keep(asked, Arc::clone(&outcome));
        }
        Ok(outcome)
    }

    /// Goes on with the expression `number`, for which the language service has said `outcome`.
    fn go_on(&mut self, number: u64, outcome: &ReadExpressionOutcome, context: &mut Context<'_, Self>) {
        let Some(open) = self.open.get_mut(&number) else { return };
        let (facts, construct, plan) = match outcome {
            ReadExpressionOutcome::Readable { symbol, type_name, has_effects, can_be_set, plan } => {
                ((*symbol, type_name, *has_effects, *can_be_set), None, Some(plan))
            }
            ReadExpressionOutcome::NotEvaluable { symbol, type_name, has_effects, can_be_set, construct } => {
                ((*symbol, type_name, *has_effects, *can_be_set), Some(*construct), None)
            }
            ReadExpressionOutcome::Wrong { message, code, start, end, is_in_value } => {
                let text = if *is_in_value { open.request.value.as_deref().unwrap_or_default() } else { &open.request.expression };
                let end = ExpressionEnd::Wrong { message: message.clone(), code: code.clone(), range: range_in(text, *start, *end), is_in_value: *is_in_value };
                return self.end(number, end, context);
            }
            // These never come here, because there is nothing to go on with.
            ReadExpressionOutcome::UnknownPlace {} | ReadExpressionOutcome::Cancelled {} | ReadExpressionOutcome::Failed { .. } => return,
        };
        let (symbol, type_name, has_effects, can_be_set) = facts;
        // What is told of an assignment is what it is itself, not what its target is.
        if !open.has_set {
            open.facts = Some(ExpressionFacts { symbol, type_name: type_name.clone(), has_effects, can_be_set });
        }
        if open.request.effects == EffectsRule::OnlyRead {
            return self.end(number, ExpressionEnd::OnlyRead, context);
        }
        let is_skipped = has_effects && open.request.value.is_none() && open.request.effects == EffectsRule::Skip;
        match plan {
            Some(_) if is_skipped => self.end(number, ExpressionEnd::SkippedForEffects, context),
            Some(plan) => self.run(number, plan.clone(), context),
            None => self.end(number, ExpressionEnd::NotEvaluable(construct.unwrap_or(ExpressionConstruct::Other)), context),
        }
    }

    /// Has the debugger evaluate the expression `number` as it was typed, provided that its syntax allows it, and ends it with `otherwise` if not
    /// (EXPREAD-004). A value is never set that way: the debugger would convert it in its own manner. Nor does it say anything of an expression that is only
    /// to be read.
    fn fall_back(&mut self, number: u64, otherwise: ExpressionEnd, context: &mut Context<'_, Self>) {
        let Some(open) = self.open.get(&number) else { return };
        let reader = open.reader.as_ref().filter(|_| open.request.value.is_none() && open.request.effects != EffectsRule::OnlyRead);
        let syntax = reader.map_or(PlainSyntax::Other, |reader| reader.plain_syntax(&open.request.expression));
        if syntax == PlainSyntax::Other {
            return self.end(number, otherwise, context);
        }
        let parts = vec![EvaluationPart::Text(open.request.expression.clone())];
        self.run(number, EvaluationStep::Ask { parts, may_be_exception: syntax == PlainSyntax::Name }, context);
    }

    /// Goes on without the language service, which has not said in time what `asked`, the expression `number`, means. Its answer is still waited for.
    fn give_up_reading(&mut self, number: u64, asked: ExpressionToRead, context: &mut Context<'_, Self>) {
        if let Some(reading) = self.open.get_mut(&number).and_then(|open| open.reading.take()) {
            self.late.insert(asked, reading);
        }
        self.fall_back(number, ExpressionEnd::NeedsLanguageService, context);
    }

    /// Takes `answered`, which the language service said too late of `asked`, and tells the subscribers that there is something to read again, also when it is
    /// why the expression cannot be read (EXPREAD-004).
    fn take_late_reading(
        &mut self,
        asked: &ExpressionToRead,
        change_count: u64,
        answered: Result<ReadExpressionOutcome, LanguageServiceError>,
        context: &mut Context<'_, Self>,
    ) {
        self.late.remove(asked);
        if let Err(failure) = self.kept_reading(asked.clone(), change_count, answered, context) {
            self.late_failures.insert(asked.clone(), failure);
        }
        context.emit(ReadingsOutdated);
    }

    /// Has the debugger carry out `plan` for the expression `number`.
    fn run(&mut self, number: u64, plan: EvaluationStep, context: &mut Context<'_, Self>) {
        let Some(open) = self.open.get_mut(&number) else { return };
        open.reading = None;
        let (call, origin) = (open.call, open.request.origin);
        if let Err(reason) = AgentPermissions::check_going_on_for(context, origin, &[&RUN_PROGRAMS]) {
            return self.end(number, ExpressionEnd::Forbidden { reason }, context);
        }
        let taken = self.debug.update(context, |debug, debug_context| debug.evaluate_plan(call, number, plan, debug_context));
        if taken.is_err() {
            let end = self.end_of_pause(call, context).unwrap_or(ExpressionEnd::RanOn);
            self.end(number, end, context);
        }
    }

    /// Takes what came of a plan.
    fn take_answer(&mut self, finished: &FinishedPlan, context: &mut Context<'_, Self>) {
        if finished.answer == PlanAnswer::NoValue && self.read_target(finished.number, context) {
            return;
        }
        let end = match finished.answer.clone() {
            PlanAnswer::Value(value) => ExpressionEnd::Value(value),
            PlanAnswer::NoValue => ExpressionEnd::NoValue,
            PlanAnswer::Failed(failure) => ExpressionEnd::Failed(failure),
            PlanAnswer::Withdrawn => ExpressionEnd::Withdrawn,
            PlanAnswer::RanOn => ExpressionEnd::RanOn,
            PlanAnswer::SessionEnded => ExpressionEnd::SessionEnded,
        };
        self.end(finished.number, end, context);
    }

    /// Has the target of the expression `number` read, which was an assignment that told no value, and returns whether it is. Nothing that has effects runs for
    /// it, and what was set is not set again (EXPREAD-022). An agent needs its permission for this too (MCPOPTIONS-041).
    fn read_target(&mut self, number: u64, context: &mut Context<'_, Self>) -> bool {
        let Some(open) = self.open.get(&number).filter(|open| !open.has_set && open.request.value.is_none()) else { return false };
        let Some(reader) = open.reader.clone() else { return false };
        let Some(expression) = reader.assigned_target(&open.request.expression) else { return false };
        let request = ExpressionRequest { expression, value: None, effects: EffectsRule::Skip, origin: open.request.origin };
        let Ok(Some(statement)) = self.statement_now(open.call, context) else { return false };
        let asked = statement.into_question(reader.as_ref(), &request);
        if let Some(changed) = self.open.get_mut(&number) {
            changed.request = request;
            changed.has_set = true;
        }
        match asked {
            Ok(asked_now) => self.read(number, asked_now, context),
            Err(end) => self.fall_back(number, end, context),
        }
        true
    }

    /// Ends the expression `number` with `end`, unless it has ended already.
    fn end(&mut self, number: u64, end: ExpressionEnd, context: &mut Context<'_, Self>) {
        let Some(open) = self.open.remove(&number) else { return };
        let end = match (end, open.refusal) {
            // It has run, whatever keeps what it has set from being read.
            (other, _) if open.has_set && !matches!(other, ExpressionEnd::Value(_) | ExpressionEnd::RanOn | ExpressionEnd::SessionEnded) => {
                ExpressionEnd::NoValue
            }
            (ExpressionEnd::Withdrawn, Some(reason)) => ExpressionEnd::Forbidden { reason },
            (other, _) => other,
        };
        let can_have_changed = open.request.value.is_some() || open.facts.as_ref().is_some_and(|facts| facts.has_effects);
        let is_outdated = can_have_changed && end.has_run();
        context.emit(EvaluatedExpression { number, facts: open.facts, end });
        if is_outdated {
            self.debug.update(context, |_, debug_context| debug_context.emit(DebuggedVariables::Outdated));
        }
    }

    /// Takes back from the debugger what agents asked for and may not have run any more, as far as it still waits there behind something else
    /// (MCPOPTIONS-041). What the language still reads is checked when it is to run.
    fn follow_permissions(&mut self, context: &mut Context<'_, Self>) {
        let mut refused = Vec::new();
        for (number, open) in self.open.iter_mut().filter(|(_, open)| open.reading.is_none()) {
            if let Err(reason) = AgentPermissions::check_going_on_for(context, open.request.origin, &[&RUN_PROGRAMS]) {
                open.refusal = Some(reason);
                refused.push(*number);
            }
        }
        refused.sort_unstable();
        for number in refused {
            self.withdraw(number, context);
        }
    }

    /// Takes the text of each document that was opened or read since the program paused.
    fn follow_documents(&mut self, context: &mut Context<'_, Self>) {
        if self.places.follow(self.debug.read(context), context) {
            self.late_failures.clear();
        }
    }

    /// Ends what belongs to a pause that is over, and gets ready at the first pause of a session.
    fn follow_pause(&mut self, context: &mut Context<'_, Self>) {
        self.follow_documents(context);
        let mut ended: Vec<(u64, ExpressionEnd)> =
            self.open.iter().filter_map(|(number, open)| Some((*number, self.end_of_pause(open.call, context)?))).collect();
        ended.sort_unstable_by_key(|(number, _)| *number);
        for (number, end) in ended {
            self.end(number, end, context);
        }
        self.make_ready(context);
    }

    /// Returns how an expression in `call` ends because the pause is over, or `None` while it lasts.
    fn end_of_pause(&self, call: PausedCall, app: &App) -> Option<ExpressionEnd> {
        let debug = self.debug.read(app);
        debug.check_pause(call).err()?;
        Some(if debug.session_number() == Some(call.start) { ExpressionEnd::RanOn } else { ExpressionEnd::SessionEnded })
    }

    /// Forgets what the language said when it is of another session than that of the start `start` (EXPREAD-005).
    fn enter_session(&mut self, start: u64) {
        if self.session.replace(start) != Some(start) {
            self.readings.clear();
            self.late.clear();
            self.late_failures.clear();
            self.first_reading = None;
        }
    }

    /// Has the language service read something at the first pause of a session, when somebody will need it (EXPREAD-026).
    fn make_ready(&mut self, context: &mut Context<'_, Self>) {
        if Rc::strong_count(&self.need) < 2 || LanguageKnowledge::lacks_solution(context) {
            return;
        }
        let current = self.debug.read(context).current_call().ok();
        let Some((call, statement)) = current.and_then(|call| Some((call, self.statement_now(call, context).ok().flatten()?))) else { return };
        self.enter_session(call.start);
        if self.first_reading.is_some() {
            return;
        }
        let Some(reader) = ExpressionReaders::reader_for(context, &statement.path) else { return };
        let request =
            ExpressionRequest { expression: FIRST_EXPRESSION.to_owned(), value: None, effects: EffectsRule::OnlyRead, origin: CommandOrigin::Rustide };
        let Ok(asked) = statement.into_question(reader.as_ref(), &request) else { return };
        let reading = reader.read(asked);
        let waiting = context.background_spawn(async move {
            if let Err(error) = reading.await {
                tracing::debug!(%error, "the language service was not made ready for expressions");
            }
        });
        self.first_reading = Some((call.start, Some(waiting)));
    }

    /// Forgets what the language said when its knowledge has changed, and tells the subscribers so.
    fn follow_knowledge(&mut self, context: &mut Context<'_, Self>) {
        let (change_count, lacks_solution) = knowledge_of(context);
        let (known_count, lacked_solution) = mem::replace(&mut self.knowledge, (change_count, lacks_solution));
        if change_count != known_count {
            self.readings.clear();
            self.late.clear();
            self.late_failures.clear();
        }
        if change_count != known_count || (lacked_solution && !lacks_solution) {
            context.emit(ReadingsOutdated);
        }
        self.make_ready(context);
    }
}

impl fmt::Debug for ExpressionService {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("ExpressionService").field("open", &self.open).field("session", &self.session).finish_non_exhaustive()
    }
}

/// Where the statement of a call is for the language service.
#[derive(Debug)]
struct StatementNow {
    /// The path of the file, as the debugger writes it.
    path: PathBuf,
    /// The line and the column in the text that the file has now, both counted from zero; `None` when nothing is left of the statement.
    place: Option<(u32, u32)>,
}

impl StatementNow {
    /// Returns what to ask `reader` for `request`.
    ///
    /// # Errors
    ///
    /// Returns how the expression ends that cannot do without the language service, because there is no place to read it at. It is not read at another one
    /// (EXPREAD-027).
    fn into_question(self, reader: &dyn ExpressionReader, request: &ExpressionRequest) -> Result<ExpressionToRead, ExpressionEnd> {
        let gone = || ExpressionEnd::Failed(ExpressionFailure::Refused { words: STATEMENT_DELETED.to_owned() });
        let (line, column) = self.place.ok_or_else(gone)?;
        let version = reader.document_version(&self.path);
        Ok(ExpressionToRead { path: self.path, version, line, column, expression: request.expression.clone(), value: request.value.clone() })
    }
}

/// Has `reader` read `asked` for the expression `number` of `service`, again when the text has changed meanwhile. When that takes too long, the service goes on
/// without it, and gets the answer all the same once it is there.
async fn read_in_time(
    service: WeakEntity<ExpressionService>,
    number: u64,
    mut asked: ExpressionToRead,
    reader: Arc<dyn ExpressionReader>,
    task_context: &mut AsyncApp,
) {
    let mut limit = task_context.background_executor().timer(READING_LIMIT);
    loop {
        let change_count = task_context.update(|app| LanguageKnowledge::change_count(app));
        let mut reading = reader.read(asked.clone());
        let in_time = poll_fn(|polled| match reading.as_mut().poll(polled) {
            Poll::Ready(answered) => Poll::Ready(Some(answered)),
            Poll::Pending => Pin::new(&mut limit).poll(polled).map(|()| None),
        })
        .await;
        let Some(answered) = in_time else {
            let given_up = asked.clone();
            if service.update(task_context, |this, context| this.give_up_reading(number, given_up, context)).is_err() {
                return;
            }
            let answered = reading.await;
            let taking = service.update(task_context, |this, context| this.take_late_reading(&asked, change_count, answered, context));
            if taking.is_err() {
                tracing::debug!("an expression was read after Rustide had let go of the service for them");
            }
            return;
        };
        match service.update(task_context, |this, context| this.take_reading(number, asked, change_count, answered, context)) {
            Ok(Some(again)) => asked = again,
            Ok(None) | Err(_) => return,
        }
    }
}

/// Returns how often the knowledge of the language services has changed, and whether they lack the solution.
fn knowledge_of(app: &App) -> (u64, bool) {
    (LanguageKnowledge::change_count(app), LanguageKnowledge::lacks_solution(app))
}

/// Returns the range from `start` to `end` of `text` in byte offsets, cut to the text.
fn range_in(text: &str, start: Utf16Offset, end: Utf16Offset) -> Range<ByteOffset> {
    let snapshot = TextBuffer::new(text).snapshot();
    let offset_of = |offset: Utf16Offset| snapshot.offset_of_utf16(usize::try_from(offset.get()).unwrap_or(usize::MAX)).min(snapshot.length());
    let start = offset_of(start);
    start..offset_of(end).max(start)
}
