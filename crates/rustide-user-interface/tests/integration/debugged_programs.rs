//! Integration tests for a debugging session of several programs in [`DebugService`] (specs/debugger/running-and-stepping.md, DEBUGRUN-152 to DEBUGRUN-164).
//! Each program has a fake debugger of its own.

use std::{cell::RefCell, path::PathBuf, rc::Rc};

use rustide_debug_adapter::{
    AdapterRequest,
    fixtures::{FakeDebugAdapter, FakeDebuggedProgram},
};
use rustide_user_interface::{DebugProgress, DebugService, DebugServiceError, DebugStart, DebuggedExpression, DebuggedProgramEvent, RunPlace};
use rustide_workspace::{BreakpointAction, BreakpointMessage, BreakpointSettings, DebugStepKind, ExpressionAnswer, HELD_OUTPUT_PATIENCE, SourcePosition};
use serde_json::{Value, json};

use crate::{
    breakpoint_service::{BreakpointShell, told_lines},
    debug_service::{DebuggedShell, has_arrived, start},
};

/// The process of the program Alpha, which is started first.
const ALPHA: u32 = 100;

/// The process of the program Zeta, which is started second.
const ZETA: u32 = 200;

/// Returns the start `number` of the project `name` with the debugger `fake_adapter`.
fn start_of(fake_adapter: &FakeDebugAdapter, number: u64, name: &str) -> DebugStart {
    DebugStart { project: PathBuf::from(name).join(format!("{name}.csproj")), name: name.to_owned(), ..start(fake_adapter, number, false) }
}

/// Returns a debugger that answers by itself, whose program is the process `process_id`, with one call named `call`.
fn debugger_of(process_id: u32, call: &str) -> FakeDebugAdapter {
    let fake_adapter = FakeDebugAdapter::answering();
    fake_adapter.set_process_ids(&[process_id]);
    let source = json!({"name": format!("{call}.cs"), "path": format!("{call}.cs")});
    fake_adapter.set_frames(vec![json!({"id": 1, "name": call, "line": 5, "column": 1, "source": source})]);
    fake_adapter
}

/// A session with the programs Alpha and Zeta, the starts 1 and 2.
struct TwoPrograms {
    /// The shell.
    debugged: DebuggedShell,
    /// The debugger of Alpha.
    alpha_adapter: FakeDebugAdapter,
    /// The debugger of Zeta.
    zeta_adapter: FakeDebugAdapter,
    /// The program Alpha.
    alpha: FakeDebuggedProgram,
    /// The program Zeta.
    zeta: FakeDebuggedProgram,
}

impl TwoPrograms {
    /// Starts both in `debugged`, and waits until both run.
    fn in_shell(debugged: DebuggedShell) -> Result<Self, String> {
        let (alpha_adapter, zeta_adapter) = (debugger_of(ALPHA, "Alpha.Main"), debugger_of(ZETA, "Zeta.Main"));
        for (adapter, number, name) in [(&alpha_adapter, 1, "Alpha"), (&zeta_adapter, 2, "Zeta")] {
            let started = start_of(adapter, number, name);
            debugged.command(|service, context| service.begin_beside(started, None, context));
        }
        let alpha = alpha_adapter.next_program().ok_or("the debugger of Alpha was not started")?;
        let zeta = zeta_adapter.next_program().ok_or("the debugger of Zeta was not started")?;
        let two = Self { debugged, alpha_adapter, zeta_adapter, alpha, zeta };
        if two.wait_for(["running", "running"]) { Ok(two) } else { Err(format!("the programs do not run: {}", two.state())) }
    }

    /// Starts both in a shell of their own.
    fn new() -> Result<Self, String> {
        Self::in_shell(DebuggedShell::new()?)
    }

    /// Starts both, pauses Alpha at a breakpoint, and waits until Zeta is paused with it and the calls of Alpha are listed.
    fn paused() -> Result<Self, String> {
        let two = Self::new()?;
        two.alpha.pause("breakpoint");
        let are_paused = two.wait_for(["paused", "paused"]) && two.wait_for_call("Alpha.Main");
        if are_paused { Ok(two) } else { Err(format!("the programs are not paused: {}", two.state())) }
    }

    /// Returns the state `debug.programs`.
    fn state(&self) -> Value {
        self.debugged.shell.state("debug.programs")
    }

    /// Returns the field `field` of each program.
    fn each(&self, field: &str) -> Vec<Value> {
        let programs = self.state().get("programs").and_then(Value::as_array).cloned().unwrap_or_default();
        programs.iter().map(|program| program.get(field).cloned().unwrap_or_default()).collect()
    }

    /// Waits until each program is in the state that `states` has for it and its process is known.
    fn wait_for(&self, states: [&str; 2]) -> bool {
        self.debugged.wait_until(|_| self.each("state") == states && self.each("processId") == [ALPHA, ZETA])
    }

