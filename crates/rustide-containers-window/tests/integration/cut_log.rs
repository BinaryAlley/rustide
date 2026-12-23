//! Hostile-input tests for [`rustide_containers_window::register_containers_window`]: what shows of a container's log when the client prints more of
//! one of its two outputs than Rustide reads (specs/containers/containers-window.md, CONTAINERS-111 with CONTAINERS-080). Every test reads from the fake
//! client of [`ContainersShell`]; none can reach a real one.

use rustide_containers_window::{EngineLimits, fixtures::FakeEngineAnswer};

use crate::{
    containers_shell::{ContainersShell, DETAILS_STATE},
    engine_samples::{give, log_of, rows_with, sample_shell_with, show_details, show_window, text},
    hostile_input::SMALL,
};

/// The permission without which the lines of a log are withheld from an agent (CONTAINERS-103).
const READ: &str = "Read Container Contents";

/// What the last row of a log says that is longer than Rustide reads (CONTAINERS-111).
const LOG_TOO_LONG: &str = "The log is longer than Rustide reads.";

/// The one line that the sample container wrote to its error output, before it wrote anything else.
const WARNING: &str = "warning: sample settings in use";

/// How many lines the sample container wrote to the output that is longer than Rustide reads.
const LINE_COUNT: usize = 2_000;

/// Returns what the client prints as a long output of a log: [`LINE_COUNT`] lines, more than [`SMALL`] bytes.
fn long_log() -> String {
    let written: Vec<String> = (0..LINE_COUNT).map(|index| format!("sample log line {index}")).collect();
    let lines: Vec<&str> = written.iter().map(String::as_str).collect();
    log_of(&lines)
}

/// Shows the log of the sample container `web-shop` as the user does, and returns the texts of its rows as an agent reads them that may read the contents
/// of containers.
#[track_caller]
fn shown_log(shell: &ContainersShell) -> Vec<String> {
    show_window(shell);
    show_details(shell, "containers.select-container", &[("container", "web-shop")]);
    show_details(shell, "containers.show-logs", &[]);
    rows_with(shell, &[READ], DETAILS_STATE).iter().map(|row| text(row, "/text")).collect()
}

/// Covers CONTAINERS-111 (with CONTAINERS-080): when the output of a log is longer than Rustide reads, the log is not thrown away, and of each of the two
/// outputs only the line at which reading stopped is left out. Today the whole error output is thrown away as soon as the output goes beyond its limit, so
/// a line that the container wrote to its error output long before is gone.
#[test]
fn show_logs_when_the_output_is_longer_than_the_limit_should_keep_the_lines_of_the_error_output() {
    // Arrange
    let shell = sample_shell_with(EngineLimits { output_bytes: SMALL, ..EngineLimits::default() });
    // The fake client writes its error output first and whole, and does not end by itself, so the line is there when reading of the output stops.
    give(&shell, "container logs", FakeEngineAnswer::printing(long_log()).with_error_output(log_of(&[WARNING])).held());

    // Act
    let shown = shown_log(&shell);

    // Assert
    assert!(long_log().len() > SMALL);
    assert!(shown.iter().any(|line| line == "sample log line 0"), "the beginning of the output does not show among the {} rows", shown.len());
    assert_eq!(shown.last().map(String::as_str), Some(LOG_TOO_LONG));
    assert!(shown.iter().any(|line| line == WARNING), "the line of the error output does not show among the {} rows", shown.len());
}

/// Covers CONTAINERS-111 (with CONTAINERS-080): a log whose error output is longer than Rustide reads is not thrown away either: its beginning shows, and
/// the last row says that there is more.
#[test]
fn show_logs_when_the_error_output_is_longer_than_the_limit_should_show_its_beginning_and_say_so() {
    // Arrange
    let shell = sample_shell_with(EngineLimits { error_bytes: SMALL, ..EngineLimits::default() });
    give(&shell, "container logs", FakeEngineAnswer::printing("").with_error_output(long_log()).held());

    // Act
    let shown = shown_log(&shell);

    // Assert
    assert!(long_log().len() > SMALL);
    assert_eq!(shown.first().map(String::as_str), Some("sample log line 0"));
    assert_eq!(shown.last().map(String::as_str), Some(LOG_TOO_LONG));
    assert!(shown.len() > 2 && shown.len() < LINE_COUNT, "{} of {LINE_COUNT} lines show", shown.len());
}
