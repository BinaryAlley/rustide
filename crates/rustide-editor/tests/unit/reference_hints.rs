//! Unit tests for [`ReferenceHints`].

use std::sync::Arc;

use rustide_language::{CallingMethod, ReferenceCount};
use rustide_text::{ByteOffset, LineEnding, LineIndex, TextVersion};

use crate::{DisplayRow, EditorModel, EditorSettings, ReferenceHints, Selection, StructureProvider, fixtures::FakeStructureProvider};

/// A text with three declarations, on the lines 1, 3 and 4.
const TEXT: &str = "x\nclass Cart\n{\n    void Add();\n    void Clear();\n}\n";

/// Returns an editor of `text` whose hints are shown and known.
fn model(text: &str) -> EditorModel {
    let mut model = EditorModel::new(text, LineEnding::LineFeed, EditorSettings::default());
    model.show_reference_hints();
    find(&mut model);
    model
}

/// Lets `model` find its regions and declarations, as the syntax pass does.
fn find(model: &mut EditorModel) {
    let snapshot = model.snapshot();
    model.set_regions(FakeStructureProvider.regions(&snapshot), snapshot.version());
    model.set_reference_hints(ReferenceHints::new(FakeStructureProvider.declared_names(&snapshot), &snapshot));
}

/// Returns the line and the text of each hint of `model`.
fn hints(model: &EditorModel) -> Vec<(usize, String)> {
    model.outlining().reference_hints().all().iter().map(|hint| (hint.line.get(), hint.text())).collect()
}

/// Covers REFHINT-055: only a hint that says that there are more than were counted takes over the number of a list of all, and the next count goes before it.
#[test]
fn complete_reference_count_when_there_were_more_should_show_all_until_the_next_count() {
    // Arrange
    let mut model = model(TEXT);
    let add = ByteOffset::new(TEXT.find("Add").expect("the text has the name"));
    let clear = ByteOffset::new(TEXT.find("Clear").expect("the text has the name"));
    let more = ReferenceCount { count: 99, has_more: true };
    model.set_reference_count((add, model.version()), Some(more), 1);
    count(&mut model, "Clear", 2);

    // Act
    for name in [add, clear, ByteOffset::new(0)] {
        model.complete_reference_count(name, 150);
    }
    let completed = hints(&model);
    model.set_reference_count((add, model.version()), Some(more), 2);

    // Assert
    let text_of = |shown: &[(usize, String)], line: usize| shown.iter().find(|(hint, _)| *hint == line).map(|(_, text)| text.clone());
    assert_eq!(text_of(&completed, 3).as_deref(), Some("150 references"));
    assert_eq!(text_of(&completed, 4).as_deref(), Some("2 references"));
    assert_eq!(text_of(&hints(&model), 3).as_deref(), Some("99+ references"));
}

/// Returns the rows of `model` that have a hint above them.
fn hint_rows(model: &EditorModel) -> Vec<usize> {
    let display = model.outlining().display_map();
    display.hint_rows(DisplayRow::new(0)..DisplayRow::new(display.row_count())).iter().map(|row| row.get()).collect()
}

/// Gives the hint of the name at `name` the count `count`, counted in the text of now.
fn count(model: &mut EditorModel, name: &str, count: u32) {
    let offset = model.snapshot().to_text().find(name).expect("the text has the name");
    model.set_reference_count((ByteOffset::new(offset), model.version()), Some(ReferenceCount { count, has_more: false }), 1);
}

/// Returns the names of the callers that the hint of `model` above the line with the index `line` has.
fn callers_above(model: &EditorModel, line: usize) -> Vec<String> {
    let hint = model.outlining().reference_hints().at_line(LineIndex::new(line)).expect("the line has a hint");
    hint.callers.iter().map(|caller| caller.method_name.clone()).collect()
}

/// Covers REFHINT-034: callers move along with an edit and stay when the declarations are found again or a search fails, and go with the last use.
#[test]
fn set_hint_callers_when_the_text_changes_afterwards_should_keep_them() {
    // Arrange
    let mut model = model("class A\n{\n    void Fill();\n}\n");
    let name = |shown: &EditorModel| (ByteOffset::new(shown.snapshot().to_text().find("Fill").expect("the text has the name")), shown.version());
    let caller = CallingMethod { project_path: "Tests.csproj".into(), type_name: "ATests".to_owned(), method_name: "Fills".to_owned() };
    let at = name(&model);
    model.set_hint_callers(at, Some(Arc::from([caller])), 1);

    // Act
    model.set_selection(Selection::caret(ByteOffset::new(0)));
    model.insert_text("\n").expect("the text can be edited");
    let moved = callers_above(&model, 3);
    find(&mut model);
    let moved_name = name(&model);
    model.set_hint_callers(moved_name, None, 2);
    let after_failure = callers_above(&model, 3);
    count(&mut model, "Fill", 0);

    // Assert
    assert_eq!((moved, after_failure), (vec!["Fills".to_owned()], vec!["Fills".to_owned()]));
    assert!(callers_above(&model, 3).is_empty(), "what nothing uses has no callers");
}