    /// Waits until `name` is the name of the current call.
    fn wait_for_call(&self, name: &str) -> bool {
        self.debugged.wait_until(|_| self.call().as_deref() == Some(name))
    }

    /// Returns the name of the current call.
    fn call(&self) -> Option<String> {
        self.debugged.command(|service, _| service.current_frame().map(|frame| frame.name.clone()))
    }

    /// Returns the number of the process of the current program, as `debug.session` tells it.
    fn current(&self) -> Value {
        self.debugged.session().get("processId").cloned().unwrap_or_default()
    }

    /// Returns the number of the present pause.
    fn pause_number(&self) -> Option<u64> {
        self.debugged.command(|service, _| service.paused_frames().map(|(pause, _)| pause))
    }

    /// Lets the session go on.
    fn go_on(&self) -> Result<(), DebugServiceError> {
        self.debugged.command(DebugService::resume)
    }
}

/// Returns how often `program` was asked for something for which `is_wanted` holds.
fn count(program: &FakeDebuggedProgram, is_wanted: impl Fn(&AdapterRequest) -> bool) -> usize {
    program.requests().iter().filter(|request| is_wanted(request)).count()
}

/// Returns whether `request` lets a program run on.
const fn is_resume(request: &AdapterRequest) -> bool {
    matches!(request, AdapterRequest::Resume { .. })
}

/// Covers DEBUGRUN-152, DEBUGRUN-153 and DEBUGRUN-164: both programs are in one session, each with its number, name, file, state and process, and the first is
/// the current one.
#[test]
fn begin_beside_when_a_program_is_debugged_should_list_both_with_the_first_as_the_current_one() {
    // Arrange
    let two = TwoPrograms::new().expect("both programs run");

    // Act
    let state = two.state();

    // Assert
    let entry = |number: u64, name: &str, process_id: u32, is_current: bool| {
        json!({
            "startNumber": number, "name": name, "project": PathBuf::from(name).join(format!("{name}.csproj")).to_string_lossy(), "path": "Shop.App.dll",
            "state": "running", "isCurrent": is_current, "processId": process_id, "processName": "Shop.App.dll",
        })
    };
    assert_eq!(state, json!({"programs": [entry(1, "Alpha", ALPHA, true), entry(2, "Zeta", ZETA, false)]}));
    assert_eq!((two.current(), two.debugged.session()["startNumber"].clone()), (json!(ALPHA), json!(1)));
}

/// Covers DEBUGRUN-164: without a session the state lists no program, and the commands for one say that there is none.
#[test]
fn programs_when_there_is_no_session_should_be_none() {
    // Arrange
    let debugged = DebuggedShell::new().expect("the shell can be set up");

    // Act
    let results = [
        debugged.command(|service, context| service.choose_program(ALPHA, context)),
        debugged.command(|service, context| service.detach_program(ALPHA, context)),
        debugged.command(|service, context| service.terminate_program(ALPHA, context)),
    ];

    // Assert
    assert_eq!(debugged.shell.state("debug.programs"), json!({"programs": []}));
    assert_eq!(results, [Err(DebugServiceError::NoSession), Err(DebugServiceError::NoSession), Err(DebugServiceError::NoSession)]);
}

/// Covers DEBUGRUN-163: a process that no debugged program has is refused, and nothing changes.
#[test]
fn choose_detach_and_terminate_when_no_program_has_the_process_should_fail_and_change_nothing() {
    // Arrange
    let two = TwoPrograms::new().expect("both programs run");
    let before = two.state();

    // Act
    let results = [
        two.debugged.command(|service, context| service.choose_program(7, context)),
        two.debugged.command(|service, context| service.detach_program(7, context)),
        two.debugged.command(|service, context| service.terminate_program(7, context)),
    ];

    // Assert
    let missing = || Err(DebugServiceError::NoSuchProgram { process_id: 7 });
    assert_eq!(results, [missing(), missing(), missing()]);
    assert_eq!(two.state(), before);
}

/// Covers DEBUGRUN-153 and DEBUGRUN-154: the program that stops becomes the current one, whichever it was, and the other one is paused with it.
#[test]
fn take_event_when_the_second_program_stops_should_show_it_and_pause_the_first() {
    // Arrange
    let two = TwoPrograms::new().expect("both programs run");

    // Act
    two.zeta.pause("breakpoint");
    let are_paused = two.wait_for(["paused", "paused"]);

    // Assert
    assert!(are_paused && two.wait_for_call("Zeta.Main"), "{}", two.state());
    assert_eq!((two.current(), two.each("isCurrent")), (json!(ZETA), vec![json!(false), json!(true)]));
    assert_eq!(two.each("pauseReason"), ["break", "breakpoint"]);
    assert_eq!(two.each("hasUnseenStop"), [Value::Null, Value::Null]);
}

