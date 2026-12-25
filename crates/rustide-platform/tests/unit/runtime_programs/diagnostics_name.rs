//! Unit tests for the names under which .NET runtimes listen.

use crate::runtime_programs::diagnostics_name::{process_of_pipe, process_of_socket};

/// Covers MEMPROF-011.
#[test]
fn process_of_pipe_when_called_should_take_only_names_of_runtimes() {
    // Arrange
    let cases = [
        ("a runtime", "dotnet-diagnostic-4242", Some(4_242)),
        ("the largest number", "dotnet-diagnostic-4294967295", Some(u32::MAX)),
        ("too large", "dotnet-diagnostic-4294967296", None),
        ("no process", "dotnet-diagnostic-0", None),
        ("no number", "dotnet-diagnostic-", None),
        ("a sign", "dotnet-diagnostic-+42", None),
        ("a minus sign", "dotnet-diagnostic--42", None),
        ("zeros before it", "dotnet-diagnostic-0042", None),
        ("other digits", "dotnet-diagnostic-４２", None),
        ("a space", "dotnet-diagnostic-42 ", None),
        ("more behind it", "dotnet-diagnostic-42-socket", None),
        ("a router", "dotnet-diagnostic-dsrouter-42", None),
        ("another beginning", "x-dotnet-diagnostic-42", None),
        ("empty", "", None),
    ];

    for (case, name, expected) in cases {
        // Act
        let process_id = process_of_pipe(name);

        // Assert
        assert_eq!(process_id, expected, "case: {case}");
    }
}

/// Covers MEMPROF-011.
#[test]
fn process_of_socket_when_called_should_take_only_names_of_runtimes() {
    // Arrange
    let cases = [
        ("a runtime", "dotnet-diagnostic-42-987654-socket", Some((42, 987_654))),
        ("the largest numbers", "dotnet-diagnostic-4294967295-18446744073709551615-socket", Some((u32::MAX, u64::MAX))),
        ("too large", "dotnet-diagnostic-42-18446744073709551616-socket", None),
        ("no start", "dotnet-diagnostic-42-socket", None),
        ("an empty start", "dotnet-diagnostic-42--socket", None),
        ("a third number", "dotnet-diagnostic-42-1-2-socket", None),
        ("another ending", "dotnet-diagnostic-42-1-other", None),
        ("zeros before it", "dotnet-diagnostic-42-01-socket", None),
        ("a folder", "dotnet-diagnostic-42/1-socket", None),
        ("empty", "", None),
    ];

    for (case, name, expected) in cases {
        // Act
        let process = process_of_socket(name);

        // Assert
        assert_eq!(process, expected, "case: {case}");
    }
}
