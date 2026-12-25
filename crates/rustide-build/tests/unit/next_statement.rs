//! Unit tests for [`NextStatement`]: what a frame of the debugger tells of it, where it is in a text, and what the state tells of it.

use std::path::{Path, PathBuf};

use rustide_debug_adapter::{CallFrame, CallFrameId, SourceFile};
use rustide_text::{ByteOffset, TextSnapshot, TextVersion};
use rustide_workspace::SourcePosition;
use serde_json::{Value, json};

use crate::next_statement::NextStatement;

/// The path that the debugger tells of the file `Cart.cs`.
const CART: &str = "/shop/Cart.cs";

/// Returns a frame at `place`, which is the line and the column at which its statement begins and those at which it ends, in the file at `path` if
/// there is one.
fn frame_at(path: Option<&str>, place: [u32; 4]) -> CallFrame {
    let [line, column, end_line, end_column] = place;
    CallFrame {
        id: CallFrameId::new(10),
        name: "Shop.Cart.Total()".to_owned(),
        source: path.map(|file| SourceFile { name: "Cart.cs".to_owned(), path: file.to_owned() }),
        line,
        column,
        end_line,
        end_column,
        module_id: "m".to_owned(),
    }
}

/// Returns the statement that the debugger tells at `place` of `Cart.cs`, as [`frame_at`] takes it.
///
/// # Panics
///
/// Panics when the frame tells no statement, which makes the test fail.
fn statement_at(place: [u32; 4]) -> NextStatement {
    NextStatement::of_frame(&frame_at(Some(CART), place)).expect("the frame has a source file and a line")
}

/// Covers DEBUGRUN-044: the next statement is the place of the frame, with the column and the end only when the debugger told them.
#[test]
fn of_frame_when_the_frame_has_a_source_should_take_what_the_debugger_told_of_the_place() {
    // Arrange
    let at = |line: u32, column: u32| SourcePosition { line, column: Some(column) };
    let cases = [
        ("everything is told", [22, 9, 22, 30], Some(9), Some(at(22, 30))),
        ("the statement ends in a later line", [22, 9, 24, 3], Some(9), Some(at(24, 3))),
        ("the end is told before the beginning", [22, 9, 21, 40], Some(9), Some(at(21, 40))),
        ("no end is told", [22, 9, 0, 0], Some(9), None),
        ("no column of the end is told", [22, 9, 22, 0], Some(9), None),
        ("no column is told", [22, 0, 22, 30], None, Some(at(22, 30))),
        ("only the line is told", [22, 0, 0, 0], None, None),
    ];

    for (case, place, column, end) in cases {
        // Act
        let statement = NextStatement::of_frame(&frame_at(Some(CART), place));

        // Assert
        let expected = NextStatement { path: PathBuf::from(CART), start: SourcePosition { line: 22, column }, end };
        assert_eq!(statement, Ok(expected), "case: {case}");
    }
}

/// Covers DEBUGRUN-044 and DEBUGRUN-110: a frame without a source file, without a line in it or with a path that is not known has no statement to show, and the
/// reason names what the debugger told.
#[test]
fn of_frame_when_the_debugger_knows_no_place_should_say_why() {
    // Arrange
    let without_source = frame_at(None, [0, 0, 0, 0]);
    let without_line = frame_at(Some(CART), [0, 0, 0, 0]);
    let without_path = frame_at(Some(""), [22, 9, 22, 30]);

    // Act
    let reasons = [&without_source, &without_line, &without_path].map(|frame| NextStatement::of_frame(frame).err().unwrap_or_default());

    // Assert
    let [no_source, no_line, no_path] = reasons;
    assert!(no_path.contains("did not tell a path"), "{no_path}");
    assert!(no_source.contains("Shop.Cart.Total()") && no_source.contains("no source file"), "{no_source}");
    assert!(no_line.contains("Cart.cs") && no_line.contains("line"), "{no_line}");
}