/// Covers DEBUGRUN-154: with the option off the other program runs on, and Break All pauses both and shows the first.
#[test]
fn set_breaks_together_when_off_should_pause_only_the_program_that_stopped() {
    // Arrange
    let two = TwoPrograms::new().expect("both programs run");
    two.debugged.command(|service, _| service.set_breaks_together(false));

    // Act
    two.zeta.pause("breakpoint");
    let is_alone = two.wait_for(["running", "paused"]) && two.wait_for_call("Zeta.Main");
    let pauses_before = count(&two.alpha, |request| matches!(request, AdapterRequest::Pause { .. }));
    let broken = two.debugged.command(DebugService::pause);
    let are_paused = two.wait_for(["paused", "paused"]);

    // Assert
    assert!(is_alone && are_paused, "{}", two.state());
    assert_eq!((pauses_before, broken, two.current()), (0, Ok(()), json!(ALPHA)));
}

/// Covers DEBUGRUN-154: Break All pauses every program, and the first one is the current one.
#[test]
fn pause_when_both_programs_run_should_pause_both_and_show_the_first() {
    // Arrange
    let two = TwoPrograms::new().expect("both programs run");
    two.debugged.command(|service, context| service.choose_program(ZETA, context)).expect("Zeta can be chosen");

    // Act
    let outcome = two.debugged.command(DebugService::pause);

    // Assert
    assert_eq!(outcome, Ok(()));
    assert!(two.wait_for(["paused", "paused"]) && two.wait_for_call("Alpha.Main"), "{}", two.state());
    assert_eq!((two.current(), two.each("pauseReason")), (json!(ALPHA), vec![json!("break"), json!("break")]));
}

/// Covers DEBUGRUN-154: a program that the debugger does not pause runs on, which the list and the output say.
#[test]
fn take_event_when_the_other_program_cannot_be_paused_should_say_so_in_the_output() {
    // Arrange
    let two = TwoPrograms::new().expect("both programs run");
    two.zeta_adapter.refuse("pause", "it is busy");

    // Act
    two.alpha.pause("breakpoint");
    let told = two.debugged.wait_for_line("it is busy");

    // Assert
    assert_eq!(told.as_deref(), Some("warning"));
    assert_eq!(two.each("state"), ["paused", "running"]);
    assert_eq!(two.current(), json!(ALPHA));
}

/// Covers DEBUGRUN-155: Continue lets both programs run.
#[test]
fn resume_when_both_programs_are_paused_should_let_both_run() {
    // Arrange
    let two = TwoPrograms::paused().expect("both programs are paused");

    // Act
    let outcome = two.go_on();

    // Assert
    assert_eq!(outcome, Ok(()));
    assert!(two.wait_for(["running", "running"]), "{}", two.state());
    assert_eq!([&two.alpha, &two.zeta].map(|program| count(program, is_resume)), [1, 1]);
}

/// Covers DEBUGRUN-155: a step is one of the current program, the other one runs meanwhile, and both are paused when it is done.
#[test]
fn step_when_both_programs_are_paused_should_step_the_current_one_and_let_the_other_run() {
    // Arrange
    let two = TwoPrograms::paused().expect("both programs are paused");

    // Act
    let outcome = two.debugged.command(|service, context| service.step(DebugStepKind::Over, context));
    let has_stepped = two.debugged.wait_until(|waiting| waiting.session().get("pauseReason") == Some(&json!("step")));
    let are_paused = two.wait_for(["paused", "paused"]);

    // Assert
    assert_eq!(outcome, Ok(()));
    assert!(has_stepped && are_paused, "{}", two.state());
    let is_step = |request: &AdapterRequest| matches!(request, AdapterRequest::StepOver { .. });
    assert_eq!([count(&two.alpha, is_step), count(&two.zeta, is_step)], [1, 0]);
    assert_eq!((count(&two.zeta, is_resume), two.current()), (1, json!(ALPHA)));
}

/// Covers DEBUGRUN-155: a program that stops while another one takes a step is shown, and nothing is told of the step.
#[test]
fn step_when_the_other_program_stops_first_should_show_that_one() {
    // Arrange
    let two = TwoPrograms::paused().expect("both programs are paused");
    two.alpha_adapter.leave_unanswered("next");

    // Act
    two.debugged.command(|service, context| service.step(DebugStepKind::Over, context)).expect("a step can be taken");
    let is_let_run = two.wait_for(["paused", "running"]);
    two.alpha.report("continued", json!({"threadId": 1}));
    let are_running = two.wait_for(["running", "running"]);
    two.zeta.pause("exception");
    let is_shown = two.wait_for(["paused", "paused"]) && two.wait_for_call("Zeta.Main");

    // Assert
    assert!(is_let_run && are_running && is_shown, "{}", two.state());
    assert_eq!((two.current(), two.each("pauseReason")), (json!(ZETA), vec![json!("break"), json!("exception")]));
}

