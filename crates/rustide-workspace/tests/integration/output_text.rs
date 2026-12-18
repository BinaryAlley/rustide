//! Integration tests for [`OutputText`].

use std::{iter, path::PathBuf, thread};

use rustide_workspace::{FilePlace, OutputEntry, OutputLimits, OutputMessage, OutputSnapshot, OutputText, Severity};

/// Returns the entry that a tool's plain `text` is written as.
fn plain(text: impl Into<String>) -> OutputEntry {
    OutputEntry { text: text.into(), project_number: None, message: None }
}

/// Returns an output without the limits playing a part.
fn output() -> OutputText {
    OutputText::new(OutputLimits::default())
}

/// Returns the text of every line of `snapshot`.
fn lines(snapshot: &OutputSnapshot) -> Vec<String> {
    (0..snapshot.line_count()).filter_map(|index| snapshot.line(index)).map(|line| line.text.to_owned()).collect()
}

/// Covers OUTPUT-045: line breaks may be LF, CRLF or CR, also mixed. A break at the end ends the last line and starts no further one.
#[test]
fn append_when_text_has_line_breaks_should_split_it_into_lines() {
    // Arrange
    let cases: [(&str, &[&str]); 8] = [
        ("one", &["one"]),
        ("", &[""]),
        ("one\ntwo", &["one", "two"]),
        ("one\r\ntwo\rthree\nfour", &["one", "two", "three", "four"]),
        ("one\n", &["one"]),
        ("one\r\n", &["one"]),
        ("\n\n", &["", ""]),
        ("one\r\r\ntwo", &["one", "", "two"]),
    ];

    for (text, expected) in cases {
        let output = output();

        // Act
        output.append([plain(text)]);

        // Assert
        assert_eq!(lines(&output.snapshot()), expected, "text: {text:?}");
    }
}

/// Covers BUILD-046: every line of a project starts with the project's number and ">", also each line of one text.
#[test]
fn append_when_the_text_belongs_to_a_project_should_start_each_line_with_its_number() {
    // Arrange
    let output = output();

    // Act
    output.append([OutputEntry { project_number: Some(12), ..plain("one\ntwo") }, plain("restored")]);

    // Assert
    let snapshot = output.snapshot();
    assert_eq!(lines(&snapshot), ["12>one", "12>two", "restored"]);
    let numbers: Vec<Option<u32>> = (0..3).filter_map(|index| snapshot.line(index)).map(|line| line.project_number).collect();
    assert_eq!(numbers, [Some(12), Some(12), None]);
}

/// Covers OUTPUT-051: a message of several lines has its place on each of them.
#[test]
fn append_when_the_text_is_a_message_should_keep_it_on_each_line() {
    // Arrange
    let output = output();
    let place = FilePlace { path: PathBuf::from("/shop/Customer.cs"), line: 3, column: Some(23) };
    let message = OutputMessage { severity: Severity::Error, place: Some(place) };

    // Act
    output.append([plain("before"), OutputEntry { message: Some(message.clone()), ..plain("first\nsecond") }, plain("after")]);

    // Assert
    let snapshot = output.snapshot();
    let messages: Vec<Option<OutputMessage>> = (0..4).filter_map(|index| snapshot.line(index)).map(|line| line.message.cloned()).collect();
    assert_eq!(messages, [None, Some(message.clone()), Some(message), None]);
}

/// Covers OUTPUT-045: color and cursor sequences for a terminal go; tabs, other control characters and broken sequences stay for the view to show.
#[test]
fn append_when_text_was_written_for_a_terminal_should_drop_its_sequences_only() {
    // Arrange
    let cases = [
        ("a color", "\u{1b}[31mred\u{1b}[0m", "red"),
        ("several parameters", "\u{1b}[1;38;5;196mred\u{1b}[m", "red"),
        ("cursor movement and erasing", "10%\u{1b}[2K\u{1b}[1G20%", "10%20%"),
        ("a private mode", "\u{1b}[?25lhidden\u{1b}[?25h", "hidden"),
        ("a window title ended by a bell", "\u{1b}]0;title\u{7}text", "text"),
        ("a link ended by a string terminator", "\u{1b}]8;;https://example.com\u{1b}\\link\u{1b}]8;;\u{1b}\\", "link"),
        ("a tab and other control characters", "a\tb\u{0}c\u{8}d", "a\tb\u{0}c\u{8}d"),
        ("wide characters around a sequence", "é\u{1b}[31m𝄞", "é𝄞"),
        ("no sequence at all", "array[31m] = 5", "array[31m] = 5"),
    ];

    for (case, text, expected) in cases {
        let output = output();

        // Act
        output.append([plain(text)]);

        // Assert
        assert_eq!(lines(&output.snapshot()), [expected], "case: {case}");
    }
}

/// Covers OUTPUT-042 for the number of lines: the last ones stay, and the first line says how many are missing.
#[test]
fn append_when_the_line_limit_is_passed_should_drop_the_oldest_lines_and_say_how_many() {
    // Arrange
    let limits = OutputLimits { maximum_line_count: 1_000, ..OutputLimits::default() };
    let output = OutputText::new(limits);
    let written = 25_000_u64;

    for number in 0..written {
        // Act
        output.append([plain(format!("line {number}"))]);
    }

    // Assert
    let snapshot = output.snapshot();
    let shown = lines(&snapshot);
    let (notice, kept) = shown.split_first().expect("the last lines are kept");
    let removed = snapshot.removed_line_count();
    assert!(removed > 0 && kept.len() <= 1_000, "kept: {}, removed: {removed}", kept.len());
    assert!(kept.len() >= 500, "blocks are removed, not nearly everything: {}", kept.len());
    assert_eq!(removed + u64::try_from(kept.len()).expect("a length fits"), written);
    assert!(notice.contains(&removed.to_string()), "unexpected notice: {notice}");
    assert_eq!(kept.first().map(String::as_str), Some(format!("line {removed}").as_str()));
    assert_eq!(kept.last().map(String::as_str), Some("line 24999"));
}

