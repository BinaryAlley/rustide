//! Integration tests for what the settings of breakpoints do in a [`DebugSession`], with a debugger that answers by itself (BREAKPOINT-081 to
//! BREAKPOINT-086).

use std::collections::BTreeMap;

use rustide_debug_adapter::{
    AdapterRequest, BreakpointLine, LaunchRequest, PauseReason, SourceFile,
    fixtures::{FakeDebugAdapter, FakeDebuggedProgram},
};
use rustide_workspace::{
    BreakpointAction, BreakpointBinding, BreakpointExpression, BreakpointId, BreakpointMessage, BreakpointPart, BreakpointSettings, DebugSession,
    DebugSessionEnd, DebugSessionEvent, DebugSessionState, DebugStepKind, ExpressionKind, HitComparison, HitCondition, LineBreakpoint,
};
use serde_json::{Value, json};

use crate::debug_session::DrivenSession;

/// The path of the source file of these tests.
pub(crate) const CART: &str = "shop/Cart.cs";

/// The line of the breakpoint that most tests are about.
pub(crate) const LINE: u32 = 22;

/// Its identifier.
const FIRST: BreakpointId = BreakpointId::new(1);

/// The identifier of the other breakpoint of a test.
const SECOND: BreakpointId = BreakpointId::new(2);

/// A running program whose session has breakpoints.
pub(crate) struct DebuggedCart {
    /// The session.
    pub(crate) driven: DrivenSession,
    /// The program.
    pub(crate) program: FakeDebuggedProgram,
}

impl DebuggedCart {
    /// Starts a program with `breakpoints` in [`CART`] and with the debugger that `prepare` has said more to, and lets it run until the debugger was told
    /// them. The program is in the function `Total` on [`LINE`] whenever it pauses.
    pub(crate) fn start(breakpoints: Vec<LineBreakpoint>, prepare: impl FnOnce(&FakeDebugAdapter)) -> Option<Self> {
        let fake_adapter = FakeDebugAdapter::answering();
        fake_adapter.set_frames(frames_at(LINE));
        prepare(&fake_adapter);
        let client = fake_adapter.client();
        let program = fake_adapter.next_program()?;
        let mut driven = DrivenSession::start(fake_adapter, client, launch());
        let set = driven.session.set_breakpoints(SourceFile { name: "Cart.cs".to_owned(), path: CART.to_owned() }, breakpoints);
        driven.take(set);
        let is_ready = |session: &DebugSession| {
            let is_any_bound = session.breakpoints_of(CART).iter().any(|breakpoint| matches!(breakpoint.binding, BreakpointBinding::Bound { .. }));
            session.state() == &DebugSessionState::Running && is_any_bound
        };
        if !driven.drive_until(is_ready) {
            return None;
        }
        driven.events.clear();
        Some(Self { driven, program })
    }

    /// Lets the program come to its breakpoint on [`LINE`] `count` times, and returns for each time whether it paused. A program that did runs on after it.
    fn pass(&mut self, count: usize) -> Vec<bool> {
        (0..count).map(|_| self.pass_once()).collect()
    }

    /// Lets the program come to its breakpoint on [`LINE`], and returns whether it paused. A program that did runs on after it.
    fn pass_once(&mut self) -> bool {
        let resumed_before = self.resume_count();
        self.program.pause("breakpoint");
        let Self { driven, program } = self;
        driven.drive_until(|session| is_paused(session) || resume_count_of(program) > resumed_before);
        let has_paused = is_paused(&self.driven.session);
        if has_paused {
            let resumed = self.driven.session.resume().map(|step| self.driven.take(step));
            assert_eq!(resumed, Ok(()), "a paused program can be let run on");
            self.driven.drive_until(|session| session.state() == &DebugSessionState::Running);
        }
        has_paused
    }

    /// Lets the program come to its breakpoint on [`LINE`], and brings the session everything up to the moment at which it has asked for the value of the
    /// breakpoint's expression, whose answer it does not have yet. Returns `None` when the debugger says nothing more before.
    fn come_to_the_expression(&mut self) -> Option<()> {
        self.program.pause("breakpoint");
        let events = self.driven.session.adapter_events();
        let place = loop {
            let event = self.driven.fake_adapter.next_event(&events)?;
            let mut step = self.driven.session.handle_event(event);
            if let Some(place) = step.pending.pop() {
                break place;
            }
        };
        let answer = self.driven.fake_adapter.wait_for(place.answer())?;
        let step = self.driven.session.handle_answer(answer);
        self.driven.take(step);
        Some(())
    }

