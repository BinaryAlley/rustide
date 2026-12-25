//! Unit tests for [`SearchableText`].

use proptest::{prelude::*, test_runner::TestCaseError};
use rustide_editor::TextMarks;
use rustide_text::{Bias, ByteOffset, LineIndex, TextError, TextVersion};
use rustide_user_interface::{MarkedText as _, OutputPlace};
use rustide_workspace::{OutputEntry, OutputLimits, OutputSnapshot, OutputText};

use crate::searchable_text::SearchableText;

/// The output that the lines are from.
const BUILD: Option<&str> = Some("Build");

/// Something that happens to an output.
#[derive(Debug, Clone)]
enum Step {
    /// These lines are written.
    Write(Vec<String>),
    /// This is written as a program does, whose lines can go on.
    WriteOn(String),
    /// It is emptied.
    Empty,
    /// The text follows it.
    Follow,
}

/// Returns an output that keeps at most `limit` lines and holds `lines`.
fn output_of(lines: &[&str], limit: usize) -> OutputText {
    let output = OutputText::new(OutputLimits { maximum_line_count: limit, maximum_byte_count: usize::MAX });
    write(&output, lines);
    output
}

/// Writes `lines` to `output`.
fn write<T: AsRef<str>>(output: &OutputText, lines: &[T]) {
    output.append(lines.iter().map(|line| OutputEntry { text: line.as_ref().to_owned(), project_number: None, message: None }));
}

/// Makes `text` follow `output`.
fn follow(text: &mut SearchableText, output: &OutputText) -> Result<(), TextError> {
    let next = text.next(BUILD, output.snapshot())()?;
    text.take_over(next).map(drop)
}

/// Returns a text with the lines of `output`.
fn text_of(output: &OutputText) -> Result<SearchableText, TextError> {
    let mut text = SearchableText::after(TextVersion::default());
    follow(&mut text, output)?;
    Ok(text)
}

/// Returns the lines of `lines`, joined by line breaks.
fn joined(lines: &OutputSnapshot) -> String {
    (0..lines.line_count()).filter_map(|index| lines.line(index)).map(|line| line.text).collect::<Vec<_>>().join("\n")
}

/// Returns what can happen to an output.
fn steps() -> impl Strategy<Value = Vec<Step>> {
    let line = "[a-c\u{85}\u{2028} ]{0,4}";
    let written = "[a-c\r\n]{0,4}";
    let step = prop_oneof![
        4 => prop::collection::vec(line, 0..4).prop_map(Step::Write),
        4 => written.prop_map(Step::WriteOn),
        1 => Just(Step::Empty),
        3 => Just(Step::Follow),
    ];
    prop::collection::vec(step, 0..20)
}

proptest! {
    /// Covers QUICKFIND-036: whatever is written, dropped or emptied meanwhile, the text has the lines of the output, and the versions only rise.
    #[test]
    fn take_over_when_the_output_goes_on_should_have_its_lines(steps in steps(), limit in 1_usize..6) {
        // Arrange
        let output = output_of(&[], limit);
        let failed = |error: TextError| TestCaseError::fail(error.to_string());
        let mut text = text_of(&output).map_err(failed)?;
        for step in steps {
            match step {
                Step::Write(lines) => write(&output, &lines),
                Step::WriteOn(written) => output.append_written(&written),
                Step::Empty => drop(output.clear()),
                Step::Follow => {
                    let before = text.version();

                    // Act
                    follow(&mut text, &output).map_err(failed)?;

                    // Assert
                    let lines = output.snapshot();
                    prop_assert_eq!(text.snapshot().to_text(), joined(&lines));
                    prop_assert_eq!(text.snapshot().line_count(), lines.line_count().max(1));
                    prop_assert!(text.is_of(BUILD, &lines) && text.version() >= before);
                }
            }
        }
    }
}

