//! Unit tests for [`QuickActionPreview`].

use std::{fs, path::Path, sync::atomic::AtomicBool};

use rustide_editor::EditorSettings;
use rustide_host_protocol::{DocumentChange, FileEdits, Utf16Offset};
use rustide_text::{ComparedSide, EncodingDetection, TextSnapshot, TextVersion};

use crate::quick_action_preview::{FileToPreview, MOST_COLUMNS, MOST_LINES, PreviewLine, PreviewRow, QuickActionPreview};

/// A name of a case, a text, what is replaced in there by what, and the rows that show it.
type ChangeCase = (&'static str, &'static str, &'static [(&'static str, &'static str)], &'static [&'static str]);

/// Returns `path` with the open text `before`, in which the first occurrence of each of `old` becomes the text beside it.
fn changed_file(path: &Path, before: &str, changes: &[(&str, &str)]) -> FileToPreview {
    let units = |text: &str| Utf16Offset::new(text.encode_utf16().count().try_into().unwrap_or_default());
    let change = |(old, new): &(&str, &str)| {
        let start = before.find(old).unwrap_or_default();
        let (start, end) = (units(before.get(..start).unwrap_or_default()), units(before.get(..start + old.len()).unwrap_or_default()));
        DocumentChange { start, end, text: (*new).to_owned() }
    };
    let edits = FileEdits { path: path.to_string_lossy().into_owned(), version: Some(0), text_hash: None, edits: changes.iter().map(change).collect() };
    FileToPreview { edits, open_text: Some(TextSnapshot::new(before, TextVersion::new(0))), classifier: None }
}

/// Works out the preview of `files`.
fn preview_of(files: Vec<FileToPreview>) -> Result<Option<QuickActionPreview>, String> {
    QuickActionPreview::try_new(files, EditorSettings::default().column_layout(), EncodingDetection::default(), &AtomicBool::new(false))
}

/// Returns `line` as a text: its sign, and its changed words in brackets.
fn written(line: &PreviewLine) -> String {
    let sign = match line.changed_side {
        None => ' ',
        Some(ComparedSide::Left) => '-',
        Some(ComparedSide::Right) => '+',
    };
    let mut text = String::from(sign);
    for (column, character) in line.text.chars().enumerate() {
        if line.words.iter().any(|word| word.start == column) {
            text.push('[');
        }
        text.push(character);
        if line.words.iter().any(|word| word.end == column + 1) {
            text.push(']');
        }
    }
    text
}

/// Returns the rows of `preview` as texts.
fn rows_of(preview: &QuickActionPreview) -> Vec<String> {
    let row = |found: PreviewRow| match found {
        PreviewRow::FileName(name) => format!("# {name}"),
        PreviewRow::Gap => "...".to_owned(),
        PreviewRow::Code(line) => written(&line),
        PreviewRow::Omitted(count) => format!("{count} left out"),
    };
    preview.rows().into_iter().map(row).collect()
}

/// Covers QUICKACT-010: the changed lines show with one line around them, dots for what is left out, and the changed words of a line that changed in part.
#[test]
fn try_new_when_lines_change_should_show_them_with_their_neighbors() {
    let cases: [ChangeCase; 6] = [
        ("an added line", "one\ntwo\nthree\nfour\n", &[("three", "new\nthree")], &["...", " two", "+new", " three", "..."]),
        ("at the start", "one\ntwo\nthree\n", &[("one", "new\none")], &["+new", " one", "..."]),
        ("a removed line", "one\ntwo\nthree\nfour\n", &[("two\n", "")], &[" one", "-two", " three", "..."]),
        ("a changed word", "    a\n    var count = 5;\n    b\n", &[("var", "int")], &[" a", "-[var] count = 5;", "+[int] count = 5;", " b", "..."]),
        (
            "two places",
            "first\na\nb\nc\nd\nsecond\n",
            &[("first", "zero\nfirst"), ("second", "extra\nsecond")],
            &["+zero", " first", "...", " d", "+extra", " second", "..."],
        ),
        ("two places with one line between", "a\nb\nc\n", &[("a\n", ""), ("c\n", "")], &["-a", " b", "-c", " "]),
    ];
    for (case, before, changes, expected) in cases {
        // Arrange
        let folder = tempfile::tempdir().expect("a folder can be made");

        // Act
        let preview = preview_of(vec![changed_file(&folder.path().join("Cart.cs"), before, changes)]);

        // Assert
        let shown = preview.expect("the change fits").iter().flat_map(rows_of).collect::<Vec<_>>();
        assert_eq!(shown, expected, "case: {case}");
    }
}

/// Covers QUICKACT-010: a tab takes its columns, and the changed words behind it are where they are drawn.
#[test]
fn try_new_when_a_line_has_tabs_should_place_the_words_in_columns() {
    // Arrange
    let folder = tempfile::tempdir().expect("a folder can be made");
    let file = changed_file(&folder.path().join("Cart.cs"), "a\n\tint\tprice = 1;\n", &[("price", "cost")]);

    // Act
    let preview = preview_of(vec![file]);

    // Assert
    let shown = preview.expect("the change fits").iter().flat_map(rows_of).collect::<Vec<_>>();
    assert_eq!(shown, [" a", "-    int [price] = 1;", "+    int [cost] = 1;", " "]);
}

/// Covers QUICKACT-010: several files have their names above their lines, in the order given, and one file has none. A file that is not open is read.
#[test]
fn try_new_when_several_files_change_should_name_them() {
    // Arrange
    let folder = tempfile::tempdir().expect("a folder can be made");
    let closed = folder.path().join("Shelf.cs");
    fs::write(&closed, "").expect("the file can be written");
    let mut other = changed_file(&closed, "", &[("", "// New.\n")]);
    other.open_text = None;
    other.edits.version = None;
    other.edits.text_hash = Some("e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855".to_owned());

    // Act
    let preview = preview_of(vec![changed_file(&folder.path().join("Cart.cs"), "one\n", &[("one\n", "")]), other]);

    // Assert
    let shown = preview.expect("the changes fit").iter().flat_map(rows_of).collect::<Vec<_>>();
    assert_eq!(shown, ["# Cart.cs", "-one", " ", "# Shelf.cs", "+// New.", " "]);
}

/// Covers QUICKACT-010: a long change shows its first lines, and says how many are left out, counted over all files.
#[test]
fn try_new_when_the_change_is_long_should_leave_lines_out() {
    // Arrange
    let folder = tempfile::tempdir().expect("a folder can be made");
    let added = "new\n".repeat(MOST_LINES + 9);
    let files = ["Cart.cs", "Shelf.cs"].map(|name| changed_file(&folder.path().join(name), "end\n", &[("end", &format!("{added}end"))]));

    // Act
    let preview = preview_of(files.into_iter().collect());

    // Assert
    let shown = preview.expect("the changes fit").iter().flat_map(rows_of).collect::<Vec<_>>();
    let line_count = shown.iter().filter(|row| row.starts_with('+')).count();
    assert_eq!(line_count, MOST_LINES);
    // The line beside the added ones counts too, in both files.
    assert_eq!(shown.last(), Some(&format!("{} left out", 2 * (MOST_LINES + 10) - MOST_LINES)));
    assert!(!shown.contains(&"# Shelf.cs".to_owned()), "a file without a line has no name");
}

/// Covers QUICKACT-010: a line that is wider than any screen is cut.
#[test]
fn try_new_when_a_line_is_very_long_should_cut_it() {
    // Arrange
    let folder = tempfile::tempdir().expect("a folder can be made");
    let long = "x".repeat(MOST_COLUMNS * 3);

    // Act
    let preview = preview_of(vec![changed_file(&folder.path().join("Cart.cs"), "a\n", &[("a", &long)])]);

    // Assert
    let rows = preview.expect("the change fits").iter().flat_map(QuickActionPreview::rows).collect::<Vec<_>>();
    let widths = rows.iter().filter_map(|row| if let PreviewRow::Code(line) = row { Some(line.column_count()) } else { None }).max();
    assert_eq!(widths, Some(MOST_COLUMNS));
}

/// Covers QUICKACT-010: a change that does not fit the text, or a file that is not there, has a reason and no preview; one without edits has nothing to show.
#[test]
fn try_new_when_the_change_cannot_be_shown_should_return_no_preview() {
    // Arrange
    let folder = tempfile::tempdir().expect("a folder can be made");
    let path = folder.path().join("Cart.cs");
    let mut outdated = changed_file(&path, "one\n", &[("one", "two")]);
    outdated.edits.version = Some(7);
    let mut missing = changed_file(&path, "one\n", &[("one", "two")]);
    missing.open_text = None;
    let empty = changed_file(&path, "one\n", &[]);

    // Act
    let [outdated, missing, empty] = [outdated, missing, empty].map(|file| preview_of(vec![file]));

    // Assert
    assert!(outdated.is_err() && missing.is_err(), "{outdated:?}, {missing:?}");
    assert_eq!(empty, Ok(None));
}

/// Covers QUICKACT-010 with RENAME-032: a file that is not open and is too large to be changed is not read for the preview either.
#[test]
fn try_new_when_a_closed_file_is_too_large_should_say_so() {
    // Arrange
    let folder = tempfile::tempdir().expect("a folder can be made");
    let path = folder.path().join("Large.cs");
    fs::File::create(&path).and_then(|file| file.set_len(64 * 1024 * 1024 + 1)).expect("the file can be made");
    let mut large = changed_file(&path, "", &[("", "// New.\n")]);
    large.open_text = None;
    large.edits.version = None;
    large.edits.text_hash = Some("0".repeat(64));

    // Act
    let preview = preview_of(vec![large]);

    // Assert
    assert!(preview.as_ref().is_err_and(|reason| reason.contains("64 MB")), "{preview:?}");
}