    /// Returns how often the debugger was asked to let the program run on.
    pub(crate) fn resume_count(&self) -> usize {
        resume_count_of(&self.program)
    }

    /// Returns the messages that breakpoints have written, in order.
    fn messages(&self) -> Vec<String> {
        let message = |event: &DebugSessionEvent| if let DebugSessionEvent::BreakpointMessage { text } = event { Some(text.clone()) } else { None };
        self.driven.events.iter().filter_map(message).collect()
    }

    /// Returns which part of a breakpoint could not be evaluated and why, in order.
    fn failures(&self) -> Vec<(BreakpointPart, String)> {
        let failure =
            |event: &DebugSessionEvent| if let DebugSessionEvent::BreakpointFailed { part, reason } = event { Some((*part, reason.clone())) } else { None };
        self.driven.events.iter().filter_map(failure).collect()
    }

    /// Returns what the debugger was told for [`CART`], one time after the other.
    pub(crate) fn told(&self) -> Vec<Vec<BreakpointLine>> {
        let told = |request| if let AdapterRequest::SetBreakpoints { breakpoints, .. } = request { Some(breakpoints) } else { None };
        self.program.requests().into_iter().filter_map(told).collect()
    }
}

/// Returns the program that these tests debug.
pub(crate) fn launch() -> LaunchRequest {
    LaunchRequest {
        program: "Shop.App.dll".to_owned(),
        arguments: Vec::new(),
        working_directory: "shop".to_owned(),
        environment: BTreeMap::new(),
        should_stop_at_entry: false,
        is_limited_to_user_code: true,
        should_step_over_properties: true,
    }
}

/// Returns the frames of a program that is on `line` of the function `Total`, which `Main` has called.
pub(crate) fn frames_at(line: u32) -> Vec<Value> {
    let frame = |id: u32, name: &str, frame_line: u32| {
        let source = json!({ "name": "Cart.cs", "path": CART });
        json!({ "id": id, "name": name, "line": frame_line, "column": 9, "source": source })
    };
    vec![frame(1, "Shop.Cart.Total()", line), frame(2, "Shop.Program.Main()", 9)]
}

/// Returns whether the program of `session` is paused, as far as the session tells.
pub(crate) fn is_paused(session: &DebugSession) -> bool {
    matches!(session.state(), DebugSessionState::Paused { .. })
}

/// Returns how often the debugger of `program` was asked to let it run on.
fn resume_count_of(program: &FakeDebuggedProgram) -> usize {
    program.requests().iter().filter(|request| matches!(request, AdapterRequest::Resume { .. })).count()
}

/// Returns the breakpoint `id` on [`LINE`] with `settings`.
fn breakpoint(id: BreakpointId, settings: BreakpointSettings) -> LineBreakpoint {
    LineBreakpoint { id, line: LINE, settings }
}

/// Returns the settings with the expression `text`, whose value has to be as `kind` says.
fn expression(kind: ExpressionKind, text: &str) -> BreakpointSettings {
    BreakpointSettings { expression: BreakpointExpression::new(kind, text.to_owned()).ok(), ..BreakpointSettings::default() }
}

/// Returns the settings with the message `text`, after which the program goes on as `should_go_on` says.
fn message(text: &str, should_go_on: bool) -> BreakpointSettings {
    let action = BreakpointMessage::new(text.to_owned()).ok().map(|message| BreakpointAction { message, should_go_on });
    BreakpointSettings { action, ..BreakpointSettings::default() }
}

/// Covers BREAKPOINT-081: the debugger itself evaluates the only expression of a line that has to be true, so the program pauses whenever the debugger does,
/// and only these times count.
#[test]
fn set_breakpoints_when_one_expression_has_to_be_true_should_let_the_debugger_evaluate_it() {
    // Arrange
    let mut cart = DebuggedCart::start(vec![breakpoint(FIRST, expression(ExpressionKind::IsTrue, "round == 3"))], |_| {}).expect("the program runs");

    // Act
    let has_paused = cart.pass(2);

    // Assert
    assert_eq!(cart.told(), [[BreakpointLine { line: LINE, condition: Some("round == 3".to_owned()) }]]);
    assert_eq!(has_paused, [true, true]);
    assert_eq!(cart.driven.session.hit_count(FIRST), 2);
    let has_evaluated = cart.program.requests().iter().any(|request| matches!(request, AdapterRequest::Evaluate { .. }));
    assert!(!has_evaluated, "the debugger has evaluated it already");
}