/// Covers QUICKFIND-036: a place moves with its line when older ones are dropped, and is in none of its letters once its own line is.
#[test]
fn offset_now_when_older_lines_were_dropped_should_stay_with_its_line() {
    for (added, is_there) in [(1, true), (2, true), (3, false)] {
        // Arrange
        let output = output_of(&["one", "two", "three"], 3);
        let mut text = text_of(&output).expect("the text follows");
        let (version, place) = (text.version(), text.offset_of(OutputPlace { line: 2, offset: 0 }));

        // Act
        write(&output, &vec!["more"; added]);
        follow(&mut text, &output).expect("the text follows");

        // Assert
        let now = text.offset_now(place, version, Bias::Right).expect("the version is known");
        let found = text.place_of(now);
        let shown = text.lines().line(found.line).map_or_default(|line| line.text.to_owned());
        assert_eq!(shown == "three" && found.offset == 0, is_there, "{added} more lines, now at {now:?} in {shown:?}");
    }
}

/// Covers QUICKFIND-036: places in the lines and in the text are the same ones.
#[test]
fn place_of_when_given_an_offset_should_undo_offset_of() {
    // Arrange
    let text = text_of(&output_of(&["a cart", "", "äö"], 10)).expect("the text follows");
    let places = [(0, 0), (0, 6), (1, 0), (2, 0), (2, 2), (2, 4)];

    for (line, offset) in places {
        // Act
        let there = text.offset_of(OutputPlace { line, offset });

        // Assert
        let back = text.place_of(there);
        assert_eq!((back.line, back.offset), (line, offset));
    }
    assert_eq!(text.offset_of(OutputPlace { line: 2, offset: 4 }), ByteOffset::new(text.snapshot().to_text().len()));
}

/// Covers QUICKFIND-036: a text that was worked out for an earlier one is not taken over.
#[test]
fn take_over_when_the_text_has_changed_meanwhile_should_refuse() {
    // Arrange
    let output = output_of(&["one"], 10);
    let mut text = text_of(&output).expect("the text follows");
    write(&output, &["two"]);
    let late = text.next(BUILD, output.snapshot())().expect("the edits fit");
    follow(&mut text, &output).expect("the text follows");

    // Act
    let outcome = text.take_over(late);

    // Assert
    assert!(matches!(outcome, Err(TextError::OtherVersion { .. })), "{outcome:?}");
    assert_eq!(text.snapshot().to_text(), "one\ntwo");
}

/// Covers QUICKFIND-036: a line that is drawn is found in the text by its number, also after older ones were dropped, and not before the text has it.
#[test]
fn line_of_when_the_output_is_ahead_should_find_the_lines_that_the_text_has() {
    // Arrange
    let output = output_of(&["one", "two", "three"], 3);
    let text = text_of(&output).expect("the text follows");
    write(&output, &["four"]);
    let ahead = output.snapshot();

    // Act
    let found: Vec<Option<usize>> = (0..ahead.line_count()).map(|index| text.line_of(index, &ahead).map(LineIndex::get)).collect();

    // Assert
    let shown: Vec<&str> = (0..ahead.line_count()).filter_map(|index| ahead.line(index)).map(|line| line.text).collect();
    assert_eq!(shown.last(), Some(&"four"));
    let expected = |text_line: &&str| ["one", "two", "three"].iter().position(|known| known == text_line);
    assert_eq!(found.get(1..).map(<[_]>::to_vec), shown.get(1..).map(|rest| rest.iter().map(expected).collect()));
    output.clear();
    assert_eq!(text.line_of(0, &output.snapshot()), None);
}

/// Covers QUICKFIND-036 and AGENTS.md rule 25: marks in the text that was there before this one began are not drawn in it.
#[test]
fn knows_when_the_marks_are_of_the_text_before_should_be_false() {
    // Arrange
    let marks_at = |version: TextVersion| TextMarks::new(vec![ByteOffset::new(0)..ByteOffset::new(1)].into(), version).expect("the marks are in order");
    let before = TextVersion::default().next();
    let text = SearchableText::after(before);

    // Act
    let known = [before, text.version(), text.version().next()].map(|version| text.knows(&marks_at(version)));

    // Assert
    assert_eq!(known, [false, true, false]);
}