/// Covers DEBUGRUN-156: of two that stop at the same moment the first told is shown. The next Continue lets nothing run and shows the other one, and the one
/// after that lets both run.
#[test]
fn resume_when_the_other_program_has_stopped_by_itself_too_should_show_that_first() {
    // Arrange
    let two = TwoPrograms::new().expect("both programs run");
    two.zeta_adapter.leave_unanswered("pause");
    two.alpha.pause("breakpoint");
    assert!(two.wait_for_call("Alpha.Main"), "{}", two.state());
    two.zeta.pause("breakpoint");
    assert!(two.wait_for(["paused", "paused"]), "{}", two.state());
    let waiting = two.each("hasUnseenStop");

    // Act
    let first = two.go_on();
    let is_listed = two.wait_for_call("Zeta.Main");
    let shown = (two.current(), two.each("state"), two.call(), two.each("hasUnseenStop"));
    let resumes = [&two.alpha, &two.zeta].map(|program| count(program, is_resume));
    let second = two.go_on();

    // Assert
    assert_eq!(waiting, [Value::Null, json!(true)]);
    assert_eq!((first, second), (Ok(()), Ok(())));
    assert_eq!((shown.0, shown.1, shown.3), (json!(ZETA), vec![json!("paused"), json!("paused")], vec![Value::Null, Value::Null]));
    assert!(is_listed, "{:?}", shown.2);
    assert_eq!((shown.2.as_deref(), resumes), (Some("Zeta.Main"), [0, 0]));
    assert!(two.wait_for(["running", "running"]), "{}", two.state());
}

/// Covers DEBUGRUN-155: a program that the debugger pauses only after the user has let the session go on runs on by itself.
#[test]
fn take_event_when_the_pause_comes_after_continue_should_let_the_program_run_on() {
    // Arrange
    let two = TwoPrograms::new().expect("both programs run");
    two.zeta_adapter.leave_unanswered("pause");
    two.alpha.pause("breakpoint");
    let was_asked = two.debugged.wait_until(|_| count(&two.zeta, |request| matches!(request, AdapterRequest::Pause { .. })) == 1);
    assert!(was_asked && two.wait_for_call("Alpha.Main"), "{}", two.state());
    two.go_on().expect("Alpha is paused");
    assert!(two.wait_for(["running", "running"]), "{}", two.state());

    // Act
    two.zeta.pause("pause");
    let is_let_run = two.debugged.wait_until(|_| count(&two.zeta, is_resume) == 1);

    // Assert
    assert!(is_let_run && two.wait_for(["running", "running"]), "{}", two.state());
    assert_eq!(two.current(), json!(ALPHA));
}

/// Covers DEBUGRUN-153: another program can be chosen while both are paused. Its call is the current one, the number of the pause is another one also when each
/// has paused as often, and what followed the program is told the end of the one and the beginning of the other.
#[test]
fn choose_program_when_both_are_paused_should_show_the_other_as_another_pause() {
    // Arrange
    let two = TwoPrograms::paused().expect("both programs are paused");
    let told: Rc<RefCell<Vec<DebuggedProgramEvent>>> = Rc::default();
    let receiver = Rc::clone(&told);
    let service = two.debugged.command(|_, context| context.entity());
    let _subscription =
        two.debugged.shell.context.update(|app| app.subscribe(&service, move |_, event: &DebuggedProgramEvent, _| receiver.borrow_mut().push(event.clone())));
    let before = two.pause_number();

    // Act
    let chosen = two.debugged.command(|debug, context| debug.choose_program(ZETA, context));
    let is_shown = two.wait_for_call("Zeta.Main");
    let after = two.pause_number();
    let back = two.debugged.command(|debug, context| debug.choose_program(ALPHA, context));

    // Assert
    assert_eq!((chosen, back), (Ok(()), Ok(())));
    assert!(is_shown && before.is_some() && after > before && two.pause_number() > after, "{before:?}, {after:?}, {:?}", two.pause_number());
    assert_eq!(two.each("state"), ["paused", "paused"]);
    let events = told.borrow();
    assert!(matches!(events.first(), Some(DebuggedProgramEvent::SessionEnded)), "{events:?}");
    assert!(matches!(events.get(1..3), Some([DebuggedProgramEvent::SessionBegan, DebuggedProgramEvent::ProcessKnown { process_id: ZETA }])), "{events:?}");
}

