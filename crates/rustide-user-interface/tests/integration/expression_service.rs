//! Integration tests for [`ExpressionService`] (specs/debugger/reading-expressions.md) with a made-up language and a made-up debugger.

use std::{cell::RefCell, rc::Rc, sync::Arc, time::Duration};

use gpui::{Entity, Subscription};
use rustide_commands::CommandOrigin;
use rustide_debug_adapter::{AdapterRequest, fixtures::FakeDebuggedProgram};
use rustide_host_protocol::{EvaluationPart, EvaluationStep, ExpressionConstruct, ExpressionSymbol, ReadExpressionOutcome, Utf16Offset};
use rustide_language::LanguageServiceError;
use rustide_user_interface::{
    DebugServiceError, DebuggedVariables, EffectsRule, EvaluatedExpression, ExpressionEnd, ExpressionReaders, ExpressionRequest, ExpressionService,
    LanguageKnowledge, PausedCall, PlainSyntax, RUN_PROGRAMS, ReadingsOutdated,
    fixtures::{FakeExpressionReader, switch_agent_permissions_off, switch_agent_permissions_on, switch_mcp},
};
use rustide_workspace::ExpressionFailure;
use serde_json::json;

use crate::debug_service::DebuggedShell;

/// Longer than the language service may take.
const TOO_LONG: Duration = Duration::from_secs(3);

/// What the service and the debug service have told.
#[derive(Debug, Clone, PartialEq)]
enum Told {
    /// An expression has ended.
    Ended(EvaluatedExpression),
    /// What was read before is to be read again.
    ReadingsOutdated,
    /// The variables have changed.
    VariablesOutdated,
}

/// The shell with a debugged program, a language that reads its expressions, and the service.
struct ExpressionShell {
    /// The shell with the debugger.
    debugged: DebuggedShell,
    /// The language.
    reader: FakeExpressionReader,
    /// The service.
    service: Entity<ExpressionService>,
    /// What was told, in order.
    told: Rc<RefCell<Vec<Told>>>,
    /// What keeps the test told.
    _subscriptions: [Subscription; 3],
}

impl ExpressionShell {
    /// Sets up the shell. Its programs pause in the sixth column of the fifth line of `Cart.cs`.
    fn new() -> Result<Self, String> {
        let debugged = DebuggedShell::new()?;
        let source = json!({"name": "Cart.cs", "path": "Cart.cs"});
        debugged.fake_adapter.set_frames(vec![
            json!({"id": 1, "name": "Add", "line": 5, "column": 6, "source": source}),
            json!({"id": 2, "name": "Main", "line": 0, "column": 0}),
        ]);
        let reader = FakeExpressionReader::default();
        let registered = reader.clone();
        let service = debugged.shell.context.update(|app| {
            ExpressionReaders::register(app, Arc::new(registered));
            ExpressionService::global(app)
        });
        let told: Rc<RefCell<Vec<Told>>> = Rc::default();
        let (ends, readings, variables) = (Rc::clone(&told), Rc::clone(&told), Rc::clone(&told));
        let debug_service = debugged.command(|_, context| context.entity());
        let subscriptions = debugged.shell.context.update(|app| {
            [
                app.subscribe(&service, move |_, ended: &EvaluatedExpression, _| ends.borrow_mut().push(Told::Ended(ended.clone()))),
                app.subscribe(&service, move |_, _: &ReadingsOutdated, _| readings.borrow_mut().push(Told::ReadingsOutdated)),
                app.subscribe(&debug_service, move |_, event: &DebuggedVariables, _| {
                    if matches!(event, DebuggedVariables::Outdated) {
                        variables.borrow_mut().push(Told::VariablesOutdated);
                    }
                }),
            ]
        });
        Ok(Self { debugged, reader, service, told, _subscriptions: subscriptions })
    }

    /// Begins the session of the start `number`, pauses its program, and returns the program with the call that it is in.
    fn pause(&self, number: u64) -> Result<(FakeDebuggedProgram, PausedCall), String> {
        let program = self.debugged.begin_running(number)?;
        program.pause("breakpoint");
        let call = self.wait_for_call()?;
        Ok((program, call))
    }

    /// Waits until the program is paused, and returns the call that it is in.
    fn wait_for_call(&self) -> Result<PausedCall, String> {
        let current = || self.debugged.command(|debug, _| debug.current_call().ok());
        self.debugged.wait_until(|_| current().is_some());
        current().ok_or_else(|| "the program is not paused".to_owned())
    }

    /// Has `request` evaluated in `call`.
    fn request(&self, call: PausedCall, request: ExpressionRequest) -> Result<u64, DebugServiceError> {
        self.debugged.shell.context.update(|app| self.service.update(app, |service, context| service.evaluate(call, request, context)))
    }

    /// Has `expression` evaluated in `call`.
    fn evaluate(&self, call: PausedCall, expression: &str) -> Result<u64, DebugServiceError> {
        self.request(call, wanted(expression))
    }

