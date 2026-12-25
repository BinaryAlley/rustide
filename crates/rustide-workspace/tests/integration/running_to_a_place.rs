//! Integration tests for a [`DebugSession`] whose program runs to a place in the source, with a debugger that answers by itself (DEBUGRUN-120,
//! DEBUGRUN-121).

use rustide_debug_adapter::{AdapterRequest, BreakpointLine, ExceptionBreaks, ExceptionSelection, PauseReason, SourceFile, fixtures::FakeDebugAdapter};
use rustide_workspace::{
    BreakpointExpression, BreakpointId, BreakpointSettings, DebugSession, DebugSessionError, DebugSessionState, ExpressionKind, LineBreakpoint, PausedFrames,
    RunDestination, fixtures::plain_breakpoints,
};
use serde_json::json;

use crate::{
    breakpoint_settings::{CART, DebuggedCart, LINE, frames_at, is_paused, launch},
    debug_session::DrivenSession,
};

/// The line that the program is to run to.
const PLACE: u32 = 30;

/// The path of a source file without breakpoints.
const PRICES: &str = "shop/Prices.cs";

/// Returns the place on `line` of the source file at `path`.
fn place(path: &str, line: u32) -> RunDestination {
    RunDestination { source: SourceFile { name: path.trim_start_matches("shop/").to_owned(), path: path.to_owned() }, line, is_forced: false }
}

/// Returns the place on `line` of [`CART`] to which the program runs whatever is on the way.
fn forced(line: u32) -> RunDestination {
    RunDestination { is_forced: true, ..place(CART, line) }
}

/// Returns the choice to pause at the exceptions of `thrown` where they are thrown.
fn at_thrown(thrown: ExceptionSelection) -> ExceptionBreaks {
    ExceptionBreaks { thrown, ..ExceptionBreaks::default() }
}

/// Returns `line` as the debugger is told it without a condition.
fn plain(line: u32) -> BreakpointLine {
    BreakpointLine { line, condition: None }
}

/// Starts a program that has come to its breakpoint on [`LINE`], where it is paused.
fn paused_cart(settings: BreakpointSettings) -> Option<DebuggedCart> {
    let breakpoints = vec![LineBreakpoint { id: BreakpointId::new(1), line: LINE, settings }];
    let mut cart = DebuggedCart::start(breakpoints, |fake_adapter| fake_adapter.set_values("total", &["7"]))?;
    cart.program.pause("breakpoint");
    cart.driven.drive_until(is_paused).then_some(cart)
}

/// Lets the paused program of `cart` run to `destination`, and returns whether it runs then.
fn run_to(cart: &mut DebuggedCart, destination: RunDestination) -> bool {
    let asked = cart.driven.session.run_to(destination).map(|step| cart.driven.take(step));
    asked.is_ok() && cart.driven.drive_until(|session| session.state() == &DebugSessionState::Running)
}

/// Lets the debugger pause the program of `cart` for `reason` on `line`, and returns why the session says that it is paused; `None` when it went on.
fn come_to(cart: &mut DebuggedCart, line: u32, reason: &str) -> Option<PauseReason> {
    let resumed_before = cart.resume_count();
    cart.driven.fake_adapter.set_frames(frames_at(line));
    cart.program.pause(reason);
    let DebuggedCart { driven, program } = cart;
    let resume_count = || program.requests().iter().filter(|request| matches!(request, AdapterRequest::Resume { .. })).count();
    driven.drive_until(|session| is_paused(session) || resume_count() > resumed_before);
    pause_reason(&driven.session)
}

/// Returns what the debugger was told for [`CART`], one time after the other, once it was told `count` times.
fn told_times(cart: &DebuggedCart, count: usize) -> Vec<Vec<BreakpointLine>> {
    cart.driven.fake_adapter.wait_until(|| cart.told().len() >= count);
    cart.told()
}