/// Covers DEBUGRUN-153 and AGENTS.md rule 25: an expression that is being evaluated is given up when another program is chosen, and its late answer is told no
/// more.
#[test]
fn choose_program_when_an_expression_is_evaluated_should_give_it_up_and_drop_its_answer() {
    // Arrange
    let two = TwoPrograms::paused().expect("both programs are paused");
    let told: Rc<RefCell<Vec<DebuggedExpression>>> = Rc::default();
    let receiver = Rc::clone(&told);
    let service = two.debugged.command(|_, context| context.entity());
    let _subscription =
        two.debugged.shell.context.update(|app| app.subscribe(&service, move |_, answer: &DebuggedExpression, _| receiver.borrow_mut().push(answer.clone())));
    two.alpha_adapter.hold_next_value("total", "12");
    let number = two.debugged.command(|debug, context| debug.evaluate("total".to_owned(), context)).expect("the expression is evaluated");
    let is_asked = two.alpha.wait_for_request(|request| matches!(request, AdapterRequest::Evaluate { .. })).is_some();

    // Act
    two.debugged.command(|debug, context| debug.choose_program(ZETA, context)).expect("Zeta can be chosen");
    two.alpha.answer_late();
    two.alpha.write("stdout", "after\n");
    let has_come = two.debugged.wait_for_line("after").is_some();

    // Assert
    assert!(is_asked && has_come);
    assert_eq!(told.borrow().iter().map(|answer| (answer.number, &answer.answer)).collect::<Vec<_>>(), [(number, &ExpressionAnswer::RanOn)]);
}

/// Covers DEBUGRUN-158: when the current program ends by itself, the other one goes on and is the current one, and the session ends with the last.
#[test]
fn take_event_when_one_program_ends_should_go_on_with_the_other() {
    // Arrange
    let two = TwoPrograms::new().expect("both programs run");

    // Act
    two.alpha.exit(3);
    let goes_on = two.debugged.wait_until(|_| two.each("name") == ["Zeta"]);
    let (session, ended) = (two.debugged.session(), two.debugged.command(|service, _| service.progress_of(1)));
    two.zeta.exit(0);
    let has_ended = two.debugged.wait_for_state("stopped");

    // Assert
    assert!(goes_on && has_ended, "{}", two.debugged.session());
    assert_eq!((session["state"].clone(), session["processId"].clone()), (json!("running"), json!(ZETA)));
    assert_eq!(ended, Some(DebugProgress::Ended { process_id: Some(ALPHA), exit_code: Some(3) }));
    assert_eq!(two.debugged.session()["lastEnd"], json!({"startNumber": 2, "how": "exited", "exitCode": 0}));
}

/// Covers DEBUGRUN-152 and DEBUGRUN-158: a debugger that breaks down takes only its own program with it, also while it was to pause that.
#[test]
fn take_event_when_a_debugger_breaks_down_while_it_pauses_should_lose_only_its_program() {
    // Arrange
    let two = TwoPrograms::new().expect("both programs run");
    two.zeta_adapter.leave_unanswered("pause");
    two.alpha.pause("breakpoint");
    let was_asked = two.debugged.wait_until(|_| count(&two.zeta, |request| matches!(request, AdapterRequest::Pause { .. })) == 1);

    // Act
    two.zeta.crash();
    let is_lost = two.debugged.wait_until(|_| two.each("name") == ["Alpha"]);
    let session = two.debugged.session();
    let resumed = two.go_on();

    // Assert
    assert!(was_asked && is_lost, "{}", two.state());
    assert_eq!((session["state"].clone(), session["processId"].clone(), resumed), (json!("paused"), json!(ALPHA), Ok(())));
    assert!(two.debugged.wait_for_state("running"), "{}", two.debugged.session());
}

/// Covers DEBUGRUN-161: a detached program runs on without its debugger, the other one stays debugged, and the start is told so.
#[test]
fn detach_program_when_both_are_paused_should_let_go_of_that_one_alone() {
    // Arrange
    let two = TwoPrograms::paused().expect("both programs are paused");

    // Act
    let outcome = two.debugged.command(|service, context| service.detach_program(ALPHA, context));
    let is_gone = two.debugged.wait_until(|_| two.each("name") == ["Zeta"]);

    // Assert
    assert_eq!(outcome, Ok(()));
    assert!(is_gone && two.wait_for_call("Zeta.Main"), "{}", two.state());
    assert_eq!(count(&two.alpha, |request| *request == AdapterRequest::Disconnect { should_end_program: false }), 1);
    assert_eq!(two.debugged.command(|service, _| service.progress_of(1)), Some(DebugProgress::Detached { process_id: Some(ALPHA) }));
    assert_eq!((two.current(), two.debugged.session()["state"].clone()), (json!(ZETA), json!("paused")));
    assert!(two.debugged.wait_for_line("runs on").is_some());
}

/// Covers DEBUGRUN-158 and DEBUGRUN-161: when the last program is detached the session is over, and says how.
#[test]
fn detach_program_when_it_is_the_only_one_should_end_the_session_as_detached() {
    // Arrange
    let debugged = DebuggedShell::new().expect("the shell can be set up");
    let _program = debugged.begin_running(1).expect("the program runs");
    let process_id = debugged.session()["processId"].as_u64().and_then(|told| u32::try_from(told).ok()).expect("the process is known");

    // Act
    let outcome = debugged.command(|service, context| service.detach_program(process_id, context));

    // Assert
    assert_eq!(outcome, Ok(()));
    assert!(debugged.wait_for_state("stopped"), "{}", debugged.session());
    assert_eq!(debugged.session()["lastEnd"], json!({"startNumber": 1, "how": "detached"}));
}