    /// Has `request` evaluated in `call`, and returns how it has ended.
    fn outcome(&self, call: PausedCall, request: ExpressionRequest) -> Result<EvaluatedExpression, String> {
        self.end_of(self.request(call, request).map_err(|error| error.to_string())?)
    }

    /// Withdraws the expression `number`.
    fn withdraw(&self, number: u64) {
        self.debugged.shell.context.update(|app| self.service.update(app, |service, context| service.withdraw(number, context)));
    }

    /// Returns what was told until now.
    fn told(&self) -> Vec<Told> {
        self.told.borrow().clone()
    }

    /// Waits until the expression `number` has ended, and returns how.
    fn end_of(&self, number: u64) -> Result<EvaluatedExpression, String> {
        let found = || self.told().into_iter().find_map(|told| if let Told::Ended(ended) = told { (ended.number == number).then_some(ended) } else { None });
        self.debugged.wait_until(|_| found().is_some());
        found().ok_or_else(|| format!("the expression {number} has not ended: {:?}", self.told()))
    }

    /// Lets the application do everything that can be done now.
    fn settle(&self) {
        self.debugged.shell.context.run_until_parked();
    }

    /// Lets the time pass that the language service has.
    fn pass_limit(&self) {
        self.settle();
        self.debugged.shell.context.executor().advance_clock(TOO_LONG);
        self.settle();
    }
}

/// Returns the wish to know `expression`, whatever its effects.
fn wanted(expression: &str) -> ExpressionRequest {
    ExpressionRequest { expression: expression.to_owned(), value: None, effects: EffectsRule::Run, origin: CommandOrigin::User }
}

/// Returns the plan that asks for `text`.
fn ask(text: &str) -> EvaluationStep {
    EvaluationStep::Ask { parts: vec![EvaluationPart::Text(text.to_owned())], may_be_exception: false }
}

/// Returns the reading of a calculation that `plan` evaluates, and that has effects when `has_effects` says so.
fn readable(plan: EvaluationStep, has_effects: bool) -> ReadExpressionOutcome {
    ReadExpressionOutcome::Readable { symbol: ExpressionSymbol::Calculation, type_name: Some("int".to_owned()), has_effects, can_be_set: false, plan }
}

/// Returns the text of the value that `end` is.
fn value_of(end: &ExpressionEnd) -> Option<&str> {
    if let ExpressionEnd::Value(value) = end { Some(value.text.as_str()) } else { None }
}

/// Returns the expressions that the debugger was asked for.
fn asked_of(program: &FakeDebuggedProgram) -> Vec<String> {
    let expression_of = |request| if let AdapterRequest::Evaluate { expression, .. } = request { Some(expression) } else { None };
    program.requests().into_iter().filter_map(expression_of).collect()
}

/// Covers EXPREAD-001 and EXPREAD-003: the language reads an expression at the statement of the call, the debugger gets the plan and never the typed text, and
/// the value is told once, with the number that was given and what the language says of the expression.
#[test]
fn evaluate_when_the_language_can_read_it_should_carry_out_its_plan_and_tell_the_value_once() {
    // Arrange
    let shell = ExpressionShell::new().expect("the shell can be set up");
    shell.reader.set_version(Some(7));
    shell.reader.set_answer("depth + 1", Ok(readable(ask("this.depth + 1"), false)));
    shell.debugged.fake_adapter.set_values("this.depth + 1", &["5"]);
    let (program, call) = shell.pause(1).expect("the program is paused");

    // Act
    let number = shell.evaluate(call, "depth + 1").expect("the program is paused");
    let ended = shell.end_of(number).expect("it ends");
    shell.pass_limit();

    // Assert
    let facts = ended.facts.as_ref().map(|facts| (facts.symbol, facts.type_name.as_deref(), facts.has_effects, facts.can_be_set));
    assert_eq!((value_of(&ended.end), facts), (Some("5"), Some((ExpressionSymbol::Calculation, Some("int"), false, false))));
    let asked: Vec<_> = shell.reader.asked().into_iter().map(|asked| (asked.path, asked.version, asked.line, asked.column, asked.expression)).collect();
    assert_eq!(asked, [("Cart.cs".into(), Some(7), 4, 5, "depth + 1".to_owned())]);
    assert_eq!(asked_of(&program), ["this.depth + 1"]);
    assert_eq!(shell.told().len(), 1, "{:?}", shell.told());
}

/// Covers EXPREAD-001: nothing is evaluated without a session, while the program runs, or in the call of an earlier pause, and nothing is told of it.
#[test]
fn evaluate_when_the_call_is_not_of_this_pause_should_be_refused() {
    // Arrange
    let shell = ExpressionShell::new().expect("the shell can be set up");
    let (program, call) = shell.pause(1).expect("the program is paused");
    program.pause("breakpoint");
    assert!(shell.debugged.wait_until(|waiting| waiting.command(|debug, _| debug.current_call().is_ok_and(|current| current != call))));

    // Act
    let in_an_earlier_pause = shell.request(call, wanted("depth"));
    program.exit(0);
    let has_ended = shell.debugged.wait_until(|waiting| waiting.command(|debug, _| debug.current_call()) == Err(DebugServiceError::NoSession));
    let without_a_session = shell.request(call, wanted("depth"));

    // Assert
    assert_eq!((in_an_earlier_pause, has_ended, without_a_session), (Err(DebugServiceError::PauseOver), true, Err(DebugServiceError::NoSession)));
    assert!(shell.told().is_empty() && shell.reader.asked().is_empty());
}

