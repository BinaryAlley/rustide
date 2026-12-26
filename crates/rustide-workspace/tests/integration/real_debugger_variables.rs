//! End-to-end tests of the variables of a paused program with the real debugger and the .NET SDK (specs/debugger/variables.md). They need what the tests in
//! `real_debugger.rs` need.

use rustide_debug_adapter::{DebugAdapterClient, DebugAdapterLaunchOptions, DebuggedVariable, SourceFile, VariableSetId, fixtures::FakeDebugAdapter};
use rustide_workspace::{DebugSession, DebugSessionEnd, DebugSessionEvent, DebugSessionState, DebugStepKind, PausedFrames, fixtures::plain_breakpoints};
use tempfile::TempDir;

use crate::{
    debug_session::DrivenSession,
    real_debugger::{build_program_of, launch_of},
};

/// The program that these tests debug. It is paused on [`PAUSE_LINE`]. Every property of `Slow` takes longer than the debugger waits for one.
const PROGRAM: &str = "namespace Shop.App;

internal sealed class Slow
{
    public int First { get { System.Threading.Thread.Sleep(60000); return 1; } }
    public int Second { get { System.Threading.Thread.Sleep(60000); return 2; } }
    public int Third { get { System.Threading.Thread.Sleep(60000); return 3; } }
    public int Fourth { get { System.Threading.Thread.Sleep(60000); return 4; } }
    public int Fifth { get { System.Threading.Thread.Sleep(60000); return 5; } }
    public int Broken => throw new System.InvalidOperationException();
}

internal static class Program
{
    private static int Main(string[] arguments)
    {
        int price = 21;
        byte small = 7;
        ulong large = 18446744073709551615;
        char letter = 'x';
        string name = \"pear \\\"one\\\"\";
        int[] many = new int[250];
        var slow = new Slow();
        System.Console.WriteLine(name + price + small + large + letter + many.Length + slow);
        return 3;
    }
}
";

/// The line of [`PROGRAM`], counted from one, on which it is paused.
const PAUSE_LINE: u32 = 24;

/// A program with a text that alone makes the answer about its variables longer than 16 MiB. It is paused on [`LONG_TEXT_PAUSE_LINE`].
const LONG_TEXT_PROGRAM: &str = "namespace Shop.App;

internal static class Program
{
    private static int Main(string[] arguments)
    {
        string text = new string('a', 17000000);
        int length = text.Length;
        length = Halve(length);
        System.Console.WriteLine(length);
        return 3;
    }

    private static int Halve(int length)
    {
        return length / 2;
    }
}
";

/// The line of [`LONG_TEXT_PROGRAM`], counted from one, on which it is paused. The line behind it calls `Halve`.
const LONG_TEXT_PAUSE_LINE: u32 = 8;

/// A program of these tests, paused.
pub(crate) struct PausedProgram {
    /// The session.
    pub(crate) driven: DrivenSession,
    /// The folder with the program, which is removed at the end.
    _folder: TempDir,
}

impl PausedProgram {
    /// Builds [`PROGRAM`] and lets it run to [`PAUSE_LINE`].
    ///
    /// # Errors
    ///
    /// Returns what did not work.
    fn new() -> Result<Self, String> {
        Self::of(PROGRAM, PAUSE_LINE)
    }

    /// Builds `program` and lets it run to its line `pause_line`.
    ///
    /// # Errors
    ///
    /// Returns what did not work.
    pub(crate) fn of(program: &str, pause_line: u32) -> Result<Self, String> {
        let folder = tempfile::tempdir().map_err(|error| error.to_string())?;
        let (source, assembly) = build_program_of(program, folder.path())?;
        let client = DebugAdapterClient::start(DebugAdapterLaunchOptions::from_environment());
        let mut driven = DrivenSession::start(FakeDebugAdapter::default(), client, launch_of(folder.path(), &assembly, &[]));
        let file = SourceFile { name: "Program.cs".to_owned(), path: source.to_string_lossy().into_owned() };
        let set = driven.session.set_breakpoints(file, plain_breakpoints([pause_line]));
        driven.take(set);
        let is_paused = driven.drive_until(|session| matches!(session.frames(), PausedFrames::Listed { .. }));
        if is_paused { Ok(Self { driven, _folder: folder }) } else { Err(format!("the program did not pause: {:?}", driven.session.state())) }
    }