/// Covers DEBUGRUN-161: when the debugger refuses to let go, the status bar names the program, also when it is not the current one, and it stays debugged.
#[test]
fn detach_program_when_the_debugger_refuses_should_say_so_and_keep_the_program() {
    // Arrange
    let two = TwoPrograms::new().expect("both programs run");
    two.zeta_adapter.refuse("disconnect", "it holds on");

    // Act
    let outcome = two.debugged.command(|service, context| service.detach_program(ZETA, context));
    let is_told = two.debugged.wait_until(|waiting| waiting.shell.status().contains("it holds on"));

    // Assert
    assert_eq!(outcome, Ok(()));
    assert!(is_told && two.debugged.shell.status().contains("Zeta"), "status: {}", two.debugged.shell.status());
    assert_eq!(two.each("state"), ["running", "running"]);
}

/// Covers DEBUGRUN-161: a terminated program ends at once, and the other one stays as it is.
#[test]
fn terminate_program_when_the_other_one_runs_should_end_only_that_one() {
    // Arrange
    let two = TwoPrograms::new().expect("both programs run");

    // Act
    let outcome = two.debugged.command(|service, context| service.terminate_program(ALPHA, context));

    // Assert
    assert_eq!((outcome, two.each("name"), two.current()), (Ok(()), vec![json!("Zeta")], json!(ZETA)));
    let progress = two.debugged.command(|service, _| service.progress_of(1));
    assert_eq!(progress, Some(DebugProgress::Ended { process_id: Some(ALPHA), exit_code: None }));
    assert!(two.debugged.wait_for_state("running"));
}

/// Covers DEBUGRUN-159: Stop Debugging ends both programs at once, also one whose debugger has not answered yet, and counts as one stop.
#[test]
fn stop_when_the_second_program_is_still_being_started_should_end_both() {
    // Arrange
    let debugged = DebuggedShell::new().expect("the shell can be set up");
    let _program = debugged.begin_running(1).expect("the program runs");
    let silent = FakeDebugAdapter::default();
    let second = start_of(&silent, 2, "Zeta");
    debugged.command(|service, context| service.begin_beside(second, None, context));
    let mut process = silent.next_start().expect("the debugger was started");
    let before = debugged.command(|service, _| service.stop_count());

    // Act
    let outcome = debugged.command(DebugService::stop);

    // Assert
    assert_eq!((outcome, debugged.shell.state("debug.programs")), (Ok(()), json!({"programs": []})));
    assert!(process.wait_until_closed(), "the debugger of the second program runs on");
    assert!(matches!(debugged.command(|service, _| service.progress_of(2)), Some(DebugProgress::NotStarted { .. })));
    assert_eq!(debugged.session()["lastEnd"], json!({"startNumber": 1, "how": "stopped"}));
    assert_eq!(debugged.command(|service, _| service.stop_count()), before + 1);
}

/// Covers DEBUGRUN-162: what a program writes stands without a name and does not run into the line of another one, and the lines of Rustide name the program.
#[test]
fn take_event_when_both_programs_write_should_keep_their_lines_apart_and_name_the_program_in_our_own() {
    // Arrange
    let two = TwoPrograms::new().expect("both programs run");

    // Act
    two.alpha.write("stdout", "from alpha");
    // A line that has not ended is shown once nothing has followed it for a moment.
    let has_come = has_arrived(&two.debugged, &two.alpha, 71);
    two.debugged.shell.context.executor().advance_clock(HELD_OUTPUT_PATIENCE);
    let has_alpha = has_come && two.debugged.wait_for_line("from alpha").is_some();
    two.zeta.write("stdout", "from zeta\n");
    let has_zeta = two.debugged.wait_for_line("from zeta").is_some();
    two.zeta.report("thread", json!({"reason": "exited", "threadId": 9}));
    let has_thread = two.debugged.wait_for_line("Thread 9").is_some();
    two.alpha.exit(0);
    let has_end = two.debugged.wait_for_line("exit code 0").is_some();

    // Assert
    assert!(has_alpha && has_zeta && has_thread && has_end);
    let text = two.debugged.shell.state("output.text");
    let lines: Vec<&str> = text["lines"].as_array().into_iter().flatten().filter_map(|line| line["text"].as_str()).collect();
    assert!(lines.contains(&"from alpha") && lines.contains(&"from zeta") && lines.contains(&"Zeta: Thread 9 has ended."), "{lines:?}");
    assert!(lines.iter().any(|line| line.starts_with("Alpha: ") && line.contains("exit code 0")), "{lines:?}");
}