/// Covers EXPREAD-002, EXPREAD-010 and EXPREAD-014: what is wrong, cannot be evaluated, is too long or has a plan beyond the limits says so, and the debugger
/// gets nothing of it, even when its syntax would be plain.
#[test]
fn evaluate_when_there_is_nothing_to_carry_out_should_say_why_and_ask_the_debugger_nothing() {
    // Arrange
    let shell = ExpressionShell::new().expect("the shell can be set up");
    let wrong = |is_in_value| ReadExpressionOutcome::Wrong {
        message: "No such name".to_owned(),
        code: "CS0103".to_owned(),
        start: Utf16Offset::new(1),
        end: Utf16Offset::new(3),
        is_in_value,
    };
    let creation = ExpressionConstruct::Creation;
    let not_evaluable = ReadExpressionOutcome::NotEvaluable {
        symbol: ExpressionSymbol::Calculation,
        type_name: None,
        has_effects: true,
        can_be_set: false,
        construct: creation,
    };
    let too_deep = (0..=EvaluationStep::MAXIMUM_DEPTH).fold(ask("depth"), |plan, _| EvaluationStep::IsNull { step: Box::new(plan) });
    shell.reader.set_answer("ä€b", Ok(wrong(false)));
    shell.reader.set_answer("depth", Ok(wrong(true)));
    shell.reader.set_answer("new()", Ok(not_evaluable));
    shell.reader.set_answer("deep", Ok(readable(too_deep, false)));
    shell.reader.set_answer("broken", Err(LanguageServiceError::Failed { message: "it\nbroke".to_owned() }));
    shell.reader.set_syntax("deep", PlainSyntax::Name);
    shell.reader.set_syntax("broken", PlainSyntax::Name);
    let (program, call) = shell.pause(1).expect("the program is paused");
    let longest = "a".repeat(4_096);
    let requests = [
        wanted("ä€b"),
        ExpressionRequest { value: Some("1ä2".to_owned()), ..wanted("depth") },
        wanted("new()"),
        wanted("deep"),
        wanted("broken"),
        wanted(&format!("{longest}a")),
        ExpressionRequest { value: Some(format!("{longest}a")), ..wanted("depth") },
    ];

    // Act
    let ends = requests.map(|request| shell.outcome(call, request).expect("it ends").end);
    let long = shell.evaluate(call, &longest).expect("the program is paused");
    shell.settle();

    // Assert
    let [in_expression, in_value, cannot, deep, broken, long_expression, long_value] = &ends;
    let place = |end: &ExpressionEnd| {
        if let ExpressionEnd::Wrong { range, is_in_value, .. } = end { Some((range.start.get(), range.end.get(), *is_in_value)) } else { None }
    };
    assert_eq!((place(in_expression), place(in_value)), (Some((2, 6, false)), Some((1, 4, true))));
    assert_eq!((cannot, deep), (&ExpressionEnd::NotEvaluable(creation), &ExpressionEnd::Failed(ExpressionFailure::NotEvaluable)));
    assert_eq!(broken, &ExpressionEnd::Failed(ExpressionFailure::Refused { words: "it broke".to_owned() }));
    assert!([long_expression, long_value].iter().all(|end| matches!(end, ExpressionEnd::Failed(ExpressionFailure::Refused { .. }))), "{ends:?}");
    assert!(shell.reader.asked().iter().any(|asked| asked.expression == longest), "the longest expression {long} is read");
    assert_eq!(asked_of(&program), Vec::<String>::new());
}

/// Covers EXPREAD-003 and VARIABLES-092: an expression ends once when the program runs on or its session ends while the language still reads, and the answer
/// that comes afterwards does nothing.
#[test]
fn evaluate_when_the_pause_is_over_before_the_answer_should_end_once_and_ignore_it() {
    // Arrange
    let shell = ExpressionShell::new().expect("the shell can be set up");
    let (program, call) = shell.pause(1).expect("the program is paused");
    let first = shell.evaluate(call, "depth").expect("the program is paused");
    shell.settle();

    // Act
    program.pause("breakpoint");
    let ran_on = shell.end_of(first).expect("it ends").end;
    let is_wanted = shell.reader.answer_waiting("depth", Ok(readable(ask("depth"), false)));
    let second = shell.evaluate(shell.wait_for_call().expect("the program is paused"), "depth").expect("the program is paused");
    shell.settle();
    program.exit(0);
    let session_ended = shell.end_of(second).expect("it ends").end;
    shell.pass_limit();

    // Assert
    assert_eq!((ran_on, is_wanted, session_ended), (ExpressionEnd::RanOn, false, ExpressionEnd::SessionEnded));
    assert_eq!((shell.told().len(), asked_of(&program)), (2, Vec::new()));
}