/// Covers DEBUGRUN-044: the mark covers exactly the statement; to the end of the line without a told end; from the first character that is not white
/// space without a told column; and columns count UTF-16 code units from one.
#[test]
fn range_in_when_the_text_has_the_line_should_cover_the_statement() {
    // Arrange
    let text = "class Cart\n{\n    var total = price;  \n\tvar 𝄞é = \"ä\"; // ö\n\n}";
    let snapshot = TextSnapshot::new(text, TextVersion::default());
    let covered = |place: [u32; 4]| statement_at(place).range_in(&snapshot).and_then(|range| text.get(range.start.get()..range.end.get()));
    let cases = [
        ("everything is told", [3, 5, 3, 23], Some("var total = price;")),
        ("no end is told", [3, 5, 0, 0], Some("var total = price;  ")),
        ("no column is told", [3, 0, 3, 23], Some("var total = price;")),
        ("only the line is told", [3, 0, 0, 0], Some("var total = price;  ")),
        ("characters of two units and of several bytes", [4, 6, 4, 15], Some("𝄞é = \"ä\"")),
        ("the statement ends in a later line", [1, 7, 2, 2], Some("Cart\n{")),
        ("the end is behind the end of its line", [3, 17, 3, 400], Some("price;  ")),
        ("the end is in a line that the text does not have", [3, 17, 90, 2], Some("price;  ")),
        ("the end is before the beginning", [3, 17, 3, 5], Some("price;  ")),
        ("the beginning is behind the end of its line", [2, 40, 2, 50], Some("")),
        ("the line is empty", [5, 1, 5, 9], Some("")),
        ("the last line has no line break", [6, 1, 6, 2], Some("}")),
        ("the text has no such line", [7, 1, 7, 2], None),
    ];

    for (case, place, expected) in cases {
        // Act
        let marked_text = covered(place);

        // Assert
        assert_eq!(marked_text, expected, "case: {case}");
    }
}

/// Covers DEBUGRUN-044: a place behind the end of its line, and the beginning of a line of white space, is the end of that line and no place in the next.
#[test]
fn range_in_when_the_statement_begins_behind_the_text_of_its_line_should_be_the_end_of_the_line() {
    // Arrange
    let snapshot = TextSnapshot::new("one\n   \nthree\n", TextVersion::default());
    let place_at = |offset: usize| Some(ByteOffset::new(offset)..ByteOffset::new(offset));
    let cases = [("the column is behind the line", [1, 40, 0, 0], place_at(3)), ("the line is white space", [2, 0, 0, 0], place_at(7))];

    for (case, place, expected) in cases {
        // Act
        let range = statement_at(place).range_in(&snapshot);

        // Assert
        assert_eq!(range, expected, "case: {case}");
    }
}

/// Covers DEBUGRUN-040: the caret goes to where the statement begins, as the debugger counts it.
#[test]
fn start_when_called_should_be_the_line_and_the_column_of_the_beginning() {
    // Arrange
    let statements = [statement_at([22, 9, 22, 30]), statement_at([22, 0, 0, 0])];

    // Act
    let places = statements.map(|statement| statement.start());

    // Assert
    assert_eq!(places, [SourcePosition { line: 22, column: Some(9) }, SourcePosition { line: 22, column: None }]);
}

/// Covers DEBUGRUN-045: the state tells the place as the debugger counts it, with the column and the end only when they were told.
#[test]
fn to_json_when_called_should_tell_only_what_the_debugger_told() {
    // Arrange
    let statements = [statement_at([22, 9, 23, 30]), statement_at([22, 0, 0, 0])];

    // Act
    let states = statements.map(|statement| Value::Object(statement.to_json()));

    // Assert
    assert_eq!(states, [json!({"path": CART, "line": 22, "column": 9, "endLine": 23, "endColumn": 30}), json!({"path": CART, "line": 22})]);
}

/// Covers DEBUGRUN-044: the document is looked for by the path that the debugger told, and sentences about the statement name its file without the
/// folder, or by all of a path that ends in no name.
#[test]
fn file_name_when_called_should_be_the_name_without_the_folder() {
    // Arrange
    let cases = [("the path ends in a name", CART, "Cart.cs"), ("the path ends in no name", "..", "..")];

    for (case, path, expected) in cases {
        let statement = NextStatement::of_frame(&frame_at(Some(path), [22, 9, 22, 30])).expect("the frame has a source file and a line");

        // Act
        let name = statement.file_name();

        // Assert
        assert_eq!((name.as_str(), statement.path()), (expected, Path::new(path)), "case: {case}");
    }
}