/// Returns why the program of `session` is paused, when it is.
fn pause_reason(session: &DebugSession) -> Option<PauseReason> {
    if let DebugSessionState::Paused { reason, .. } = session.state() { Some(*reason) } else { None }
}

/// Covers DEBUGRUN-120: the debugger is told the place beside the breakpoints and before the program runs on, the pause there is one of a step, and the place
/// is taken away again. The session never lists it among the breakpoints.
#[test]
fn run_to_when_the_program_comes_to_the_place_should_pause_as_a_step_and_forget_the_place() {
    // Arrange
    let mut cart = paused_cart(BreakpointSettings::default()).expect("the program comes to its breakpoint");

    // Act
    let has_run = run_to(&mut cart, place(CART, PLACE));
    let lines_on_the_way: Vec<u32> = cart.driven.session.breakpoints_of(CART).iter().map(|breakpoint| breakpoint.line).collect();
    let reason = come_to(&mut cart, PLACE, "breakpoint");

    // Assert
    assert_eq!((has_run, reason), (true, Some(PauseReason::Step)));
    assert_eq!(told_times(&cart, 3), [vec![plain(LINE)], vec![plain(LINE), plain(PLACE)], vec![plain(LINE)]]);
    assert_eq!(lines_on_the_way, [LINE]);
    assert_eq!(cart.driven.session.hit_count(BreakpointId::new(1)), 1, "only the first pause was at the breakpoint");
    assert!(cart.driven.session.elapsed_time().is_some(), "the time from Run To Cursor to the pause is known (DEBUGRUN-042)");
    let requests = cart.program.requests();
    let resumed_at = requests.iter().position(|request| matches!(request, AdapterRequest::Resume { .. }));
    let is_place = |request: &AdapterRequest| matches!(request, AdapterRequest::SetBreakpoints { breakpoints, .. } if breakpoints.contains(&plain(PLACE)));
    assert!(requests.iter().position(is_place) < resumed_at, "requests: {requests:?}");
}

/// Covers DEBUGRUN-120: a pause elsewhere, whatever its reason, takes the place away, and is told with its own reason.
#[test]
fn run_to_when_the_program_pauses_elsewhere_should_forget_the_place() {
    let cases = [("breakpoint", LINE, PauseReason::Breakpoint), ("exception", 25, PauseReason::Exception), ("pause", 25, PauseReason::Requested)];

    for (said, line, expected) in cases {
        // Arrange
        let mut cart = paused_cart(BreakpointSettings::default()).expect("the program comes to its breakpoint");
        let has_run = run_to(&mut cart, place(CART, PLACE));

        // Act
        let reason = come_to(&mut cart, line, said);

        // Assert
        assert_eq!((has_run, reason), (true, Some(expected)), "the debugger said {said}");
        assert_eq!(told_times(&cart, 3).last(), Some(&vec![plain(LINE)]), "the debugger said {said}");
    }
}

/// Covers DEBUGRUN-120 with DEBUGRUN-056 and DEBUGRUN-026: a pause that names no thread, while none is known, takes the place away like any other, also when
/// all that is known of it is that its message was too long. The breakpoints and exceptions of the user are back then.
#[test]
fn run_to_when_the_program_pauses_without_a_thread_should_forget_the_place() {
    let too_long = "a".repeat(17_000_000);
    for (case, text, expected) in [("no thread", "", PauseReason::Requested), ("a message that is too long", too_long.as_str(), PauseReason::Unknown)] {
        // Arrange
        let mut cart = paused_cart(BreakpointSettings::default()).expect("the program comes to its breakpoint");
        let set = cart.driven.session.set_exception_breaks(at_thrown(ExceptionSelection::All));
        cart.driven.take(set);
        let has_run = run_to(&mut cart, forced(PLACE));

        // Act
        cart.program.report("thread", json!({"reason": "exited", "threadId": 1}));
        cart.program.report("stopped", json!({"reason": "pause", "text": text, "allThreadsStopped": true}));
        let has_paused = cart.driven.drive_until(is_paused);

        // Assert
        assert_eq!((has_run, has_paused, pause_reason(&cart.driven.session)), (true, true, Some(expected)), "case: {case}");
        assert!(matches!(cart.driven.session.frames(), PausedFrames::Refused { .. }), "case: {case}: {:?}", cart.driven.session.frames());
        assert_eq!(told_times(&cart, 3), [vec![plain(LINE)], vec![plain(PLACE)], vec![plain(LINE)]], "case: {case}");
        let chosen = AdapterRequest::set_exception_breakpoints(&at_thrown(ExceptionSelection::All));
        let is_told_again = || cart.program.requests().iter().filter(|request| **request == chosen).count() == 2;
        assert!(cart.driven.fake_adapter.wait_until(is_told_again), "case: {case}: {:?}", cart.program.requests());
    }
}