/// Covers MCPOPTIONS-041: what an agent asked for is checked once more when its turn comes, after the language has read it and also behind something that the
/// debugger is at. A person's goes on, and so does what has begun.
#[test]
fn evaluate_when_the_permission_of_an_agent_is_gone_at_its_turn_should_not_run() {
    // Arrange
    let shell = ExpressionShell::new().expect("the shell can be set up");
    shell.debugged.shell.context.update(|app| {
        switch_mcp(app, true);
        switch_agent_permissions_on(app, &[RUN_PROGRAMS.name]);
    });
    shell.debugged.fake_adapter.set_values("mine", &["2"]);
    shell.debugged.fake_adapter.hold_next_value("begun", "1");
    let (program, call) = shell.pause(1).expect("the program is paused");
    let [begun, queued, read] = ["begun", "queued", "read"].map(|name| ExpressionRequest { origin: CommandOrigin::Agent(None), ..wanted(name) });
    let answer = |name: &str| shell.reader.answer_waiting(name, Ok(readable(ask(name), false)));

    // Act
    let numbers = [begun, queued, wanted("mine"), read].map(|request| shell.request(call, request).expect("the program is paused"));
    shell.settle();
    for name in ["begun", "queued", "mine"] {
        answer(name);
        shell.settle();
    }
    shell.debugged.wait_until(|_| asked_of(&program) == ["begun"]);
    shell.debugged.shell.context.update(|app| switch_agent_permissions_off(app, &[RUN_PROGRAMS.name]));
    shell.settle();
    answer("read");
    program.answer_late();
    let ends = numbers.map(|number| shell.end_of(number).expect("it ends").end);

    // Assert
    let is_forbidden = |end: &ExpressionEnd| matches!(end, ExpressionEnd::Forbidden { reason } if reason.contains(RUN_PROGRAMS.name));
    let is_value = |end: &ExpressionEnd| matches!(end, ExpressionEnd::Value(_));
    let [begun_end, queued_end, mine_end, read_end] = &ends;
    assert!(is_value(begun_end) && is_value(mine_end), "{ends:?}");
    assert!(is_forbidden(queued_end) && is_forbidden(read_end), "{ends:?}");
    assert_eq!(asked_of(&program), ["begun", "mine"]);
}

/// Covers EXPREAD-010: an answer for a text that has changed meanwhile is not used, and the expression is read once more in the new text.
#[test]
fn evaluate_when_the_text_changes_meanwhile_should_read_again() {
    // Arrange
    let shell = ExpressionShell::new().expect("the shell can be set up");
    shell.reader.set_version(Some(1));
    shell.debugged.fake_adapter.set_values("new depth", &["5"]);
    let (program, call) = shell.pause(1).expect("the program is paused");
    let number = shell.evaluate(call, "depth").expect("the program is paused");
    shell.settle();

    // Act
    shell.reader.set_version(Some(2));
    let is_first_taken = shell.reader.answer_waiting("depth", Ok(readable(ask("old depth"), false)));
    shell.settle();
    let is_second_taken = shell.reader.answer_waiting("depth", Ok(readable(ask("new depth"), false)));
    let ended = shell.end_of(number).expect("it ends");

    // Assert
    assert_eq!((is_first_taken, is_second_taken, value_of(&ended.end)), (true, true, Some("5")));
    assert_eq!(shell.reader.asked().iter().map(|asked| asked.version).collect::<Vec<_>>(), [Some(1), Some(2)]);
    assert_eq!(asked_of(&program), ["new depth"]);
}

/// Covers EXPREAD-004: when the language is silent for too long, a plain expression goes to the debugger as it is. The late answer is kept and told, so that
/// the next one goes by it.
#[test]
fn evaluate_when_the_language_is_silent_should_go_on_without_it_and_use_the_late_answer_later() {
    // Arrange
    let shell = ExpressionShell::new().expect("the shell can be set up");
    shell.reader.set_syntax("depth", PlainSyntax::Name);
    shell.debugged.fake_adapter.set_values("depth", &["4"]);
    shell.debugged.fake_adapter.set_values("this.depth", &["5"]);
    let (program, call) = shell.pause(1).expect("the program is paused");

    // Act
    let first = shell.evaluate(call, "depth").expect("the program is paused");
    shell.settle();
    let before_the_limit = shell.told();
    shell.pass_limit();
    let without = shell.end_of(first).expect("it ends");
    let second = shell.evaluate(call, "depth").expect("the program is paused");
    let still_without = shell.end_of(second).expect("it ends");
    let is_wanted = shell.reader.answer_waiting("depth", Ok(readable(ask("this.depth"), false)));
    shell.settle();
    let told_last = shell.told().pop();
    let with = shell.outcome(call, wanted("depth")).expect("it ends");

    // Assert
    assert_eq!(before_the_limit, []);
    assert_eq!((value_of(&without.end), &without.facts), (Some("4"), &None));
    assert_eq!((value_of(&still_without.end), is_wanted, told_last), (Some("4"), true, Some(Told::ReadingsOutdated)));
    assert_eq!((value_of(&with.end), with.facts.is_some()), (Some("5"), true));
    assert_eq!((shell.reader.asked().len(), asked_of(&program).len()), (1, 3));
}