/// Covers DEBUGRUN-155: a place to run to counts for both programs, and is taken from the other one when one of them has stopped.
#[test]
fn run_to_when_both_are_paused_should_give_the_place_to_both_until_one_stops() {
    // Arrange
    let two = TwoPrograms::paused().expect("both programs are paused");
    let place = RunPlace { path: PathBuf::from("Shared.cs"), start: SourcePosition { line: 11, column: None }, is_forced: false };
    let lines = |program: &FakeDebuggedProgram| told_lines(program).last().map(Vec::len);

    // Act
    let outcome = two.debugged.command(|service, context| service.run_to(&place, context));
    let is_told = two.debugged.wait_until(|_| [&two.alpha, &two.zeta].map(lines) == [Some(1), Some(1)]) && two.wait_for(["running", "running"]);
    two.zeta.pause("exception");
    let is_forgotten = two.debugged.wait_until(|_| [&two.alpha, &two.zeta].map(lines) == [Some(0), Some(0)]);

    // Assert
    assert_eq!(outcome, Ok(()));
    assert!(is_told && is_forgotten, "{:?}, {:?}", told_lines(&two.alpha), told_lines(&two.zeta));
}

/// Covers DEBUGRUN-157: both programs are told the breakpoints, the one that is started later and each change too, and the hits of both are counted together,
/// also once one has ended.
#[test]
fn set_breakpoints_when_two_programs_are_debugged_should_tell_both_and_count_their_hits_together() {
    // Arrange
    let shell = BreakpointShell::new().expect("the shell can be set up");
    let path = shell.settings.path().join("Shared.txt");
    let hit = shell.set(&path, 4);
    let source = json!({"name": "Shared.txt", "path": path.to_string_lossy()});
    let frames = vec![json!({"id": 1, "name": "Shared.Add()", "line": 4, "column": 9, "source": source})];
    let BreakpointShell { debugged, service, settings } = shell;
    let two = TwoPrograms::in_shell(debugged).expect("both programs run");
    let hits = || two.debugged.shell.context.read(|app| service.read(app).hit_count(hit));
    two.alpha_adapter.set_frames(frames.clone());
    two.zeta_adapter.set_frames(frames);

    // Act
    let at_start = [&two.alpha, &two.zeta].map(|program| told_lines(program).last().cloned());
    two.alpha.pause("breakpoint");
    let has_first = two.debugged.wait_until(|_| hits() == 1) && two.wait_for(["paused", "paused"]);
    two.go_on().expect("Alpha is paused");
    let is_running = two.wait_for(["running", "running"]);
    two.zeta.pause("breakpoint");
    let has_second = two.debugged.wait_until(|_| hits() == 2);
    two.debugged.command(|debug, context| debug.terminate_program(ALPHA, context)).expect("Alpha is debugged");
    two.debugged.shell.settle();

    // Assert
    assert_eq!(at_start, [Some(vec![4]), Some(vec![4])]);
    assert!(has_first && is_running && has_second, "hits: {}, {}", hits(), two.state());
    assert_eq!(hits(), 2, "the hits of a program that has ended are gone");
    drop(settings);
}

/// Covers DEBUGRUN-165: while the current program runs and another one is paused, Continue lets that one run on, and the current one stays what it is.
#[test]
fn resume_when_the_current_program_runs_and_another_is_paused_should_let_that_one_run_on() {
    // Arrange
    let two = TwoPrograms::new().expect("both programs run");
    two.debugged.command(|service, _| service.set_breaks_together(false));
    two.zeta.pause("breakpoint");
    let is_alone = two.wait_for(["running", "paused"]) && two.wait_for_call("Zeta.Main");
    two.debugged.command(|service, context| service.choose_program(ALPHA, context)).expect("Alpha is debugged");
    let can_resume = || two.debugged.shell.context.read(DebugService::can_resume);
    let could_before = can_resume();

    // Act
    let outcome = two.go_on();
    let are_running = two.wait_for(["running", "running"]);

    // Assert
    assert!(is_alone && are_running, "{}", two.state());
    assert_eq!((could_before, outcome, can_resume()), (true, Ok(()), false));
    assert_eq!((count(&two.alpha, is_resume), count(&two.zeta, is_resume), two.current()), (0, 1, json!(ALPHA)));
}

/// Covers DEBUGRUN-165: with every program running there is nothing to let run on, and Continue says so.
#[test]
fn resume_when_every_program_runs_should_fail() {
    // Arrange
    let two = TwoPrograms::new().expect("both programs run");

    // Act
    let outcome = two.go_on();

    // Assert
    assert!(matches!(outcome, Err(DebugServiceError::Session(_))), "{outcome:?}");
    assert_eq!(two.each("state"), ["running", "running"]);
}