/// Covers DEBUGRUN-120: a breakpoint on the way whose condition does not hold lets the program go on, and the place stays.
#[test]
fn run_to_when_a_breakpoint_on_the_way_goes_on_should_keep_the_place() {
    // Arrange
    let expression = BreakpointExpression::new(ExpressionKind::HasChanged, "total".to_owned()).ok();
    let mut cart = paused_cart(BreakpointSettings { expression, ..BreakpointSettings::default() }).expect("an expression has changed at first");
    let has_run = run_to(&mut cart, place(CART, PLACE));

    // Act
    let on_the_way = come_to(&mut cart, LINE, "breakpoint");
    let at_the_place = come_to(&mut cart, PLACE, "breakpoint");

    // Assert
    assert_eq!((has_run, on_the_way, at_the_place), (true, None, Some(PauseReason::Step)));
}

/// Covers DEBUGRUN-120: a breakpoint of the user on the line of the place keeps its behavior: the program pauses for it when it holds, and for the place when
/// it does not. The debugger evaluates no condition there, since the program has to pause either way.
#[test]
fn run_to_when_a_breakpoint_is_on_the_line_should_pause_for_it_or_for_the_place() {
    for (value, expected, hit_count) in [("true", PauseReason::Breakpoint, 2), ("false", PauseReason::Step, 1)] {
        // Arrange
        let expression = BreakpointExpression::new(ExpressionKind::IsTrue, "isFull".to_owned()).ok();
        let mut cart = paused_cart(BreakpointSettings { expression, ..BreakpointSettings::default() }).expect("the debugger says that it holds");
        cart.driven.fake_adapter.set_values("isFull", &[value]);
        let has_run = run_to(&mut cart, place(CART, LINE));

        // Act
        let reason = come_to(&mut cart, LINE, "breakpoint");

        // Assert
        assert_eq!((has_run, reason), (true, Some(expected)), "value: {value}");
        assert_eq!(cart.driven.session.hit_count(BreakpointId::new(1)), hit_count, "value: {value}");
        let with_condition = vec![BreakpointLine { line: LINE, condition: Some("isFull".to_owned()) }];
        assert_eq!(told_times(&cart, 3), [with_condition.clone(), vec![plain(LINE)], with_condition], "value: {value}");
    }
}