/// Covers EXPREAD-004: without the language service only what its syntax allows goes to the debugger, and a value is never set.
#[test]
fn evaluate_when_the_language_service_has_stopped_should_only_ask_for_what_is_plain() {
    // Arrange
    let shell = ExpressionShell::new().expect("the shell can be set up");
    let stopped = || Err(LanguageServiceError::Unavailable { reason: "it stopped".to_owned() });
    for (expression, syntax) in [("depth", PlainSyntax::Name), ("depth + 1", PlainSyntax::Compound), ("Add()", PlainSyntax::Other)] {
        shell.reader.set_answer(expression, stopped());
        shell.reader.set_syntax(expression, syntax);
        shell.debugged.fake_adapter.set_values(expression, &["4"]);
    }
    shell.reader.set_answer("unknown", Ok(ReadExpressionOutcome::UnknownPlace {}));
    shell.reader.set_syntax("unknown", PlainSyntax::Name);
    shell.debugged.fake_adapter.set_values("unknown", &["4"]);
    let (program, call) = shell.pause(1).expect("the program is paused");
    let requests =
        [wanted("depth"), wanted("depth + 1"), wanted("unknown"), wanted("Add()"), ExpressionRequest { value: Some("1".to_owned()), ..wanted("depth") }];

    // Act
    let ends = requests.map(|request| shell.outcome(call, request).expect("it ends").end);

    // Assert
    assert_eq!(ends.each_ref().map(value_of), [Some("4"), Some("4"), Some("4"), None, None]);
    assert!(ends[3..].iter().all(|end| *end == ExpressionEnd::NeedsLanguageService), "{ends:?}");
    assert_eq!(asked_of(&program), ["depth", "depth + 1", "unknown"]);
}

/// Covers VARIABLES-115: what the syntax of an expression shows is known without the language service, and in a pause that is over nothing is.
#[test]
fn plain_syntax_when_the_pause_is_over_should_show_nothing() {
    // Arrange
    let shell = ExpressionShell::new().expect("the shell can be set up");
    shell.reader.set_syntax("depth + 1", PlainSyntax::Compound);
    let (program, call) = shell.pause(1).expect("the program is paused");
    let syntax = |expression: &str| shell.debugged.shell.context.update(|app| ExpressionService::global(app).read(app).plain_syntax(call, expression, app));

    // Act
    let in_the_pause = ["depth + 1", "Add()"].map(syntax);
    program.exit(0);
    let has_ended = shell.debugged.wait_until(|waiting| waiting.command(|debug, _| debug.current_call()) == Err(DebugServiceError::NoSession));

    // Assert
    assert_eq!((has_ended, in_the_pause), (true, [PlainSyntax::Compound, PlainSyntax::Other]));
    assert_eq!((shell.reader.asked().len(), syntax("depth + 1")), (0, PlainSyntax::Other));
}

/// Covers EXPREAD-004: a solution that is being loaded is not waited for, and once it is there it is said that everything can be read again.
#[test]
fn evaluate_when_the_solution_is_being_loaded_should_not_ask_the_language() {
    // Arrange
    let shell = ExpressionShell::new().expect("the shell can be set up");
    let set_loading = |is_loading| shell.debugged.shell.context.update(|app| LanguageKnowledge::set_loading(app, is_loading));
    let (_program, call) = shell.pause(1).expect("the program is paused");
    set_loading(true);

    // Act
    let ended = shell.outcome(call, wanted("Add()")).expect("it ends");
    let asked_while_loading = shell.reader.asked().len();
    set_loading(false);
    shell.settle();

    // Assert
    assert_eq!((ended.end, asked_while_loading), (ExpressionEnd::NeedsLanguageService, 0));
    assert_eq!(shell.told().last(), Some(&Told::ReadingsOutdated));
}

/// Covers EXPREAD-005: the same expression at the same statement is read once, until the language knows something else or another session begins.
#[test]
fn evaluate_when_it_was_read_before_should_not_ask_again_until_the_knowledge_or_the_session_is_another() {
    // Arrange
    let shell = ExpressionShell::new().expect("the shell can be set up");
    shell.reader.set_answer("depth", Ok(readable(ask("depth"), false)));
    shell.debugged.fake_adapter.set_values("depth", &["4", "5", "6", "7"]);
    let (program, call) = shell.pause(1).expect("the program is paused");
    let read = |paused| {
        let ended = shell.outcome(paused, wanted("depth")).expect("it ends");
        (value_of(&ended.end).map(str::to_owned), shell.reader.asked().len())
    };

    // Act
    let first = read(call);
    program.pause("breakpoint");
    assert!(shell.debugged.wait_until(|waiting| waiting.command(|debug, _| debug.current_call().is_ok_and(|current| current != call))));
    let at_the_next_pause = read(shell.wait_for_call().expect("the program is paused"));
    shell.debugged.shell.context.update(LanguageKnowledge::mark_changed);
    let after_a_change = read(shell.wait_for_call().expect("the program is paused"));
    program.exit(0);
    assert!(shell.debugged.wait_until(|waiting| waiting.command(|debug, _| debug.current_call()) == Err(DebugServiceError::NoSession)));
    let (_next_program, next_call) = shell.pause(2).expect("the program is paused");
    let in_the_next_session = read(next_call);

    // Assert
    let counts = [first.1, at_the_next_pause.1, after_a_change.1, in_the_next_session.1];
    assert_eq!((counts, first.0.as_deref(), at_the_next_pause.0.as_deref()), ([1, 1, 2, 3], Some("4"), Some("5")));
    assert_eq!(shell.told().iter().filter(|told| **told == Told::ReadingsOutdated).count(), 1);
}