/// Covers OUTPUT-042 for the size, with lines of very different lengths.
#[test]
fn append_when_the_size_limit_is_passed_should_keep_less_than_it_allows() {
    // Arrange
    let limits = OutputLimits { maximum_byte_count: 100_000, ..OutputLimits::default() };
    let output = OutputText::new(limits);

    for number in 0..2_000 {
        // Act
        output.append([plain("é".repeat(number % 100))]);
    }

    // Assert
    let snapshot = output.snapshot();
    let kept: usize = lines(&snapshot).iter().skip(1).map(String::len).sum();
    assert!(snapshot.removed_line_count() > 0);
    assert!((1..=100_000).contains(&kept), "kept {kept} bytes");
}

/// Covers OUTPUT-042 and OUTPUT-043: one line larger than all that may be kept does not break the limit, and the lines after it are kept.
#[test]
fn append_when_one_line_is_larger_than_the_limit_should_go_on_with_the_lines_after_it() {
    // Arrange
    let limits = OutputLimits { maximum_byte_count: 1_000, ..OutputLimits::default() };
    let output = OutputText::new(limits);

    // Act
    output.append([plain("before"), plain("x".repeat(1_000_000)), plain("after")]);

    // Assert
    let snapshot = output.snapshot();
    let shown = lines(&snapshot);
    assert_eq!(shown.last().map(String::as_str), Some("after"));
    assert!(shown.iter().map(String::len).sum::<usize>() < 2_000, "the huge line is still there");
    assert!(snapshot.removed_line_count() > 0);
}

/// Covers AGENTS.md rule 25: what is shown stays as it was while text goes on arriving.
#[test]
fn snapshot_when_the_output_changes_later_should_stay_as_it_was() {
    // Arrange
    let output = output();
    output.append([plain("one"), plain("two")]);

    // Act
    let snapshot = output.snapshot();

    // Assert
    output.append([plain("three")]);
    output.clear();
    output.append([plain("four")]);
    assert_eq!(lines(&snapshot), ["one", "two"]);
    assert_eq!(lines(&output.snapshot()), ["four"]);
}

/// Covers BUILDBASE-030: a snapshot shares the text with the output, however much there is, instead of copying it.
#[test]
fn snapshot_when_taken_again_should_share_the_earlier_lines() {
    // Arrange
    let output = output();
    output.append((0..100_000).map(|number| plain(format!("line {number}"))));
    let first = output.snapshot();
    output.append([plain("one more")]);

    // Act
    let second = output.snapshot();

    // Assert
    assert_eq!(second.line_count(), first.line_count() + 1);
    for index in [0, 1, 50_000] {
        let pointers = [&first, &second].map(|snapshot| snapshot.line(index).map(|line| line.text.as_ptr()));
        assert_eq!(pointers[0], pointers[1], "line {index} was copied");
    }
}

#[test]
fn clear_when_lines_were_removed_before_should_start_from_nothing() {
    // Arrange
    let output = OutputText::new(OutputLimits { maximum_line_count: 10, ..OutputLimits::default() });
    output.append((0..100).map(|number| plain(number.to_string())));

    // Act
    output.clear();

    // Assert
    let snapshot = output.snapshot();
    assert_eq!((snapshot.line_count(), snapshot.removed_line_count()), (0, 0));
    assert_eq!(snapshot.line(0).map(|line| line.text.to_owned()), None);
}

/// Covers OUTPUT-041: however much arrives, one signal waits for whoever takes the text over.
#[test]
fn changes_when_much_is_appended_before_anyone_listens_should_signal_once() {
    // Arrange
    let output = output();
    let changes = output.changes();
    let writers: Vec<_> = (0..4)
        .map(|writer| {
            let written = output.clone();
            thread::spawn(move || (0..1_000).for_each(|number| written.append([plain(format!("{writer}:{number}"))])))
        })
        .collect();
    for writer in writers {
        writer.join().expect("appending does not panic");
    }

    // Act
    let signal_count = iter::from_fn(|| changes.try_recv().ok()).count();

    // Assert
    assert_eq!(signal_count, 1);
    assert_eq!(output.snapshot().line_count(), 4_000);
    output.append([plain("later")]);
    assert_eq!(changes.try_recv(), Ok(()), "a change after the signal was taken signals again");
}

/// Covers BUILDBASE-025: the lines of one writer stay in order when others write at the same time.
#[test]
fn append_when_several_threads_write_should_keep_each_ones_order() {
    // Arrange
    let output = output();
    let writers: Vec<_> = (1..=4_u32)
        .map(|project| {
            let written = output.clone();
            // Act
            thread::spawn(move || (0..500).for_each(|number| written.append([OutputEntry { project_number: Some(project), ..plain(number.to_string()) }])))
        })
        .collect();
    for writer in writers {
        writer.join().expect("appending does not panic");
    }

    // Assert
    let shown = lines(&output.snapshot());
    for project in 1..=4 {
        let prefix = format!("{project}>");
        let numbers: Vec<usize> = shown.iter().filter_map(|line| line.strip_prefix(&prefix)).filter_map(|number| number.parse().ok()).collect();
        assert!(numbers.iter().copied().eq(0..500), "project {project}: {numbers:?}");
    }
}