/// Covers DEBUGRUN-121: on the way to a place that is forced the debugger knows neither the breakpoints nor the chosen exceptions, and afterwards all of them
/// as before. A breakpoint on the line of the place is not counted either; the debugger knows that line already then, so it is told nothing.
#[test]
fn run_to_when_it_is_forced_should_take_breakpoints_and_exceptions_away_until_the_pause() {
    for (line, lines_told) in [(PLACE, vec![LINE, PLACE, LINE]), (LINE, vec![LINE])] {
        // Arrange
        let mut cart = paused_cart(BreakpointSettings::default()).expect("the program comes to its breakpoint");
        let chosen = at_thrown(ExceptionSelection::All);
        let set = cart.driven.session.set_exception_breaks(chosen.clone());
        cart.driven.take(set);

        // Act
        let has_run = run_to(&mut cart, forced(line));
        let reason = come_to(&mut cart, line, "breakpoint");

        // Assert
        assert_eq!((has_run, reason), (true, Some(PauseReason::Step)), "line {line}");
        let expected_lines: Vec<_> = lines_told.into_iter().map(|told| vec![plain(told)]).collect();
        assert_eq!(told_times(&cart, expected_lines.len()), expected_lines, "line {line}");
        assert_eq!(cart.driven.session.hit_count(BreakpointId::new(1)), 1, "line {line}: only the first pause was at the breakpoint");
        let expected = [chosen.clone(), ExceptionBreaks::default(), chosen].map(|breaks| AdapterRequest::set_exception_breakpoints(&breaks));
        let told = || -> Vec<AdapterRequest> { cart.program.requests().into_iter().filter(|request| expected.contains(request)).collect() };
        cart.driven.fake_adapter.wait_until(|| told().len() >= expected.len());
        assert_eq!(told(), expected, "line {line}");
    }
}

/// Covers DEBUGRUN-121: what the user changes of breakpoints and exceptions on the way counts once the place is forgotten, and not before.
#[test]
fn run_to_when_it_is_forced_and_the_user_changes_breakpoints_should_tell_them_afterwards() {
    // Arrange
    let mut cart = paused_cart(BreakpointSettings::default()).expect("the program comes to its breakpoint");
    let has_run = run_to(&mut cart, forced(PLACE));
    let source = SourceFile { name: "Cart.cs".to_owned(), path: CART.to_owned() };
    let chosen = at_thrown(ExceptionSelection::All);
    let told_exceptions = |debugged: &DebuggedCart| {
        let wanted = AdapterRequest::set_exception_breakpoints(&at_thrown(ExceptionSelection::All));
        debugged.program.requests().iter().filter(|request| **request == wanted).count()
    };

    // Act
    let set = cart.driven.session.set_breakpoints(source, plain_breakpoints([LINE, 12]));
    cart.driven.take(set);
    let set_exceptions = cart.driven.session.set_exception_breaks(chosen);
    cart.driven.take(set_exceptions);
    let told_on_the_way = told_times(&cart, 3);
    let exceptions_on_the_way = told_exceptions(&cart);
    let reason = come_to(&mut cart, 25, "exception");
    let told_afterwards = told_times(&cart, 4);
    cart.driven.fake_adapter.wait_until(|| told_exceptions(&cart) > 0);

    // Assert
    assert_eq!((has_run, reason), (true, Some(PauseReason::Exception)), "an exception that nothing handles pauses the program as always");
    assert_eq!(told_on_the_way.get(1..), Some([vec![plain(PLACE)], vec![plain(PLACE)]].as_slice()));
    assert_eq!(told_afterwards.last(), Some(&vec![plain(LINE), plain(12)]));
    assert_eq!((exceptions_on_the_way, told_exceptions(&cart)), (0, 1));
}

/// Covers DEBUGRUN-120: a file without breakpoints has none again afterwards, for the debugger as for the session, and changes of the user on the way keep the
/// place.
#[test]
fn run_to_when_the_file_has_no_breakpoints_should_leave_none_there() {
    // Arrange
    let mut cart = paused_cart(BreakpointSettings::default()).expect("the program comes to its breakpoint");
    let prices = SourceFile { name: "Prices.cs".to_owned(), path: PRICES.to_owned() };
    let has_run = run_to(&mut cart, place(PRICES, PLACE));
    let files_on_the_way = cart.driven.session.breakpoints().count();

    // Act
    for breakpoints in [plain_breakpoints([7]), Vec::new()] {
        let set = cart.driven.session.set_breakpoints(prices.clone(), breakpoints);
        cart.driven.take(set);
    }
    let reason = come_to(&mut cart, LINE, "breakpoint");

    // Assert
    assert_eq!(reason, Some(PauseReason::Breakpoint));
    assert_eq!((has_run, files_on_the_way, cart.driven.session.breakpoints().count()), (true, 1, 1));
    let told = |request| if let AdapterRequest::SetBreakpoints { source, breakpoints } = request { Some((source.path, breakpoints)) } else { None };
    let of_prices = || -> Vec<Vec<BreakpointLine>> {
        cart.program.requests().into_iter().filter_map(told).filter(|(path, _)| path == PRICES).map(|(_, breakpoints)| breakpoints).collect()
    };
    cart.driven.fake_adapter.wait_until(|| of_prices().len() >= 4);
    assert_eq!(of_prices(), [vec![plain(PLACE)], vec![plain(7), plain(PLACE)], vec![plain(PLACE)], Vec::new()]);
}