/// Covers VARIABLES-115 and VARIABLES-116: what has effects is only evaluated when that is wanted, and the variables are told to be outdated after it.
#[test]
fn evaluate_when_it_has_effects_should_run_only_when_wanted_and_tell_that_variables_are_outdated() {
    // Arrange
    let shell = ExpressionShell::new().expect("the shell can be set up");
    shell.reader.set_answer("Add()", Ok(readable(ask("this.Add()"), true)));
    shell.debugged.fake_adapter.set_values("this.Add()", &["4"]);
    let (program, call) = shell.pause(1).expect("the program is paused");

    // Act
    let skipped = shell.outcome(call, ExpressionRequest { effects: EffectsRule::Skip, ..wanted("Add()") }).expect("it ends");
    let told_after_skipping = shell.told().len();
    let run = shell.outcome(call, wanted("Add()")).expect("it ends");
    shell.settle();

    // Assert
    assert_eq!((skipped.end, skipped.facts.map(|facts| facts.has_effects)), (ExpressionEnd::SkippedForEffects, Some(true)));
    assert_eq!((told_after_skipping, asked_of(&program).len()), (1, 1));
    assert_eq!(shell.told()[1..], [Told::Ended(run), Told::VariablesOutdated]);
}

/// Covers EXPREAD-013: one that was withdrawn before anything of it ran ends so, the language is told that nobody waits, and one that has ended stays so.
#[test]
fn withdraw_when_nothing_has_run_should_end_the_expression_once() {
    // Arrange
    let shell = ExpressionShell::new().expect("the shell can be set up");
    shell.reader.set_answer("slow", Ok(readable(ask("slow"), false)));
    shell.reader.set_answer("next", Ok(readable(ask("next"), false)));
    shell.debugged.fake_adapter.hold_next_value("slow", "4");
    let (program, call) = shell.pause(1).expect("the program is paused");
    let read = shell.evaluate(call, "depth").expect("the program is paused");
    let slow = shell.evaluate(call, "slow").expect("the program is paused");
    let next = shell.evaluate(call, "next").expect("the program is paused");
    assert!(shell.debugged.wait_until(|_| !asked_of(&program).is_empty()), "the debugger is not asked");
    shell.settle();

    // Act
    for number in [read, slow, next] {
        shell.withdraw(number);
    }
    shell.settle();
    let is_wanted = shell.reader.answer_waiting("depth", Ok(readable(ask("depth"), false)));
    let ends = [read, next].map(|number| shell.end_of(number).expect("it ends").end);
    program.answer_late();
    let running = shell.end_of(slow).expect("it ends");
    shell.withdraw(slow);
    shell.settle();

    // Assert
    assert_eq!((is_wanted, ends), (false, [ExpressionEnd::Withdrawn, ExpressionEnd::Withdrawn]));
    assert_eq!((value_of(&running.end), asked_of(&program).len(), shell.told().len()), (Some("4"), 1, 3));
}

/// Covers EXPREAD-026: the language is made ready at the first pause of each session, once, and only while a window with expressions is open.
#[test]
fn keep_ready_when_a_program_pauses_should_read_something_once_in_each_session() {
    // Arrange
    let shell = ExpressionShell::new().expect("the shell can be set up");
    let keep_ready = || shell.debugged.shell.context.update(|app| shell.service.update(app, ExpressionService::keep_ready));
    let count = || {
        shell.settle();
        shell.reader.asked().len()
    };

    // Act
    let (program, _) = shell.pause(1).expect("the program is paused");
    let without_a_window = count();
    let need = keep_ready();
    let with_a_window = count();
    let second_need = keep_ready();
    program.pause("breakpoint");
    let at_the_next_pause = count();
    program.exit(0);
    assert!(shell.debugged.wait_until(|waiting| waiting.command(|debug, _| debug.current_call()) == Err(DebugServiceError::NoSession)));
    let (next_program, _) = shell.pause(2).expect("the program is paused");
    let in_the_next_session = count();
    drop((need, second_need));
    next_program.exit(0);
    assert!(shell.debugged.wait_until(|waiting| waiting.command(|debug, _| debug.current_call()) == Err(DebugServiceError::NoSession)));
    shell.pause(3).expect("the program is paused");
    let after_the_windows = count();

    // Assert
    assert_eq!([without_a_window, with_a_window, at_the_next_pause, in_the_next_session, after_the_windows], [0, 1, 1, 2, 2]);
    assert_eq!(shell.told(), []);
}