/// Covers BREAKPOINT-081 and BREAKPOINT-082: when two breakpoints of a line have expressions, the program pauses when one of them holds, each counts its own
/// hits, and nothing tells of the times at which it goes on.
#[test]
fn handle_event_when_two_expressions_are_on_a_line_should_pause_when_one_holds_and_tell_nothing_otherwise() {
    // Arrange
    let breakpoints = vec![breakpoint(FIRST, expression(ExpressionKind::IsTrue, "isFull")), breakpoint(SECOND, expression(ExpressionKind::IsTrue, "isPaid"))];
    let mut cart = DebuggedCart::start(breakpoints, |fake_adapter| {
        fake_adapter.set_values("isFull", &["false", "true"]);
        fake_adapter.set_values("isPaid", &["false"]);
    })
    .expect("the program runs");

    // Act
    let first = cart.pass(1);
    let told_of_the_first = cart.driven.events.clone();
    let pauses_after_the_first = cart.driven.session.pause_count();
    let second = cart.pass(1);

    // Assert
    assert_eq!(cart.told(), [[BreakpointLine { line: LINE, condition: None }]]);
    assert_eq!((first, second), (vec![false], vec![true]));
    assert_eq!((told_of_the_first, pauses_after_the_first), (Vec::new(), 0));
    assert_eq!((cart.driven.session.hit_count(FIRST), cart.driven.session.hit_count(SECOND)), (1, 0));
}

/// Covers BREAKPOINT-081: an expression that must have changed holds the first time and then each time that its value is another one.
#[test]
fn handle_event_when_an_expression_must_have_changed_should_pause_at_the_first_and_at_each_other_value() {
    // Arrange
    let mut cart = DebuggedCart::start(vec![breakpoint(FIRST, expression(ExpressionKind::HasChanged, "total"))], |fake_adapter| {
        fake_adapter.set_values("total", &["0", "0", "7", "7", "0"]);
    })
    .expect("the program runs");

    // Act
    let has_paused = cart.pass(5);

    // Assert
    assert_eq!(has_paused, [true, false, true, false, true]);
    assert_eq!(cart.driven.session.hit_count(FIRST), 3);
}

/// Covers BREAKPOINT-081: each kind of condition on the hits, alone and with an expression, which decides what a hit is.
#[test]
fn handle_event_when_the_hits_are_counted_should_pause_at_the_hits_of_the_condition() {
    // Arrange
    let hits = |comparison, settings| BreakpointSettings { hit_condition: HitCondition::new(comparison, 2).ok(), ..settings };
    let changed = || expression(ExpressionKind::HasChanged, "total");
    let cases = [
        (hits(HitComparison::Equal, BreakpointSettings::default()), [false, true, false, false, false], 5),
        (hits(HitComparison::MultipleOf, BreakpointSettings::default()), [false, true, false, true, false], 5),
        (hits(HitComparison::AtLeast, BreakpointSettings::default()), [false, true, true, true, true], 5),
        (hits(HitComparison::Equal, changed()), [false, false, true, false, false], 3),
    ];

    for (settings, expected, count) in cases {
        let mut cart = DebuggedCart::start(vec![breakpoint(FIRST, settings.clone())], |fake_adapter| {
            fake_adapter.set_values("total", &["0", "0", "7", "7", "0"]);
        })
        .expect("the program runs");

        // Act
        let has_paused = cart.pass(5);

        // Assert
        assert_eq!(has_paused, expected, "settings: {settings:?}");
        assert_eq!(cart.driven.session.hit_count(FIRST), count, "settings: {settings:?}");
    }
}

