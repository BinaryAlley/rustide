//! Unit tests for [`crate::csharp_comments`]: the lines of the comments of a C# text (TASKLIST-011).

use rustide_editor::StructureProvider;
use rustide_text::{ByteOffset, TextSnapshot, TextVersion};

use crate::csharp_structure::CSharpStructureProvider;

/// Returns the lines of the comments in `text`, as text.
fn lines(text: &str) -> Vec<String> {
    let snapshot = TextSnapshot::new(text, TextVersion::default());
    let found = CSharpStructureProvider.comment_lines(&snapshot).expect("C# has comments");
    found.into_iter().map(|range| snapshot.text_in(range).expect("the line is in the text").into_owned()).collect()
}

/// A comment up to the end of its line is one line, whatever number of slashes begins it, and one with nothing in it is none.
#[test]
fn comment_lines_when_comments_end_with_their_line_should_return_each_without_its_slashes() {
    // Act
    let found = lines(
        "int a; // TODO: weigh the parcel\n/// HACK the label is fixed\n    ///UNDONE the second line\n///\n////UNDONE no white space\n//\n//   \nint b; // last",
    );

    // Assert
    assert_eq!(found, ["TODO: weigh the parcel", "HACK the label is fixed", "UNDONE the second line", "UNDONE no white space", "last"]);
}

/// A comment over several lines has one line for each of its own, without the stars that begin them and without the mark that ends it.
#[test]
fn comment_lines_when_a_comment_goes_over_lines_should_return_each_line_without_its_stars() {
    for line_ending in ["\n", "\r\n"] {
        // Arrange
        let text = ["/* TODO one", " * HACK two", "   UNDONE three */ int a; /** four */ /**/ /* */", "/*", " ** five", " */"].join(line_ending);

        // Act
        let found = lines(&text);

        // Assert
        assert_eq!(found, ["TODO one", "HACK two", "UNDONE three", "four", "five"], "{line_ending:?}");
    }
}

/// What looks like a comment inside a text of the program is none.
#[test]
fn comment_lines_when_the_marks_stand_in_strings_should_return_nothing() {
    // Act
    let found = lines("var a = \"// TODO no\"; var b = @\"/* HACK no */\"; var c = '/'; var d = $\"{a} // UNDONE no\";\n");

    // Assert
    assert_eq!(found, Vec::<String>::new());
}

/// What the compiler leaves out has no comments, as it has no colors of them.
#[test]
fn comment_lines_when_a_directive_leaves_code_out_should_leave_its_comments_out_too() {
    // Act
    let found = lines("#if NEVER\n// TODO old\n#endif\n// TODO new\n");

    // Assert
    assert_eq!(found, ["TODO new"]);
}

/// Texts that nobody writes have lines that lie in the text, one behind the other, each with something in it.
#[test]
fn comment_lines_when_the_text_is_hostile_should_return_lines_inside_the_text() {
    for text in [
        String::new(),
        "/*".to_owned(),
        "//".to_owned(),
        "/*/".to_owned(),
        "/**/".to_owned(),
        "/***/".to_owned(),
        "/* TODO never closed\n * still open".to_owned(),
        "// \u{0}\u{FEFF}é𝄞 TODO\r".to_owned(),
        "/* é𝄞 */ // 𝄞".to_owned(),
        "/* ".repeat(200),
        "*/ ".repeat(200),
        format!("{}// TODO deep{}", "class A { ".repeat(2_000), " }".repeat(2_000)),
        "//\n".repeat(2_000),
    ] {
        // Arrange
        let snapshot = TextSnapshot::new(&text, TextVersion::default());

        // Act
        let found = CSharpStructureProvider.comment_lines(&snapshot).expect("C# has comments");

        // Assert
        let mut previous_end = ByteOffset::new(0);
        for line in found {
            let shown: String = text.chars().take(40).collect();
            assert!(previous_end <= line.start && line.start < line.end && line.end <= snapshot.length(), "{line:?} in {shown:?}");
            let line_text = snapshot.text_in(line.clone()).expect("a line begins and ends between characters");
            assert_eq!(line_text.trim(), line_text, "white space around {line:?} in {shown:?}");
            assert!(!line_text.contains('\n'), "{line:?} in {shown:?} is one line");
            previous_end = line.end;
        }
    }
}