/// Covers EXPREAD-012: an expression that is only to be read tells what it is, and the debugger is asked nothing, whether the language service answers or not.
#[test]
fn evaluate_when_an_expression_is_only_read_should_ask_the_debugger_nothing() {
    // Arrange
    let shell = ExpressionShell::new().expect("the shell can be set up");
    let (program, call) = shell.pause(1).expect("the program pauses");
    let plan = EvaluationStep::Ask { parts: vec![EvaluationPart::Text("Next()".to_owned())], may_be_exception: false };
    let read =
        ReadExpressionOutcome::Readable { symbol: ExpressionSymbol::Method, type_name: Some("int".to_owned()), has_effects: true, can_be_set: true, plan };
    shell.reader.set_answer("Next()", Ok(read));
    shell.reader.set_answer("depth", Err(LanguageServiceError::Unavailable { reason: "gone".to_owned() }));
    shell.reader.set_syntax("depth", PlainSyntax::Name);
    let only_read = |expression: &str| ExpressionRequest { effects: EffectsRule::OnlyRead, ..wanted(expression) };

    // Act
    let known = shell.outcome(call, only_read("Next()")).expect("it ends");
    let unknown = shell.outcome(call, only_read("depth")).expect("it ends");

    // Assert
    assert_eq!((known.end, known.facts.map(|facts| facts.can_be_set)), (ExpressionEnd::OnlyRead, Some(true)));
    assert_eq!((unknown.end, unknown.facts), (ExpressionEnd::NeedsLanguageService, None));
    assert!(!program.requests().iter().any(|request| matches!(request, AdapterRequest::Evaluate { .. })));
}

/// Covers VARIABLES-118: whether something looks settable is up to the language, and is known only in the pause.
#[test]
fn looks_settable_when_the_pause_is_over_should_be_false() {
    // Arrange
    let shell = ExpressionShell::new().expect("the shell can be set up");
    let (program, call) = shell.pause(1).expect("the program pauses");
    shell.reader.set_unsettable("depth + 1");
    let looks = |expression: &str| shell.debugged.shell.context.read(|app| shell.service.read(app).looks_settable(call, expression, app));

    // Act
    let in_the_pause = ["depth", "depth + 1"].map(looks);
    program.report("continued", json!({"threadId": 1, "allThreadsContinued": true}));
    let is_over = shell.debugged.wait_until(|_| !looks("depth"));

    // Assert
    assert_eq!((in_the_pause, is_over), ([true, false], true));
}

/// Covers EXPREAD-022: the debugger sets a property by a call without a result. What was set is read afterwards, the setter runs once, and nothing that can
/// change the program runs to find the value out.
#[test]
fn evaluate_when_an_assignment_tells_no_value_should_read_what_it_has_set_and_set_it_once() {
    // Arrange
    let shell = ExpressionShell::new().expect("the shell can be set up");
    for (typed, setter, target, has_effects) in
        [("box.Width = 5", "box.set_Width(5)", "box.Width", false), ("Take().Width = 5", "Take().set_Width(5)", "Take().Width", true)]
    {
        shell.reader.set_answer(typed, Ok(readable(ask(setter), true)));
        shell.reader.set_answer(target, Ok(readable(ask(target), has_effects)));
        shell.reader.set_target(typed, target);
        shell.debugged.fake_adapter.set_no_value(setter);
        shell.debugged.fake_adapter.set_values(target, &["5"]);
    }
    shell.reader.set_answer("Clear()", Ok(readable(ask("Clear()"), true)));
    shell.debugged.fake_adapter.set_no_value("Clear()");
    let (program, call) = shell.pause(1).expect("the program is paused");

    // Act
    let ends = ["box.Width = 5", "Take().Width = 5", "Clear()"].map(|typed| shell.outcome(call, wanted(typed)).expect("it ends"));
    shell.settle();

    // Assert
    assert_eq!(value_of(&ends[0].end), Some("5"), "{ends:?}");
    assert_eq!([&ends[1].end, &ends[2].end], [&ExpressionEnd::NoValue, &ExpressionEnd::NoValue]);
    assert!(ends.iter().all(|ended| ended.facts.as_ref().is_some_and(|facts| facts.has_effects)), "{ends:?}");
    assert_eq!(asked_of(&program), ["box.set_Width(5)", "box.Width", "Take().set_Width(5)", "Clear()"]);
    assert_eq!(shell.told().iter().filter(|told| **told == Told::VariablesOutdated).count(), 3);
}

