//! Behavior tests of the real `rustide-cli console --debugged`, whose window a debugged program moves into (DEBUGRUN-140 to DEBUGRUN-149). It runs in a console
//! without a window, and the test types and closes in place of the user.

use std::{path::Path, process::Stdio, time::Duration};

use rustide_debug_console::{ConsoleWindowOpener, MessageToConsoleHost};
use rustide_platform::hide_console_window;

use crate::{
    debugged_console::{HostedConsole, built_hook},
    rustide_cli_program::rustide_cli,
};

/// How long a window gets to close that is to stay.
const SHORT_WAIT: Duration = Duration::from_millis(500);

/// Opens the console of a host for which no program comes.
fn open_empty() -> Result<HostedConsole, String> {
    HostedConsole::open("C:\\Shop\\Shop.exe", Path::new("no-hook.dll"), None)
}

/// Covers DEBUGRUN-141 and DEBUGRUN-142: the window has the title that Rustide says, and another one from the end on. When the program has ended, it says which
/// process that was and with which code it ended, tells Rustide that it shows this, and stays until any key is pressed.
#[test]
fn main_when_the_program_has_ended_should_say_so_and_close_on_any_key() {
    for (exit_code, key, expected) in [
        (Some(3), "x", "(process 4711) has ended with exit code 3 (0x3)."),
        (Some(-1_073_741_510), "\r", "exit code -1073741510 (0xc000013a)."),
        (Some(-1), "\u{3}", "exit code -1 (0xffffffff)."),
        (None, " ", "(process 4711) has ended."),
    ] {
        // Arrange
        let mut hosted = open_empty().expect("the host greets");
        let is_titled = hosted.wait_for_drawn("C:\\Shop\\Shop.exe");
        let is_titled_early = hosted.console.drawn().contains("Rustide Debug Console");

        // Act
        for message in [MessageToConsoleHost::Running { process_id: 4711 }, MessageToConsoleHost::Ended { exit_code, closes: false }] {
            hosted.window.messages.try_send(message).expect("the window is open");
        }
        let is_told = hosted.wait_for_text(expected) && hosted.wait_for_text("Any key") && hosted.shows("Automatically close the console");
        let closed_before = hosted.console.wait(SHORT_WAIT).expect("the host can be asked");
        hosted.console.type_keys(key).expect("the console takes keys");
        let exit = hosted.wait_for_close();

        // Assert
        assert!(is_told, "{exit_code:?}: {:?}", hosted.told);
        assert_eq!((closed_before, exit), (None, Some(0)), "{exit_code:?}");
        assert!(is_titled && !is_titled_early, "the title is wrong at first: {}", hosted.console.drawn().escape_debug());
        assert!(hosted.wait_for_drawn("Rustide Debug Console"), "the title stays: {}", hosted.console.drawn().escape_debug());
    }
}

/// Covers DEBUGRUN-142: what was typed before the sentence does not count.
#[test]
fn main_when_keys_were_typed_before_the_end_should_not_take_them_for_the_answer() {
    // Arrange
    let mut hosted = open_empty().expect("the host greets");
    hosted.console.type_keys("early\r\r").expect("the console takes keys");
    // The console echoes nothing that nobody reads, so only time shows that the keys have arrived.
    let is_open = hosted.console.wait(SHORT_WAIT).expect("the host can be asked").is_none();

    // Act
    hosted.window.messages.try_send(MessageToConsoleHost::Ended { exit_code: Some(0), closes: false }).expect("the window is open");
    let is_told = hosted.wait_for_text("exit code 0");
    let closed_before_key = hosted.console.wait(SHORT_WAIT).expect("the host can be asked");
    hosted.console.type_keys("\r").expect("the console takes keys");
    let exit = hosted.wait_for_close();

    // Assert
    assert!(is_open && is_told, "{:?}", hosted.told);
    assert_eq!((closed_before_key, exit), (None, Some(0)));
}

/// Covers DEBUGRUN-143 and OPTDEBUG-033: the window closes at once when Rustide says so, when it lets go of the window, and also when the window waits for
/// a key then. A Rustide that crashes is the same to the host: its connection ends.
#[test]
fn main_when_rustide_lets_go_of_the_window_should_close_at_once() {
    for (case, ending) in [
        ("told to close", Some(MessageToConsoleHost::Ended { exit_code: Some(0), closes: true })),
        ("let go while it waits for a key", Some(MessageToConsoleHost::Ended { exit_code: Some(0), closes: false })),
        ("let go before there is a program", None),
    ] {
        // Arrange
        let mut hosted = open_empty().expect("the host greets");
        let is_told_to_close = matches!(ending, Some(MessageToConsoleHost::Ended { closes: true, .. }));

        // Act
        let is_shown = ending.is_none_or(|message| {
            hosted.window.messages.try_send(message).expect("the window is open");
            is_told_to_close || hosted.wait_for_text("Any key")
        });
        let HostedConsole { console, window, .. } = hosted;
        let kept = is_told_to_close.then_some(window);
        let exit = console.wait(Duration::from_secs(60)).expect("the host can be asked");

        // Assert
        assert!(is_shown, "case: {case}");
        assert_eq!(exit, Some(0), "case: {case}");
        drop(kept);
    }
}

/// Covers DEBUGRUN-144: started by anybody but Rustide the host has nothing to do, and says so with its exit code.
#[test]
fn main_when_rustide_has_not_started_the_host_should_fail() {
    // Arrange
    let mut command = rustide_cli();
    command.args(["console", "--debugged"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    hide_console_window(&mut command);

    // Act
    let status = command.status().expect("the program starts");

    // Assert
    assert_eq!(status.code(), Some(2));
}

/// Covers DEBUGRUN-140, DEBUGRUN-144 and DEBUGRUN-145: Rustide's opener starts the real host, and gives the program what its hook needs. The host goes with the
/// window.
#[test]
fn open_when_the_host_and_the_hook_are_there_should_return_a_window_for_a_program() {
    // Arrange
    let host = rustide_cli().get_program().into();
    let hook = built_hook().expect("the hook was built");
    let opener = ConsoleWindowOpener::new(host, hook.clone(), hide_console_window);

    // Act
    let window = opener.open("Shop.exe").expect("the window opens");
    let is_there = !window.events.is_closed();
    let environment = window.environment.clone();
    let events = window.events.clone();
    drop(window);
    while events.recv_blocking().is_ok() {}

    // Assert
    assert!(is_there, "the host went at once");
    assert!(environment.get("DOTNET_STARTUP_HOOKS").is_some_and(|hooks| hooks.starts_with(&*hook.to_string_lossy())), "{:?}", environment.keys());
    assert!(["RUSTIDE_CONSOLE_PIPE", "RUSTIDE_CONSOLE_PROCESS", "RUSTIDE_CONSOLE_SECRET"].iter().all(|name| environment.contains_key(*name)));
}
