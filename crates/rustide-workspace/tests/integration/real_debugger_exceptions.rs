//! End-to-end tests of the exceptions that the user chose to pause at, with the real debugger and the .NET SDK (specs/debugger/running-and-stepping.md,
//! DEBUGRUN-065, DEBUGRUN-067 and DEBUGRUN-125). They need what the tests in `real_debugger.rs` need.

use std::path::Path;

use rustide_debug_adapter::{
    DebugAdapterClient, DebugAdapterLaunchOptions, ExceptionBreakMode, ExceptionBreaks, ExceptionSelection, PauseReason, fixtures::FakeDebugAdapter,
};
use rustide_workspace::{DebugSession, DebugSessionEnd, DebugSessionState, PausedFrames};
use tempfile::TempDir;

use crate::{
    debug_session::DrivenSession,
    real_debugger::{build_program_of, launch_of},
};

/// The program that these tests debug. Without an argument it throws and catches four exceptions one after the other; with one, a task throws an exception
/// that only the framework catches.
const PROGRAM: &str = "namespace Shop.App;

internal class CartException : System.Exception { }

internal sealed class EmptyCartException : CartException { }

internal static class Program
{
    private static void Try(System.Action action)
    {
        try { action(); }
        catch (System.Exception) { }
    }

    private static void Main(string[] arguments)
    {
        if (arguments.Length > 0)
        {
            var task = System.Threading.Tasks.Task.Run(() => { throw new CartException(); });
            while (!task.IsCompleted) { System.Threading.Thread.Sleep(10); }
            return;
        }
        Try(() => throw new CartException());
        Try(() => throw new EmptyCartException());
        Try(() => int.Parse(\"x\"));
        Try(() => throw new CartException());
    }
}
";

/// The exceptions at which a session paused, each with its type and why the debugger paused at it.
type Pauses = Vec<(String, ExceptionBreakMode)>;

/// Returns the selection of the types `names` and no other.
fn only(names: &[&str]) -> ExceptionSelection {
    ExceptionSelection::Only(names.iter().map(|name| (*name).to_owned()).collect())
}

/// Returns the selection of every type but `names`.
fn all_but(names: &[&str]) -> ExceptionSelection {
    ExceptionSelection::AllBut(names.iter().map(|name| (*name).to_owned()).collect())
}

/// Returns the choice to pause at `thrown` where they are thrown, and at no exception that only the framework handles.
const fn at_thrown(thrown: ExceptionSelection) -> ExceptionBreaks {
    ExceptionBreaks { thrown, unhandled_by_user: ExceptionSelection::None }
}

/// Builds [`PROGRAM`] and returns the folder that holds it.
///
/// # Errors
///
/// Returns why there is no folder, or why the program could not be built.
fn built_program() -> Result<TempDir, String> {
    let folder = tempfile::tempdir().map_err(|error| error.to_string())?;
    build_program_of(PROGRAM, folder.path())?;
    Ok(folder)
}

/// Debugs the program in `folder` with `arguments` to its end, pausing at `breaks`, and lets it run on after each pause. After the first pause it pauses at
/// `later` instead, if there is such a choice. Returns the exceptions at which it paused.
fn pauses_of(folder: &Path, arguments: &[&str], breaks: ExceptionBreaks, later: Option<ExceptionBreaks>) -> Pauses {
    let client = DebugAdapterClient::start(DebugAdapterLaunchOptions::from_environment());
    let launch = launch_of(folder, &folder.join("bin/Debug/net11.0/Shop.App.dll"), arguments);
    let mut driven = DrivenSession::start(FakeDebugAdapter::default(), client, launch);
    let set = driven.session.set_exception_breaks(breaks);
    driven.take(set);
    let (mut pauses, mut changed) = (Pauses::new(), later);
    loop {
        let seen = u64::try_from(pauses.len()).unwrap_or(u64::MAX);
        let is_next = |session: &DebugSession| session.pause_count() > seen && session.exception().is_some();
        driven.drive_until(|session| matches!(session.state(), DebugSessionState::Ended(_)) || is_next(session));
        let Some(thrown) = driven.session.exception().cloned() else { break };
        pauses.push((thrown.details.full_type_name, thrown.break_mode));
        if let Some(other) = changed.take() {
            let step = driven.session.set_exception_breaks(other);
            driven.take(step);
        }
        if let Ok(step) = driven.session.resume() {
            driven.take(step);
        }
    }
    assert!(matches!(driven.session.state(), DebugSessionState::Ended(_)), "the program came to its end: {:?}", driven.events);
    assert!(driven.wait_until_debugger_is_gone(), "the test does not end before the debugger's process is gone (DEBUGRUN-029)");
    pauses
}

/// Covers DEBUGRUN-065 with the debugger that Rustide ships: a program that handles its exceptions pauses where one of a chosen type is thrown, also by the
/// framework, and at no other type, nor at one derived from it. Without a choice it does not pause.
#[test]
fn set_exception_breaks_when_a_real_program_throws_should_pause_at_exactly_the_chosen_types() {
    // Arrange
    const CART: &str = "Shop.App.CartException";
    const EMPTY: &str = "Shop.App.EmptyCartException";
    const FORMAT: &str = "System.FormatException";
    let folder = built_program().expect("the program is built");
    let cases: [(ExceptionSelection, &[&str]); 5] = [
        (ExceptionSelection::None, &[]),
        (only(&[CART]), &[CART, CART]),
        (only(&[EMPTY, FORMAT]), &[EMPTY, FORMAT]),
        (all_but(&[CART]), &[EMPTY, FORMAT]),
        (ExceptionSelection::All, &[CART, EMPTY, FORMAT, CART]),
    ];

    for (thrown, expected) in cases {
        // Act
        let pauses = pauses_of(folder.path(), &[], at_thrown(thrown.clone()), None);

        // Assert
        let expected: Pauses = expected.iter().map(|name| ((*name).to_owned(), ExceptionBreakMode::Always)).collect();
        assert_eq!(pauses, expected, "chosen: {thrown:?}");
    }
}

/// Covers DEBUGRUN-065 with the debugger that Rustide ships: a choice that changes while the program is paused holds from then on, both ways.
#[test]
fn set_exception_breaks_when_the_choice_changes_during_a_real_session_should_follow_it_at_once() {
    // Arrange
    let folder = built_program().expect("the program is built");
    let cart = || at_thrown(only(&["Shop.App.CartException"]));

    // Act
    let no_longer = pauses_of(folder.path(), &[], cart(), Some(at_thrown(ExceptionSelection::None)));
    let another = pauses_of(folder.path(), &[], cart(), Some(at_thrown(only(&["System.FormatException"]))));

    // Assert
    let names = |pauses: Pauses| pauses.into_iter().map(|(name, _)| name).collect::<Vec<_>>();
    assert_eq!(names(no_longer), ["Shop.App.CartException"]);
    assert_eq!(names(another), ["Shop.App.CartException", "System.FormatException"]);
}

/// A program that ends by an exception whose text alone makes the debugger's answer longer than 16 MiB.
const LONG_TEXT_PROGRAM: &str = "namespace Shop.App;

internal static class Program
{
    private static int Main(string[] arguments)
    {
        throw new System.InvalidOperationException(new string('a', 17000000));
    }
}
";

/// Covers DEBUGRUN-125 and DEBUGRUN-026 with the debugger that Rustide ships: an exception with a text of 17,000,000 letters that nothing handles pauses the
/// program as every other does. The session says that the text is too long to show, and the program runs on to its end, of which no exit code 0 is told
/// (DEBUGRUN-063).
#[test]
fn session_when_the_text_of_an_exception_of_a_real_program_is_very_long_should_say_so_and_go_on() {
    // Arrange
    let folder = tempfile::tempdir().expect("there is a folder");
    let (_, assembly) = build_program_of(LONG_TEXT_PROGRAM, folder.path()).expect("the program is built");
    let client = DebugAdapterClient::start(DebugAdapterLaunchOptions::from_environment());

    // Act
    let mut driven = DrivenSession::start(FakeDebugAdapter::default(), client, launch_of(folder.path(), &assembly, &[]));
    let has_ended = |session: &DebugSession| matches!(session.state(), DebugSessionState::Ended(_));
    driven.drive_until(|session| has_ended(session) || (session.untold_exception().is_some() && matches!(session.frames(), PausedFrames::Listed { .. })));
    let is_at_an_exception = matches!(driven.session.state(), DebugSessionState::Paused { reason: PauseReason::Exception, .. });
    let untold = driven.session.untold_exception().map(ToOwned::to_owned);
    let resuming = driven.session.resume().map(|step| driven.take(step));
    driven.drive_until(has_ended);
    let end = driven.session.state().clone();
    let is_gone = driven.wait_until_debugger_is_gone();

    // Assert
    assert_eq!((is_at_an_exception, untold.as_deref()), (true, Some("The text of the exception is too long to show.")));
    assert_eq!((resuming, is_gone), (Ok(()), true));
    assert_eq!(end, DebugSessionState::Ended(DebugSessionEnd::Exited { exit_code: None }));
}

/// Covers DEBUGRUN-067 with the debugger that Rustide ships: an exception that only the framework handles pauses the program, unless its type is one to go on
/// at, and one that code of the user handles does not.
#[test]
fn set_exception_breaks_when_only_the_framework_handles_an_exception_should_pause_unless_the_type_continues() {
    // Arrange
    let folder = built_program().expect("the program is built");
    let unhandled_by_user = |selection| ExceptionBreaks { thrown: ExceptionSelection::None, unhandled_by_user: selection };

    // Act
    let handled_by_user = pauses_of(folder.path(), &[], unhandled_by_user(ExceptionSelection::All), None);
    let paused = pauses_of(folder.path(), &["task"], unhandled_by_user(ExceptionSelection::All), None);
    let continued = pauses_of(folder.path(), &["task"], unhandled_by_user(all_but(&["Shop.App.CartException"])), None);

    // Assert
    assert_eq!(handled_by_user, []);
    assert_eq!(paused, [("Shop.App.CartException".to_owned(), ExceptionBreakMode::UserUnhandled)]);
    assert_eq!(continued, []);
}