/// Covers EXPREAD-022: an assignment that has run ends as one that has, also when nobody wants it any more by the time that its value is to be read.
#[test]
fn withdraw_when_an_assignment_has_run_should_end_it_as_one_that_has() {
    // Arrange
    let shell = ExpressionShell::new().expect("the shell can be set up");
    shell.reader.set_answer("box.Width = 5", Ok(readable(ask("box.set_Width(5)"), true)));
    shell.reader.set_target("box.Width = 5", "box.Width");
    shell.debugged.fake_adapter.set_no_value("box.set_Width(5)");
    let (program, call) = shell.pause(1).expect("the program is paused");
    let number = shell.evaluate(call, "box.Width = 5").expect("the program is paused");
    let is_reading = shell.debugged.wait_until(|_| shell.reader.asked().iter().any(|asked| asked.expression == "box.Width"));

    // Act
    shell.withdraw(number);
    let ended = shell.end_of(number).expect("it ends");
    shell.settle();

    // Assert
    assert_eq!((is_reading, ended.end), (true, ExpressionEnd::NoValue));
    assert_eq!(asked_of(&program), ["box.set_Width(5)"]);
    assert!(shell.told().contains(&Told::VariablesOutdated), "{:?}", shell.told());
}

/// Covers EXPREAD-004: when the language service says too late that it cannot read an expression, the subscribers are told to read again, and get the reason
/// then. The service is not asked a second time, or a row that is always read too late would be asked for without an end.
#[test]
fn evaluate_when_the_language_fails_too_late_should_tell_the_failure_to_whoever_reads_again() {
    // Arrange
    let shell = ExpressionShell::new().expect("the shell can be set up");
    let (_program, call) = shell.pause(1).expect("the program is paused");
    let first = shell.evaluate(call, "Add()").expect("the program is paused");
    shell.pass_limit();
    let without = shell.end_of(first).expect("it ends").end;

    // Act
    let is_wanted = shell.reader.answer_waiting("Add()", Err(LanguageServiceError::Failed { message: "it broke".to_owned() }));
    shell.settle();
    let told_last = shell.told().pop();
    let again = shell.evaluate(call, "Add()").expect("the program is paused");
    shell.settle();
    let with = shell.end_of(again).expect("it ends").end;

    // Assert
    assert_eq!((without, is_wanted, told_last), (ExpressionEnd::NeedsLanguageService, true, Some(Told::ReadingsOutdated)));
    assert_eq!(with, ExpressionEnd::Failed(ExpressionFailure::Refused { words: "it broke".to_owned() }));
    assert_eq!(shell.reader.asked().len(), 1);
}

/// Covers EXPREAD-022 and MCPOPTIONS-041: reading what an assignment of an agent has set runs something in the program once more, so it needs the permission
/// too, both when the language has read it only after the permission was gone and when it waits behind something then. The assignment ends as one that has run.
#[test]
fn evaluate_when_the_permission_of_an_agent_is_gone_after_its_assignment_should_not_read_what_was_set() {
    // Arrange
    let shell = ExpressionShell::new().expect("the shell can be set up");
    shell.debugged.shell.context.update(|app| {
        switch_mcp(app, true);
        switch_agent_permissions_on(app, &[RUN_PROGRAMS.name]);
    });
    for (typed, setter, target) in [("box.Width = 5", "box.set_Width(5)", "box.Width"), ("box.Depth = 6", "box.set_Depth(6)", "box.Depth")] {
        shell.reader.set_answer(typed, Ok(readable(ask(setter), true)));
        shell.reader.set_target(typed, target);
        shell.debugged.fake_adapter.set_no_value(setter);
        shell.debugged.fake_adapter.set_values(target, &["5"]);
    }
    shell.reader.set_answer("begun", Ok(readable(ask("begun"), false)));
    shell.debugged.fake_adapter.hold_next_value("begun", "1");
    let (program, call) = shell.pause(1).expect("the program is paused");
    let is_asked = |target: &str| shell.reader.asked().iter().any(|asked| asked.expression == target);
    let numbers = ["box.Width = 5", "box.Depth = 6"]
        .map(|typed| shell.request(call, ExpressionRequest { origin: CommandOrigin::Agent(None), ..wanted(typed) }).expect("the program is paused"));
    let are_set = shell.debugged.wait_until(|_| is_asked("box.Width") && is_asked("box.Depth"));
    let begun = shell.evaluate(call, "begun").expect("the program is paused");
    shell.debugged.wait_until(|_| asked_of(&program).contains(&"begun".to_owned()));
    shell.reader.answer_waiting("box.Width", Ok(readable(ask("box.Width"), false)));
    shell.settle();

    // Act
    shell.debugged.shell.context.update(|app| switch_agent_permissions_off(app, &[RUN_PROGRAMS.name]));
    shell.settle();
    shell.reader.answer_waiting("box.Depth", Ok(readable(ask("box.Depth"), false)));
    program.answer_late();
    let ends = numbers.map(|number| shell.end_of(number).expect("it ends").end);
    let begun_end = shell.end_of(begun).expect("it ends").end;

    // Assert
    assert_eq!((are_set, value_of(&begun_end)), (true, Some("1")));
    assert_eq!(ends, [ExpressionEnd::NoValue, ExpressionEnd::NoValue]);
    assert_eq!(asked_of(&program), ["box.set_Width(5)", "box.set_Depth(6)", "begun"]);
}