    /// Builds `program` and lets it run until an exception that nothing handles pauses it.
    ///
    /// # Errors
    ///
    /// Returns what did not work.
    fn at_exception(program: &str) -> Result<Self, String> {
        let folder = tempfile::tempdir().map_err(|error| error.to_string())?;
        let (_, assembly) = build_program_of(program, folder.path())?;
        let client = DebugAdapterClient::start(DebugAdapterLaunchOptions::from_environment());
        let mut driven = DrivenSession::start(FakeDebugAdapter::default(), client, launch_of(folder.path(), &assembly, &[]));
        let is_paused = driven.drive_until(|session| matches!(session.frames(), PausedFrames::Listed { .. }));
        if is_paused { Ok(Self { driven, _folder: folder }) } else { Err(format!("the program did not pause: {:?}", driven.session.state())) }
    }

    /// Makes a step and returns the line of the newest frame at the pause it ends in.
    ///
    /// # Errors
    ///
    /// Returns what did not work.
    fn step(&mut self, kind: DebugStepKind) -> Result<Option<u32>, String> {
        let next_pause = self.driven.session.pause_count().saturating_add(1);
        let step = self.driven.session.step(kind).map_err(|error| error.to_string())?;
        self.driven.take(step);
        let has_ended = |session: &DebugSession| matches!(session.state(), DebugSessionState::Ended(_));
        self.driven
            .drive_until(|session| has_ended(session) || (session.pause_count() == next_pause && matches!(session.frames(), PausedFrames::Listed { .. })));
        let PausedFrames::Listed { frames, .. } = self.driven.session.frames() else { return Err(format!("no pause: {:?}", self.driven.session.state())) };
        Ok(frames.first().map(|frame| frame.line))
    }

    /// Returns the variables of the newest frame with a source.
    fn locals(&mut self) -> Result<Vec<DebuggedVariable>, String> {
        let PausedFrames::Listed { frames, .. } = self.driven.session.frames() else { return Err("the program has no frames".to_owned()) };
        let frame = frames.iter().find(|frame| frame.source.is_some()).map(|frame| frame.id).ok_or("the program has no frame")?;
        let step = self.driven.session.list_scopes(frame).map_err(|error| error.to_string())?;
        self.driven.take(step);
        self.driven.drive_until_happened(|event| matches!(event, DebugSessionEvent::ScopesListed { .. }));
        let listed_in =
            |event: &DebugSessionEvent| if let DebugSessionEvent::ScopesListed { scopes: Ok(scopes), .. } = event { Some(scopes.clone()) } else { None };
        let scopes = self.driven.events.iter().rev().find_map(listed_in);
        let set = scopes.and_then(|listed| listed.first().and_then(|scope| scope.variables)).ok_or("the frame has no variables")?;
        self.members(set, 0, 0)
    }

    /// Returns `count` of the variables of `set` after the first `first`.
    fn members(&mut self, set: VariableSetId, first: u32, count: u32) -> Result<Vec<DebuggedVariable>, String> {
        self.driven.events.clear();
        let step = self.driven.session.list_variables(set, first, count).map_err(|error| error.to_string())?;
        self.driven.take(step);
        self.driven.drive_until_happened(|event| matches!(event, DebugSessionEvent::VariablesListed { .. } | DebugSessionEvent::StateChanged));
        let listed_in =
            |event: &DebugSessionEvent| if let DebugSessionEvent::VariablesListed { variables, .. } = event { Some(variables.clone()) } else { None };
        let answer = self.driven.events.iter().find_map(listed_in);
        answer.unwrap_or_else(|| Err(format!("no answer: {:?}", self.driven.session.state())))
    }
}

/// Covers VARIABLES-005 and VARIABLES-010 with the debugger that Rustide ships: the variables of a frame come in the order of the source with the types and
/// values as the windows show them, and the members of an array in parts.
#[test]
fn list_variables_when_a_real_program_is_paused_should_tell_values_and_parts_of_members() {
    // Arrange
    let mut paused = PausedProgram::new().expect("the program pauses");

    // Act
    let locals = paused.locals().expect("the debugger lists the variables");
    let many = locals.iter().find(|variable| variable.name == "many").cloned().expect("the array is listed");
    let part = many.members.map(|set| paused.members(set, 200, 100)).expect("the array has members").expect("the debugger lists them");

    // Assert
    let told = |name: &str| locals.iter().find(|variable| variable.name == name).map(|variable| (variable.value.as_str(), variable.type_name.as_str()));
    assert_eq!(told("price"), Some(("21", "int")), "{locals:?}");
    assert_eq!(told("small"), Some(("7", "byte")));
    assert_eq!(told("large"), Some(("18446744073709551615", "ulong")));
    assert_eq!(told("letter"), Some(("120 'x'", "char")));
    assert_eq!(told("name").map(|(_, kind)| kind), Some("string"));
    assert_eq!((many.value.as_str(), many.named_count), ("{int[250]}", Some(250)));
    assert_eq!((part.len(), part.first().map(|variable| variable.name.as_str())), (50, Some("[200]")));
}