/// Covers BREAKPOINT-034, BREAKPOINT-081 and BREAKPOINT-084: a message is written with its values and names in one line, and the program goes on or pauses.
#[test]
fn handle_event_when_a_breakpoint_has_a_message_should_write_it_and_go_on_as_it_says() {
    // Arrange
    let cases = [
        ("round {round} of {{3}}", true, "round 1 of {3}"),
        ("$FUNCTION from $CALLER", false, "Shop.Cart.Total() from Shop.Program.Main()"),
        ("$CALLSTACK", true, "Shop.Cart.Total() < Shop.Program.Main()"),
        ("$TID ($TNAME) in $PID ($PNAME)", true, "1 (Main Thread) in 4242 (Shop.App.dll)"),
        ("name {name}", true, "name \"a b\""),
    ];

    for (text, should_go_on, expected) in cases {
        let mut cart = DebuggedCart::start(vec![breakpoint(FIRST, message(text, should_go_on))], |fake_adapter| {
            fake_adapter.set_values("round", &["1"]);
            fake_adapter.set_values("name", &["\"a\nb\""]);
        })
        .expect("the program runs");

        // Act
        let has_paused = cart.pass(1);

        // Assert
        assert_eq!(has_paused, [!should_go_on], "message: {text}");
        assert_eq!(cart.messages(), [expected], "message: {text}");
    }
}

/// Covers BREAKPOINT-082: a breakpoint without settings pauses the program at a place where another one goes on, and both do what they do.
#[test]
fn handle_event_when_a_plain_breakpoint_is_at_the_same_place_should_pause() {
    // Arrange
    let breakpoints = vec![breakpoint(FIRST, message("here", true)), breakpoint(SECOND, BreakpointSettings::default())];
    let mut cart = DebuggedCart::start(breakpoints, |_| {}).expect("the program runs");

    // Act
    let has_paused = cart.pass(1);

    // Assert
    assert_eq!((has_paused, cart.messages()), (vec![true], vec!["here".to_owned()]));
    assert_eq!((cart.driven.session.hit_count(FIRST), cart.driven.session.hit_count(SECOND)), (1, 1));
}

/// Covers BREAKPOINT-085: a breakpoint that is disabled once hit takes effect one time, and again after it was switched on anew.
#[test]
fn handle_event_when_a_breakpoint_is_disabled_once_hit_should_pause_once_until_it_is_set_again() {
    // Arrange
    let once = BreakpointSettings { is_disabled_once_hit: true, ..BreakpointSettings::default() };
    let mut cart = DebuggedCart::start(vec![breakpoint(FIRST, once.clone())], |_| {}).expect("the program runs");
    let source = || SourceFile { name: "Cart.cs".to_owned(), path: CART.to_owned() };

    // Act
    let has_paused = cart.pass(2);
    let is_spent = cart.driven.session.is_spent(FIRST);
    for breakpoints in [Vec::new(), vec![breakpoint(FIRST, once)]] {
        let set = cart.driven.session.set_breakpoints(source(), breakpoints);
        cart.driven.take(set);
    }
    let is_spent_after = cart.driven.session.is_spent(FIRST);
    let has_paused_again = cart.pass(1);

    // Assert
    assert_eq!((has_paused, is_spent), (vec![true, false], true));
    assert_eq!((is_spent_after, has_paused_again), (false, vec![true]));
}

/// Covers BREAKPOINT-070, BREAKPOINT-081 and BREAKPOINT-085: only the breakpoints that were hit are told with their count, and only those that are to be
/// switched off for it as spent.
#[test]
fn hit_counts_and_spent_breakpoints_when_some_were_hit_should_tell_only_those() {
    // Arrange
    let once = BreakpointSettings { is_disabled_once_hit: true, ..BreakpointSettings::default() };
    let breakpoints = vec![breakpoint(FIRST, once), breakpoint(SECOND, BreakpointSettings::default())];
    let mut cart = DebuggedCart::start(breakpoints, |_| {}).expect("the program runs");
    let before = (cart.driven.session.hit_counts().count(), cart.driven.session.spent_breakpoints().count());

    // Act
    let has_paused = cart.pass(2);

    // Assert
    assert_eq!((before, has_paused), ((0, 0), vec![true, true]));
    assert_eq!(cart.driven.session.hit_counts().collect::<Vec<_>>(), [(FIRST, 1), (SECOND, 2)]);
    assert_eq!(cart.driven.session.spent_breakpoints().collect::<Vec<_>>(), [FIRST]);
}