/// Covers DEBUGRUN-120: a debugger that refuses to let the program run on leaves it paused, and the place is forgotten.
#[test]
fn run_to_when_the_debugger_refuses_should_stay_paused_and_forget_the_place() {
    // Arrange
    let mut cart = paused_cart(BreakpointSettings::default()).expect("the program comes to its breakpoint");
    cart.driven.fake_adapter.refuse("continue", "not now");

    // Act
    let asked = cart.driven.session.run_to(place(CART, PLACE)).map(|step| cart.driven.take(step));
    let has_refused = cart.driven.drive_until(|session| !session.is_resuming());

    // Assert
    assert_eq!((asked, has_refused, pause_reason(&cart.driven.session)), (Ok(()), true, Some(PauseReason::Breakpoint)));
    assert_eq!(told_times(&cart, 3).last(), Some(&vec![plain(LINE)]));
}

/// Covers DEBUGRUN-120: a program that runs, or whose session has ended, cannot be sent to a place, and the debugger is told nothing.
#[test]
fn run_to_when_the_program_is_not_paused_should_fail_and_change_nothing() {
    // Arrange
    let mut cart = DebuggedCart::start(plain_breakpoints([LINE]), |_| {}).expect("the program runs");

    // Act
    let while_running = cart.driven.session.run_to(place(CART, PLACE)).map(drop);
    let stopped = cart.driven.session.stop();
    cart.driven.take(stopped);
    let after_the_end = cart.driven.session.run_to(place(CART, PLACE)).map(drop);
    let set_after_the_end = cart.driven.session.set_destination(place(CART, PLACE));

    // Assert
    assert_eq!(while_running, Err(DebugSessionError::NotPaused { state: DebugSessionState::Running }));
    assert!(matches!(after_the_end, Err(DebugSessionError::NotPaused { .. })), "{after_the_end:?}");
    assert!(set_after_the_end.pending.is_empty());
    assert_eq!(cart.told(), [[plain(LINE)]]);
}

/// Covers DEBUGRUN-120: a place that is set while the debugger is being started is told before the program runs, and the program pauses there.
#[test]
fn set_destination_when_the_program_does_not_run_yet_should_pause_it_there() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::answering();
    fake_adapter.set_frames(frames_at(PLACE));
    let client = fake_adapter.client();
    let program = fake_adapter.next_program().expect("the client starts its debugger");
    let mut driven = DrivenSession::start(fake_adapter, client, launch());

    // Act
    let set = driven.session.set_destination(place(CART, PLACE));
    driven.take(set);
    let has_started = driven.drive_until(|session| session.state() == &DebugSessionState::Running);
    program.pause("breakpoint");
    let has_paused = driven.drive_until(is_paused);

    // Assert
    assert_eq!((has_started, has_paused, pause_reason(&driven.session)), (true, true, Some(PauseReason::Step)));
    let requests = program.requests();
    let told_at = requests.iter().position(|request| matches!(request, AdapterRequest::SetBreakpoints { breakpoints, .. } if breakpoints == &[plain(PLACE)]));
    let begun_at = requests.iter().position(|request| matches!(request, AdapterRequest::ConfigurationDone));
    assert!(told_at.is_some() && told_at < begun_at, "requests: {requests:?}");
    assert_eq!(driven.session.breakpoints().count(), 0);
}