/// Covers VARIABLES-050 and VARIABLES-062 with the debugger that Rustide ships: when the properties of an object take too long, which are run when its members
/// are listed, the debugger says so. The session goes on, and the other variables can still be listed.
#[test]
fn list_variables_when_properties_take_too_long_should_keep_the_session() {
    // Arrange
    let mut paused = PausedProgram::new().expect("the program pauses");
    let locals = paused.locals().expect("the debugger lists the variables");
    let slow = locals.iter().find(|variable| variable.name == "slow").and_then(|variable| variable.members).expect("the object has members");

    // Act
    let members = paused.members(slow, 0, 100);
    let state = paused.driven.session.state().clone();
    let after = paused.locals();

    // Assert
    assert!(matches!(state, DebugSessionState::Paused { .. }), "{state:?}, {members:?}");
    assert!(members.as_ref().is_err_and(|reason| reason.contains("timed out")), "{members:?}");
    assert_eq!(after.map(|variables| variables.len()), Ok(locals.len()));
}

/// Covers DEBUGRUN-027 with the debugger that Rustide ships: while it runs properties that take very long, other variables are asked for and the user goes on.
/// What was asked is cancelled, and the program runs on to its end.
#[test]
fn resume_when_properties_are_still_run_should_let_the_program_run_to_its_end() {
    // Arrange
    let mut paused = PausedProgram::new().expect("the program pauses");
    let locals = paused.locals().expect("the debugger lists the variables");
    let members = |name: &str| locals.iter().find(|variable| variable.name == name).and_then(|variable| variable.members).expect("it has members");
    for set in [members("slow"), members("many")] {
        let step = paused.driven.session.list_variables(set, 0, 100).expect("the program is paused");
        paused.driven.take(step);
    }
    paused.driven.events.clear();

    // Act
    let step = paused.driven.session.resume().expect("the program is paused");
    paused.driven.take(step);
    let has_ended = paused.driven.drive_until(|session| matches!(session.state(), DebugSessionState::Ended(_)));

    // Assert
    assert!(has_ended, "{:?}", paused.driven.session.state());
    assert_eq!(paused.driven.session.state(), &DebugSessionState::Ended(DebugSessionEnd::Exited { exit_code: Some(3) }));
    let is_listing = |event: &DebugSessionEvent| matches!(event, DebugSessionEvent::VariablesListed { .. });
    assert!(!paused.driven.events.iter().any(is_listing), "{:?}", paused.driven.events);
}

/// Covers DEBUGRUN-027 with the debugger that Rustide ships: when a frame is left while its variables are asked for, those of the next one still come.
#[test]
fn cancel_variables_when_properties_are_still_run_should_leave_the_debugger_usable() {
    // Arrange
    let mut paused = PausedProgram::new().expect("the program pauses");
    let locals = paused.locals().expect("the debugger lists the variables");
    let slow = locals.iter().find(|variable| variable.name == "slow").and_then(|variable| variable.members).expect("the object has members");
    let step = paused.driven.session.list_variables(slow, 0, 100).expect("the program is paused");
    paused.driven.take(step);

    // Act
    paused.driven.session.cancel_variables();
    paused.driven.events.clear();
    let after = paused.locals();

    // Assert
    assert_eq!(after.map(|variables| variables.len()), Ok(locals.len()), "{:?}", paused.driven.session.state());
}

/// Covers DEBUGRUN-026 and VARIABLES-062 with the debugger that Rustide ships: a text of 17,000,000 letters in a local variable makes the answer about the
/// variables too long. The list says so in place of the variables, the session goes on, steps to the next statement and into a method, and the variables of
/// that method, which has no such text, are listed.
#[test]
fn list_variables_when_a_text_of_a_real_program_is_very_long_should_say_so_and_let_the_session_step() {
    // Arrange
    let mut paused = PausedProgram::of(LONG_TEXT_PROGRAM, LONG_TEXT_PAUSE_LINE).expect("the program pauses");

    // Act
    let too_long = paused.locals();
    let state = paused.driven.session.state().clone();
    let stepped_over = paused.step(DebugStepKind::Over);
    let stepped_into = paused.step(DebugStepKind::Into);
    let in_the_method = paused.locals();

    // Assert
    let told = too_long.map(|variables| variables.iter().map(|variable| (variable.name.clone(), variable.value.len())).collect::<Vec<_>>());
    assert!(told.as_ref().is_err_and(|reason| reason.contains("too long")), "{told:?}");
    assert!(matches!(state, DebugSessionState::Paused { .. }), "{state:?}");
    assert_eq!(stepped_over, Ok(Some(LONG_TEXT_PAUSE_LINE + 1)));
    assert!(matches!(stepped_into, Ok(Some(line)) if line > LONG_TEXT_PAUSE_LINE + 1), "{stepped_into:?}");
    let listed = in_the_method.map(|variables| variables.into_iter().map(|variable| (variable.name, variable.value)).collect::<Vec<_>>());
    assert_eq!(listed, Ok(vec![("length".to_owned(), "17000000".to_owned())]));
}