/// Covers BREAKPOINT-086: the debugger learns of a breakpoint that waits only once the other one has taken effect, and before the program runs on.
#[test]
fn handle_event_when_a_breakpoint_waits_for_another_should_tell_it_once_the_other_has_taken_effect() {
    // Arrange
    let waiting = LineBreakpoint { id: SECOND, line: 30, settings: BreakpointSettings { waits_for: Some(FIRST), ..BreakpointSettings::default() } };
    let mut second_hit = message("released", true);
    second_hit.hit_condition = HitCondition::new(HitComparison::Equal, 2).ok();
    let mut cart = DebuggedCart::start(vec![breakpoint(FIRST, second_hit), waiting], |_| {}).expect("the program runs");
    let binding = |debugged: &DebuggedCart| debugged.driven.session.breakpoints_of(CART).get(1).map(|breakpoint| breakpoint.binding.clone());

    // Act
    let before = (cart.told(), binding(&cart));
    let has_paused = cart.pass(1);
    let after_one = cart.told().len();
    let has_paused_again = cart.pass(1);
    cart.driven.drive_until(|session| session.breakpoints_of(CART).iter().all(|breakpoint| breakpoint.binding != BreakpointBinding::Unknown));

    // Assert
    let line = |line: u32| BreakpointLine { line, condition: None };
    assert_eq!(before, (vec![vec![line(LINE)]], Some(BreakpointBinding::Unknown)));
    assert_eq!((has_paused, after_one, has_paused_again), (vec![false], 1, vec![false]));
    assert_eq!(cart.told(), [vec![line(LINE)], vec![line(LINE), line(30)]]);
    assert_eq!(binding(&cart), Some(BreakpointBinding::Bound { line: 30 }));
    let requests = cart.program.requests();
    let last_told = requests.iter().rposition(|request| matches!(request, AdapterRequest::SetBreakpoints { .. }));
    let last_resumed = requests.iter().rposition(|request| matches!(request, AdapterRequest::Resume { .. }));
    assert!(last_told < last_resumed, "requests: {requests:?}");
}

/// Covers BREAKPOINT-035 and BREAKPOINT-083: what the session cannot evaluate pauses the program, and the session tells which part it was and why.
#[test]
fn handle_event_when_something_cannot_be_evaluated_should_pause_and_say_why() {
    // Arrange
    let cases = [
        (expression(ExpressionKind::HasChanged, "missing"), BreakpointPart::Condition, "has no value here"),
        (message("{missing}", true), BreakpointPart::Message, "has no value here"),
    ];

    for (settings, part, expected) in cases {
        let mut cart = DebuggedCart::start(vec![breakpoint(FIRST, settings)], |_| {}).expect("the program runs");

        // Act
        let has_paused = cart.pass(1);

        // Assert
        assert_eq!(has_paused, [true], "part: {part:?}");
        let failures = cart.failures();
        assert!(matches!(failures.as_slice(), [(failed, reason)] if *failed == part && reason.contains(expected)), "failures: {failures:?}");
        assert_eq!(cart.messages(), Vec::<String>::new());
    }
}

/// Covers BREAKPOINT-083: an expression that has to be true and is neither true nor false cannot decide anything.
#[test]
fn handle_event_when_a_condition_is_neither_true_nor_false_should_pause_and_say_so() {
    // Arrange
    let breakpoints = vec![breakpoint(FIRST, expression(ExpressionKind::IsTrue, "round")), breakpoint(SECOND, message("later", true))];
    let mut cart = DebuggedCart::start(breakpoints, |fake_adapter| fake_adapter.set_values("round", &["3"])).expect("the program runs");

    // Act
    let has_paused = cart.pass(1);

    // Assert
    let failures = cart.failures();
    assert_eq!(has_paused, [true]);
    assert!(matches!(failures.as_slice(), [(BreakpointPart::Condition, reason)] if reason.contains("neither true nor false")), "failures: {failures:?}");
}