/// Covers REFHINT-001: where several begin in one line, the line has one hint, that of the first.
#[test]
fn new_when_several_begin_in_one_line_should_keep_the_first() {
    // Arrange
    let snapshot = model("class A { class B { } }\nclass C { }").snapshot();
    let names = [(0, 6..7), (10, 16..17), (24, 30..31)]
        .map(|(start, name)| crate::DeclaredName { start: ByteOffset::new(start), name: ByteOffset::new(name.start)..ByteOffset::new(name.end) });

    // Act
    let hints = ReferenceHints::new(names.to_vec(), &snapshot);

    // Assert
    assert_eq!(hints.all().iter().map(|hint| (hint.line.get(), hint.declaration.start.get())).collect::<Vec<_>>(), [(0, 0), (1, 24)]);
}

/// Covers REFHINT-002.
#[test]
fn text_when_called_should_say_how_often() {
    let of = |count, has_more| Some(ReferenceCount { count, has_more });
    for (count, expected) in [
        (None, "- references"),
        (of(0, false), "0 references"),
        (of(1, false), "1 reference"),
        (of(65, false), "65 references"),
        (of(99, false), "99 references"),
        (of(99, true), "99+ references"),
    ] {
        // Arrange
        let mut editor = model("class Cart");
        editor.set_reference_count((ByteOffset::new(6), editor.version()), count, 1);

        // Act
        let text = editor.outlining().reference_hints().all().first().map(crate::ReferenceHint::text);

        // Assert
        assert_eq!(text.as_deref(), Some(expected));
    }
}

/// Covers REFHINT-013: the numbers stay as they are and move with their declarations.
#[test]
fn insert_text_when_hints_are_known_should_move_them_with_their_numbers() {
    let moved = |lines: [usize; 3]| {
        lines.into_iter().zip(["2 references", "3 references", "- references"]).map(|(line, text)| (line, text.to_owned())).collect::<Vec<_>>()
    };
    for (case, place, text, lines) in [
        ("a line above all", 0, "\n\n", [3, 5, 6]),
        ("in the line of a declaration, before it", 2, "\n  ", [2, 4, 5]),
        ("between two", TEXT.find("    void Clear").unwrap_or_default(), "\n", [1, 3, 5]),
        ("inside a name", TEXT.find("art").unwrap_or_default(), "h", [1, 3, 4]),
        ("behind all", TEXT.len(), "y\n", [1, 3, 4]),
    ] {
        // Arrange
        let mut editor = model(TEXT);
        count(&mut editor, "Cart", 2);
        count(&mut editor, "Add", 3);
        editor.set_selection(Selection::caret(ByteOffset::new(place)));

        // Act
        editor.insert_text(text).expect("the text can be inserted");

        // Assert
        assert_eq!(hints(&editor), moved(lines), "{case}");
        assert_eq!(hint_rows(&editor), lines, "{case}");
        find(&mut editor);
        assert_eq!(hints(&editor), moved(lines), "{case}: the next pass finds the same");
    }
}

/// Covers REFHINT-001 and REFHINT-013: the hint of a deleted declaration goes at once, and what comes back has no wrong number.
#[test]
fn delete_backward_when_a_declaration_is_selected_should_take_its_hint_away() {
    // Arrange
    let mut editor = model(TEXT);
    count(&mut editor, "Clear", 4);
    let start = TEXT.find("    void Add").unwrap_or_default();
    editor.set_selection(Selection::new(ByteOffset::new(start), ByteOffset::new(TEXT.find("    void Clear").unwrap_or_default())));

    // Act
    editor.delete_backward().expect("the selection can be deleted");

    // Assert
    assert_eq!(hints(&editor), [(1, "- references".to_owned()), (3, "4 references".to_owned())]);
    editor.undo().expect("the step can be undone");
    find(&mut editor);
    assert_eq!(hints(&editor), [(1, "- references".to_owned()), (3, "- references".to_owned()), (4, "4 references".to_owned())]);
}

/// Covers REFHINT-014: an answer for an older text is mapped or dropped, and so are declarations found in one.
#[test]
fn set_reference_count_when_the_text_has_changed_should_find_the_declaration() {
    // Arrange
    let mut editor = model(TEXT);
    let (old, version): (_, TextVersion) = (editor.snapshot(), editor.version());
    editor.insert_text("\n").expect("the text can be inserted");
    let name = ByteOffset::new(TEXT.find("Add").unwrap_or_default());

    // Act
    editor.set_reference_count((name, version), Some(ReferenceCount { count: 7, has_more: false }), 1);
    editor.set_reference_count((ByteOffset::new(0), version), Some(ReferenceCount { count: 8, has_more: false }), 1);

    // Assert
    let expected = [(2, "- references"), (4, "7 references"), (5, "- references")].map(|(line, text)| (line, text.to_owned()));
    assert_eq!(hints(&editor), expected);
    editor.set_reference_hints(ReferenceHints::new(FakeStructureProvider.declared_names(&old), &old));
    assert_eq!(hints(&editor), expected);
}

/// Covers REFHINT-005 and REFHINT-040: hidden declarations have no hint, the header of a collapsed one keeps its own, and nothing is shown when switched off.
#[test]
fn hint_rows_when_regions_collapse_or_hints_are_hidden_should_follow() {
    // Arrange
    let mut editor = model("class Cart {\n    void Add();\n}\nclass Shop { }\n");
    let before = hint_rows(&editor);

    // Act
    editor.toggle_outlining_at_line(LineIndex::new(0));

    // Assert
    assert_eq!((before, hint_rows(&editor)), (vec![0, 1, 3], vec![0, 1]));
    editor.hide_reference_hints();
    assert_eq!(hint_rows(&editor), Vec::<usize>::new());
    editor.show_reference_hints();
    assert_eq!(hint_rows(&editor), [0, 1]);
}