/// A program whose method `Price`, which another one calls, throws while it has two variables.
const THROWING_PROGRAM: &str = "namespace Shop.App;

internal static class Program
{
    private static int Price(string label)
    {
        string basket = label + \"s\";
        int amount = basket.Length;
        if (amount == 6) { throw new System.InvalidOperationException(basket); }
        return amount;
    }

    private static int Main(string[] arguments)
    {
        string order = \"Apple\";
        return Price(order);
    }
}
";

/// Covers DEBUGRUN-129 and DEBUGRUN-060 with the debugger that Rustide ships: at an exception that nothing handles the arguments and the local variables of
/// the call are there, also when it is not the only one with a source. The newest call is the one that throws.
#[test]
fn list_variables_when_a_real_program_throws_an_exception_that_nothing_handles_should_tell_those_of_the_call() {
    // Arrange
    let mut paused = PausedProgram::at_exception(THROWING_PROGRAM).expect("the program pauses");

    // Act
    let newest_line = if let PausedFrames::Listed { frames, .. } = paused.driven.session.frames() { frames.first().map(|frame| frame.line) } else { None };
    let locals = paused.locals().expect("the debugger lists the variables");

    // Assert
    let told = |name: &str| locals.iter().find(|variable| variable.name == name).map(|variable| variable.value.as_str());
    assert_eq!((told("label"), told("basket"), told("amount")), (Some("\"Apple\""), Some("\"Apples\""), Some("6")), "{locals:?}");
    assert_eq!(newest_line, Some(9));
}

/// Covers DEBUGRUN-129 and DEBUGRUN-126 with the debugger that Rustide ships: the same holds when the framework throws. Its calls are the newest then.
#[test]
fn list_variables_when_the_framework_throws_below_a_real_program_should_tell_those_of_the_call_with_a_source() {
    // Arrange
    let program = THROWING_PROGRAM.replace("throw new System.InvalidOperationException(basket);", "return int.Parse(basket);");
    let mut paused = PausedProgram::at_exception(&program).expect("the program pauses");

    // Act
    let is_external =
        matches!(paused.driven.session.frames(), PausedFrames::Listed { frames, .. } if frames.first().is_some_and(|frame| frame.source.is_none()));
    let locals = paused.locals().expect("the debugger lists the variables");

    // Assert
    let told = |name: &str| locals.iter().find(|variable| variable.name == name).map(|variable| variable.value.as_str());
    assert_eq!((told("label"), told("basket"), told("amount")), (Some("\"Apple\""), Some("\"Apples\""), Some("6")), "{locals:?}");
    assert!(is_external, "{:?}", paused.driven.session.frames());
}

/// A program that awaits a method which throws after it was awaited, so that the call that throws is gone when nothing handles the exception.
const AWAITING_PROGRAM: &str = "namespace Shop.App;

internal static class Program
{
    private static async System.Threading.Tasks.Task<int> Price(string label)
    {
        await System.Threading.Tasks.Task.Delay(1);
        throw new System.InvalidOperationException(label);
    }

    private static async System.Threading.Tasks.Task Main(string[] arguments)
    {
        await Price(\"Apple\");
    }
}
";

/// Covers DEBUGRUN-129 with the debugger that Rustide ships: an exception that comes out of an awaited method still has the place where it was thrown.
#[test]
fn session_when_an_awaited_method_of_a_real_program_threw_should_know_where() {
    // Act
    let paused = PausedProgram::at_exception(AWAITING_PROGRAM).expect("the program pauses");

    // Assert
    let PausedFrames::Listed { frames, .. } = paused.driven.session.frames() else { panic!("the program has no frames") };
    let newest_line = frames.iter().find(|frame| frame.source.is_some()).map(|frame| frame.line);
    assert_eq!(newest_line, Some(8), "{frames:?}");
}