/// Covers BREAKPOINT-083: a condition that the debugger itself could not evaluate, which it says of the breakpoint before the program pauses there.
#[test]
fn handle_event_when_the_debugger_could_not_evaluate_a_condition_should_pause_and_say_why() {
    // Arrange
    let mut cart = DebuggedCart::start(vec![breakpoint(FIRST, expression(ExpressionKind::IsTrue, "missing == 1"))], |_| {}).expect("the program runs");
    let source = json!({ "name": "Cart.cs", "path": CART });
    let said = json!({ "id": 1, "line": LINE, "endLine": LINE, "verified": true, "source": source, "message": "The condition failed: no such name." });

    // Act
    cart.program.report("breakpoint", json!({ "reason": "changed", "breakpoint": said }));
    let has_paused = cart.pass(1);
    let failures = cart.failures();
    let has_paused_again = cart.pass(1);

    // Assert
    assert_eq!((has_paused, has_paused_again), (vec![true], vec![true]));
    assert_eq!(failures, [(BreakpointPart::Condition, "The condition failed: no such name.".to_owned())]);
    assert_eq!(cart.failures().len(), 1, "the second time the debugger did not say that it failed");
    assert_eq!(cart.driven.session.hit_count(FIRST), 1);
}

/// Covers BREAKPOINT-082: Break All while the session decides pauses the program where it is, and Stop ends the session.
#[test]
fn pause_and_stop_when_the_session_decides_should_do_what_they_do() {
    // Arrange
    let start = || {
        let mut cart = DebuggedCart::start(vec![breakpoint(FIRST, message("round {round}", true))], |fake_adapter| {
            fake_adapter.set_values("round", &["1"]);
        })?;
        cart.come_to_the_expression()?;
        Some(cart)
    };
    let mut paused = start().expect("the program runs");
    let mut stopped = start().expect("the program runs");
    let while_deciding = paused.driven.session.state().clone();

    // Act
    let asked = paused.driven.session.pause().map(|step| paused.driven.take(step));
    let has_paused = paused.driven.drive_until(is_paused);
    let step = stopped.driven.session.stop();
    stopped.driven.take(step);

    // Assert
    assert_eq!((while_deciding, asked, has_paused), (DebugSessionState::Running, Ok(()), true));
    assert!(matches!(paused.driven.session.state(), DebugSessionState::Paused { reason: PauseReason::Requested, .. }), "{:?}", paused.driven.session.state());
    assert_eq!((paused.messages(), paused.resume_count()), (vec!["round 1".to_owned()], 0));
    assert_eq!(stopped.driven.session.state(), &DebugSessionState::Ended(DebugSessionEnd::Stopped));
}

/// Covers BREAKPOINT-082: an exception at the place of a breakpoint that goes on pauses the program.
#[test]
fn handle_event_when_the_program_pauses_for_another_reason_should_pause_whatever_the_breakpoints_say() {
    // Arrange
    let mut cart = DebuggedCart::start(vec![breakpoint(FIRST, message("here", true))], |_| {}).expect("the program runs");

    // Act
    cart.program.pause("exception");
    let has_paused = cart.driven.drive_until(is_paused);

    // Assert
    assert!(has_paused);
    assert!(matches!(cart.driven.session.state(), DebugSessionState::Paused { reason: PauseReason::Exception, .. }), "{:?}", cart.driven.session.state());
    assert_eq!((cart.messages(), cart.driven.session.hit_count(FIRST)), (Vec::new(), 0));
}

/// Covers BREAKPOINT-082: where a step ends, the breakpoints there are hit too, and the end of the step stays a pause.
#[test]
fn step_when_it_ends_at_a_breakpoint_with_a_message_should_pause_and_write_it() {
    // Arrange
    let mut cart = DebuggedCart::start(vec![breakpoint(FIRST, message("round {round}", true))], |fake_adapter| {
        fake_adapter.set_values("round", &["1"]);
    })
    .expect("the program runs");
    cart.program.pause("entry");
    let has_paused = cart.driven.drive_until(is_paused);

    // Act
    let stepped = cart.driven.session.step(DebugStepKind::Over).map(|step| cart.driven.take(step));
    let has_written = cart.driven.drive_until_happened(|event| matches!(event, DebugSessionEvent::BreakpointMessage { .. }));

    // Assert
    assert_eq!((has_paused, stepped, has_written), (true, Ok(()), true));
    assert!(matches!(cart.driven.session.state(), DebugSessionState::Paused { reason: PauseReason::Step, .. }), "{:?}", cart.driven.session.state());
    assert_eq!((cart.messages(), cart.driven.session.hit_count(FIRST)), (vec!["round 1".to_owned()], 1));
}

