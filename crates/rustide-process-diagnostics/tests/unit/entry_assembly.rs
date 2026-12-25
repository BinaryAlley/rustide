//! Unit tests for [`entry_assembly_file`](crate::entry_assembly_file).

use std::time::Duration;

use crate::{
    entry_assembly::file_of,
    fixtures::{FakeMeasuredProcess, FakeRuntimeAnswer},
    runtime_access::AccessLimits,
};

/// What the command line of the program has, which can be secret.
const COMMAND_LINE: &str = "dotnet app.dll --password Quokka";

/// Returns `value` as the protocol writes a text: its length with the zero at its end, and that.
fn text(value: &str) -> Vec<u8> {
    let units = value.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let count = u32::try_from(units.len()).expect("a test has short texts");
    count.to_le_bytes().into_iter().chain(units.into_iter().flat_map(u16::to_le_bytes)).collect()
}

/// Returns the message with the command `command` of a runtime and with `payload`.
fn message(command: u8, payload: &[u8]) -> Vec<u8> {
    let size = u16::try_from(20 + payload.len()).expect("a test has short messages");
    [&b"DOTNET_IPC_V1\0"[..], &size.to_le_bytes(), &[0xFF, command, 0, 0], payload].concat()
}

/// Returns the answer of a runtime whose program has the entry assembly that `name` is the text of.
fn answer(name: &[u8]) -> Vec<u8> {
    message(0, &[&[7; 24][..], &text(COMMAND_LINE), &text("Windows"), &text("x64"), name, &text("11.0.1")].concat())
}

/// Asks the runtime of a process that does `behavior`, and returns what it says with what it was asked.
fn ask(behavior: FakeRuntimeAnswer) -> (Option<String>, Vec<Vec<u8>>) {
    let process = FakeMeasuredProcess::with_answers([behavior]);
    let wait = Duration::from_millis(5);
    let limits = AccessLimits { retry_interval: wait, longest_read: wait, stopping_limit: wait };
    let name = file_of(&process, limits, Duration::from_millis(50));
    (name, process.requests())
}

/// Covers MEMPROF-011: a program that was started with `dotnet app.dll` is known by its own file.
#[test]
fn file_of_when_the_runtime_answers_should_return_the_file_of_the_program() {
    // Arrange
    let long = "x".repeat(10_000);
    let cases = [
        ("a name", text("Shop.Größe"), Some("Shop.Größe.dll".to_owned())),
        ("a name that would begin a new line", text("Shop\n\u{7}App"), Some("Shop\u{FFFD}\u{FFFD}App.dll".to_owned())),
        ("a very long name", text(&long), Some(format!("{}\u{2026}.dll", "x".repeat(4_095)))),
        ("an empty name", text(""), None),
        ("no name", 0_u32.to_le_bytes().to_vec(), None),
    ];

    for (case, name, expected) in cases {
        // Act
        let (found, requests) = ask(FakeRuntimeAnswer::SendsAndCloses(answer(&name)));

        // Assert
        assert_eq!(found, expected, "case: {case}");
        // The command with the number 4 of the set for processes, which has no fields.
        assert_eq!(requests, [[&b"DOTNET_IPC_V1\0"[..], &[20, 0, 4, 4, 0, 0]].concat()], "case: {case}");
    }
}

/// Covers MEMPROF-011 and MEMPROF-124: the list has the name `dotnet` then, and is not kept waiting.
#[test]
fn file_of_when_the_runtime_does_not_tell_should_return_none() {
    // Arrange
    let whole = answer(&text("Shop"));
    let endless = message(0, &[&[7; 24][..], &u32::MAX.to_le_bytes(), &[1; 100]].concat());
    let cases = [
        ("nobody listens", FakeRuntimeAnswer::NotListening),
        ("it says nothing", FakeRuntimeAnswer::Silent),
        ("it does not know the command", FakeRuntimeAnswer::SendsAndCloses(message(0xFF, &0x8013_1385_u32.to_le_bytes()))),
        ("random bytes", FakeRuntimeAnswer::Sends(vec![0xA5; 4_096])),
        ("a text that is longer than the answer", FakeRuntimeAnswer::Sends(endless)),
        ("half of the answer", FakeRuntimeAnswer::Sends(whole[..whole.len() / 2].to_vec())),
        ("half of the answer, and the end", FakeRuntimeAnswer::SendsAndCloses(whole[..whole.len() / 2].to_vec())),
    ];

    for (case, behavior) in cases {
        // Act
        let (found, _) = ask(behavior);

        // Assert
        assert_eq!(found, None, "case: {case}");
    }
}
