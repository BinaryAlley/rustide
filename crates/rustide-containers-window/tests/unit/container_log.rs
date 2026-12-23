//! Unit tests for reading the client's log of a container (CONTAINERS-080, CONTAINERS-111, CONTAINERS-113).

use crate::{
    clean_text::LONG_LINE_LIMIT,
    container_log::{TOO_LONG_NOTICE, read_log},
    fixtures::log_line,
};

/// Returns the lines of `rows`.
fn lines(rows: &[Vec<String>]) -> Vec<&str> {
    rows.iter().filter_map(|row| row.first().map(String::as_str)).collect()
}

/// Covers CONTAINERS-080: the two outputs in one order by time, shown without the time.
#[test]
fn read_log_when_both_outputs_have_lines_should_put_them_into_one_order_by_time_and_leave_the_time_out() {
    // Arrange
    let output = [log_line(1, "starting"), log_line(3, "listening on port 80"), log_line(5, "request served")].concat();
    let error_output = [log_line(2, "warning: no settings file"), log_line(4, "warning: slow request")].concat();

    // Act
    let log = read_log(output.as_bytes(), error_output.as_bytes(), false);

    // Assert
    assert_eq!(lines(&log.rows), ["starting", "warning: no settings file", "listening on port 80", "warning: slow request", "request served"]);
    assert!(!log.has_more);
}

/// Covers CONTAINERS-080: at the same time the output comes first, and each output keeps its own order.
#[test]
fn read_log_when_lines_have_the_same_time_should_keep_the_order_of_each_output() {
    // Arrange
    let output = [log_line(1, "first"), log_line(1, "second")].concat();
    let error_output = [log_line(1, "third"), log_line(0, "before all")].concat();

    // Act
    let log = read_log(output.as_bytes(), error_output.as_bytes(), false);

    // Assert
    assert_eq!(lines(&log.rows), ["before all", "first", "second", "third"]);
}

/// Covers CONTAINERS-112: a line without a time stays behind the line before it, and an empty text is an empty row.
#[test]
fn read_log_when_a_line_has_no_time_should_keep_it_behind_the_line_before_it() {
    // Arrange
    let output = format!("no time at all\n{}  indented continuation\n{}", log_line(2, "second"), "2026-12-22T10:00:03.000000000Z\n");
    let error_output = log_line(1, "first");

    // Act
    let log = read_log(output.as_bytes(), error_output.as_bytes(), false);

    // Assert
    assert_eq!(lines(&log.rows), ["no time at all", "first", "second", "  indented continuation", ""]);
}

/// Covers CONTAINERS-112 and CONTAINERS-113: wrong bytes are replaced, every line is cleaned, and a long line is cut.
#[test]
fn read_log_when_lines_are_hostile_should_clean_each_line() {
    // Arrange
    let long_text = "x".repeat(LONG_LINE_LIMIT + 1);
    let mut output = log_line(1, "\u{1b}[32mok\u{1b}[0m\tdone\u{202e}").into_bytes();
    output.extend_from_slice(b"2026-12-22T10:00:02.000000000Z bad \xff byte\r\n");
    output.extend_from_slice(log_line(3, &long_text).as_bytes());

    // Act
    let log = read_log(&output, b"", false);

    // Assert
    assert_eq!(lines(&log.rows), ["ok done", "bad \u{fffd} byte", format!("{}...", "x".repeat(LONG_LINE_LIMIT)).as_str()]);
}

/// Covers CONTAINERS-080 and CONTAINERS-111.
#[test]
fn read_log_when_there_is_nothing_or_the_client_was_cut_off_should_be_empty_or_end_with_the_notice() {
    // Arrange
    let output = [log_line(1, "whole line"), "2026-12-22T10:00:02.000000000Z cut of".to_owned()].concat();

    // Act
    let empty = read_log(b"", b"", false);
    let cut = read_log(output.as_bytes(), b"", true);

    // Assert
    assert!(empty.rows.is_empty() && !empty.has_more);
    assert_eq!(lines(&cut.rows), ["whole line", TOO_LONG_NOTICE]);
    assert!(cut.has_more);
}

/// Covers CONTAINERS-111: the line at which reading stopped is left out of each output, wherever in the line that was, so that half a time never counts as
/// a time and half a line never as a line.
#[test]
fn read_log_when_the_client_was_cut_off_inside_a_line_should_leave_that_line_out() {
    // Arrange
    let cases = [
        ("inside the date", "2026-12-"),
        ("inside the time", "2026-12-22T10:00:00.0000"),
        ("behind the time", "2026-12-22T10:00:00.000000000Z"),
        ("inside the text", "2026-12-22T10:00:00.000000000Z cut of"),
        ("in a line without a time", "cut of"),
    ];

    for (case, last) in cases {
        let output = [log_line(1, "first"), log_line(3, "third"), last.to_owned()].concat();
        let error_output = [log_line(2, "second"), last.to_owned()].concat();

        // Act
        let log = read_log(output.as_bytes(), error_output.as_bytes(), true);

        // Assert
        assert_eq!(lines(&log.rows), ["first", "second", "third", TOO_LONG_NOTICE], "case: {case}");
        assert!(log.has_more, "case: {case}");
    }
}

/// Covers CONTAINERS-111: a last line that its line break ends is whole, and an output that is nothing but half a line gives no row.
#[test]
fn read_log_when_the_client_was_cut_off_at_the_end_of_a_line_should_keep_every_line() {
    // Arrange
    let output = [log_line(1, "first"), log_line(2, "second")].concat();

    // Act
    let whole = read_log(output.as_bytes(), b"", true);
    let half_a_line = read_log(b"2026-12-22T10:00:01.000000000Z cut of", b"", true);

    // Assert
    assert_eq!(lines(&whole.rows), ["first", "second", TOO_LONG_NOTICE]);
    assert_eq!(lines(&half_a_line.rows), [TOO_LONG_NOTICE]);
}

/// Covers CONTAINERS-080 and CONTAINERS-111: a last line without a line break is a line like any other while the client was not cut off.
#[test]
fn read_log_when_nothing_was_cut_off_should_keep_a_last_line_without_a_line_break() {
    // Arrange
    let output = [log_line(1, "first"), "2026-12-22T10:00:02.000000000Z second".to_owned()].concat();

    // Act
    let log = read_log(output.as_bytes(), b"last words", false);

    // Assert
    assert_eq!(lines(&log.rows), ["last words", "first", "second"]);
    assert!(!log.has_more);
}