/// Covers BREAKPOINT-082 and AGENTS.md rule 30: when the debugger does not let the program go on after a message, the program is paused and the user is told.
#[test]
fn handle_answer_when_the_debugger_does_not_let_the_program_go_on_should_pause() {
    // Arrange
    let mut cart = DebuggedCart::start(vec![breakpoint(FIRST, message("here", true))], |fake_adapter| {
        fake_adapter.refuse("continue", "the thread is busy");
    })
    .expect("the program runs");

    // Act
    cart.program.pause("breakpoint");
    let has_paused = cart.driven.drive_until(is_paused);

    // Assert
    assert!(has_paused);
    let is_told = cart.driven.events.iter().any(|event| matches!(event, DebugSessionEvent::CommandRefused { reason } if reason.contains("the thread is busy")));
    assert!(is_told, "events: {:?}", cart.driven.events);
}

/// Covers BREAKPOINT-081: a pause that the debugger reports at a place where Rustide has set nothing, such as one that the program asks for, stays one.
#[test]
fn handle_event_when_no_breakpoint_is_at_the_place_should_pause() {
    // Arrange
    let mut cart =
        DebuggedCart::start(vec![breakpoint(FIRST, message("here", true))], |fake_adapter| fake_adapter.set_frames(frames_at(40))).expect("the program runs");

    // Act
    let has_paused = cart.pass(1);

    // Assert
    assert_eq!((has_paused, cart.messages()), (vec![true], Vec::new()));
}

/// Covers BREAKPOINT-083 and DEBUGRUN-151: what must not go to the debugger, in a condition or in a message, pauses the program with a reason and is not sent.
/// The debugger is told such a breakpoint without its condition, and a breakpoint beside it stays bound.
#[test]
fn handle_event_when_an_expression_must_not_go_to_the_debugger_should_pause_and_say_why() {
    // Arrange
    let brackets = format!("{}true{}", "(".repeat(2_000), ")".repeat(2_000));
    let cases = [
        (expression(ExpressionKind::IsTrue, "wombat == 😀"), BreakpointPart::Condition),
        (expression(ExpressionKind::IsTrue, "wombat == \"\\ud83d\""), BreakpointPart::Condition),
        (expression(ExpressionKind::IsTrue, &brackets), BreakpointPart::Condition),
        (expression(ExpressionKind::HasChanged, "wombat + 😀"), BreakpointPart::Condition),
        (message("{wombat + 😀}", true), BreakpointPart::Message),
    ];

    for (settings, part) in cases {
        let other = LineBreakpoint { id: SECOND, line: LINE + 1, settings: BreakpointSettings::default() };
        let mut cart = DebuggedCart::start(vec![breakpoint(FIRST, settings.clone()), other], |_| {}).expect("the program runs");

        // Act
        let has_paused = cart.pass(1);

        // Assert
        let failures = cart.failures();
        assert_eq!(has_paused, [true], "settings: {settings:?}");
        assert!(
            matches!(failures.as_slice(), [(failed, reason)] if *failed == part && reason.starts_with("Not sent to the debugger") && !reason.contains("wombat")),
            "settings: {settings:?}, failures: {failures:?}"
        );
        assert_eq!(cart.told(), [[BreakpointLine { line: LINE, condition: None }, BreakpointLine { line: LINE + 1, condition: None }]]);
        let has_evaluated = cart.program.requests().iter().any(|request| matches!(request, AdapterRequest::Evaluate { .. }));
        assert!(!has_evaluated, "settings: {settings:?}");
        assert!(cart.driven.session.breakpoints_of(CART).iter().all(|known| matches!(known.binding, BreakpointBinding::Bound { .. })));
    }
}

/// Covers DEBUGRUN-151: an emoji inside of a text is harmless, so the debugger evaluates such a condition itself.
#[test]
fn set_breakpoints_when_a_condition_has_an_emoji_in_a_text_should_let_the_debugger_evaluate_it() {
    // Act
    let cart = DebuggedCart::start(vec![breakpoint(FIRST, expression(ExpressionKind::IsTrue, "name == \"😀\""))], |_| {}).expect("the program runs");

    // Assert
    assert_eq!(cart.told(), [[BreakpointLine { line: LINE, condition: Some("name == \"😀\"".to_owned()) }]]);
}