/// Covers DEBUGRUN-166: Detach All lets go of every program, paused or running, and the session ends as detached.
#[test]
fn detach_all_when_two_programs_are_debugged_should_let_go_of_both() {
    for are_paused in [false, true] {
        // Arrange
        let two = if are_paused { TwoPrograms::paused() } else { TwoPrograms::new() }.expect("both programs are debugged");

        // Act
        let outcome = two.debugged.command(DebugService::detach_all);
        let is_over = two.debugged.wait_for_state("stopped");

        // Assert
        assert!(is_over, "paused: {are_paused}: {}", two.state());
        assert_eq!(outcome, Ok(()), "paused: {are_paused}");
        let progress = [1, 2].map(|number| two.debugged.command(|service, _| service.progress_of(number)));
        let detached = |process_id| Some(DebugProgress::Detached { process_id: Some(process_id) });
        assert_eq!(progress, [detached(ALPHA), detached(ZETA)], "paused: {are_paused}");
        assert_eq!(two.debugged.session()["lastEnd"]["how"], json!("detached"), "paused: {are_paused}");
    }
}

/// Covers DEBUGRUN-166: the debugger cannot let go of a program that it has not started yet, so none is let go of.
#[test]
fn detach_all_when_a_program_is_still_being_started_should_fail_and_change_nothing() {
    // Arrange
    let debugged = DebuggedShell::new().expect("the shell can be set up");
    let program = debugged.begin_running(1).expect("the program runs");
    let silent = FakeDebugAdapter::default();
    let second = start_of(&silent, 2, "Zeta");
    debugged.command(|service, context| service.begin_beside(second, None, context));

    // Act
    let outcome = debugged.command(DebugService::detach_all);
    debugged.shell.settle();

    // Assert
    assert!(matches!(outcome, Err(DebugServiceError::Session(_))), "{outcome:?}");
    assert_eq!(count(&program, |request| matches!(request, AdapterRequest::Disconnect { .. })), 0);
    assert_eq!(debugged.session()["state"], json!("running"));
}

/// Covers DEBUGRUN-166: Terminate All ends every program at once and says that it was ended, and counts as one stop.
#[test]
fn terminate_all_when_two_programs_are_debugged_should_end_both() {
    // Arrange
    let two = TwoPrograms::new().expect("both programs run");
    let before = two.debugged.command(|service, _| service.stop_count());

    // Act
    let outcome = two.debugged.command(DebugService::terminate_all);

    // Assert
    assert_eq!((outcome, two.state()), (Ok(()), json!({"programs": []})));
    let progress = [1, 2].map(|number| two.debugged.command(|service, _| service.progress_of(number)));
    let ended = |process_id| Some(DebugProgress::Ended { process_id: Some(process_id), exit_code: None });
    assert_eq!(progress, [ended(ALPHA), ended(ZETA)]);
    assert_eq!(two.debugged.command(|service, _| service.stop_count()), before + 1);
    assert!(two.debugged.wait_for_line("was ended.").is_some());
}

/// Covers DEBUGRUN-166: without a session there is nothing to let go of or to end.
#[test]
fn detach_all_and_terminate_all_when_there_is_no_session_should_fail() {
    // Arrange
    let debugged = DebuggedShell::new().expect("the shell can be set up");

    // Act
    let results = [debugged.command(DebugService::detach_all), debugged.command(DebugService::terminate_all)];

    // Assert
    assert_eq!(results, [Err(DebugServiceError::NoSession), Err(DebugServiceError::NoSession)]);
}

/// Covers DEBUGRUN-162 and BREAKPOINT-084: with several programs, the message of a breakpoint names the program that came to it.
#[test]
fn take_event_when_a_breakpoint_writes_its_message_should_name_the_program() {
    // Arrange
    let shell = BreakpointShell::new().expect("the shell can be set up");
    let path = shell.settings.path().join("Shared.txt");
    let id = shell.set(&path, 4);
    let message = BreakpointMessage::new("total {total}".to_owned()).expect("the message can be read");
    let given = BreakpointSettings { action: Some(BreakpointAction { message, should_go_on: true }), ..BreakpointSettings::default() };
    shell.change(|service, context| service.set_settings(vec![(id, given)], context)).expect("the settings can be set");
    let source = json!({"name": "Shared.txt", "path": path.to_string_lossy()});
    let frames = vec![json!({"id": 1, "name": "Shared.Add()", "line": 4, "column": 9, "source": source})];
    let BreakpointShell { debugged, settings, .. } = shell;
    let two = TwoPrograms::in_shell(debugged).expect("both programs run");
    two.zeta_adapter.set_frames(frames);
    two.zeta_adapter.set_values("total", &["12"]);

    // Act
    two.zeta.pause("breakpoint");
    let kind = two.debugged.wait_for_line("total 12");

    // Assert
    assert_eq!(kind, Some("buildText".to_owned()));
    assert!(two.debugged.wait_for_line("Zeta: total 12").is_some());
    drop(settings);
}
