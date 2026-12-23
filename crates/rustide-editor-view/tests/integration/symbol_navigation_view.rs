//! Integration tests for what a person sees and where the keyboard is after Go To Definition, Go To Base and Go To Implementation
//! (specs/editor/go-to-definition.md: GODEF-002, GODEF-004 and GODEF-019): the line in the middle of the view, a single implementation that is gone to, and
//! the list of the results that has the keyboard.

use std::{path::Path, sync::Arc};

use gpui::VisualTestContext;
use rustide_language::{SymbolLocation, SymbolRelation, fixtures::FakeLanguageService};
use rustide_user_interface::StateRegistry;
use serde_json::{Value, json};

use crate::{
    editor_fixture::EditorFixture,
    text_surface_shell::{SurfaceShell, numbered_lines},
};

/// How many lines the long files of these tests have.
const LINES: usize = 900;

/// Returns the place of the word `line` at the start of the line `line` of the file `path`, both counted from 1.
fn place(path: &Path, line: u32) -> SymbolLocation {
    SymbolLocation { path: path.to_path_buf(), start_line: line, start_column: 1, end_line: line, end_column: 5, code: Vec::new() }
}

/// Returns a window in which `Use.cs`, a file of [`LINES`] lines, has the keyboard, with its language service.
///
/// # Errors
///
/// Returns why the window or the file could not be opened.
fn long_shell() -> Result<(SurfaceShell, Arc<FakeLanguageService>), String> {
    let mut shell = SurfaceShell::new("Other.txt", "x")?;
    let service = Arc::new(FakeLanguageService::default());
    shell.fixture.classify_csharp_semantically_with(&service);
    shell.fixture.open("Use.cs", &numbered_lines(LINES))?;
    shell.draw();
    Ok((shell, service))
}

/// Returns the state of the results window, as automation reads it.
fn results_state(fixture: &EditorFixture) -> Value {
    fixture.context.read(|app| StateRegistry::read(app, "symbol-results.window")).unwrap_or(Value::Null)
}

/// Returns whether the line `line` is in the middle of the lines in view of `shell`, as well as whole rows can be.
fn is_in_the_middle(shell: &SurfaceShell, line: u64) -> bool {
    let (first, last) = shell.lines_in_view();
    let (above, below) = (line.saturating_sub(first), last.saturating_sub(line));
    above > 2 && above.abs_diff(below) <= 2
}

/// Presses `keys` in `window` and lets everything that follows happen.
fn press(window: &mut VisualTestContext, fixture: &EditorFixture, keys: &str) {
    window.simulate_keystrokes(keys);
    window.run_until_parked();
    fixture.settle();
    window.run_until_parked();
}

/// Covers GODEF-019: the line of the name comes into the middle of the view when it was out of view, and also when it was on the screen already.
#[test]
fn go_to_definition_when_the_name_is_in_the_same_file_should_show_its_line_in_the_middle() {
    // Arrange
    let (mut shell, service) = long_shell().expect("the window can be opened");
    let source = shell.fixture.active_path().expect("a document is active");
    let mut line = 500;

    for case in ["out of view", "in view below the middle"] {
        service.set_symbol_locations(SymbolRelation::Definition, vec![place(Path::new(&source), line)]);
        let was_in_view = shell.is_in_view(u64::from(line));

        // Act
        shell.run("edit.go-to-definition", &[]);

        // Assert
        assert_eq!(was_in_view, case != "out of view", "case: {case}");
        assert!(is_in_the_middle(&shell, u64::from(line)), "case: {case}: line {line} in {:?}", shell.lines_in_view());
        line += 6;
    }
}

/// Covers GODEF-019: a line near the start of the file cannot reach the middle, so the view stands at the start of the file.
#[test]
fn go_to_definition_when_the_name_is_near_the_start_should_show_the_start_of_the_file() {
    // Arrange
    let (mut shell, service) = long_shell().expect("the window can be opened");
    let source = shell.fixture.active_path().expect("a document is active");
    shell.run("edit.go-to-line", &[("line", "500")]);
    let first_before = shell.lines_in_view().0;
    service.set_symbol_locations(SymbolRelation::Definition, vec![place(Path::new(&source), 3)]);

    // Act
    shell.run("edit.go-to-definition", &[]);

    // Assert
    assert!(first_before > 1, "the view was further down");
    assert_eq!(shell.lines_in_view().0, 1);
}

/// Covers GODEF-004, GODEF-014 and GODEF-019: a file that the command or a row of the results opens shows the line in the middle too.
#[test]
fn symbol_navigation_when_it_opens_a_file_should_show_the_line_in_the_middle() {
    for (case, relation, command) in
        [("the command", SymbolRelation::Definition, "edit.go-to-definition"), ("a row", SymbolRelation::Implementation, "edit.go-to-implementation")]
    {
        // Arrange
        let (mut shell, service) = long_shell().expect("the window can be opened");
        let target = shell.fixture.file("Target.cs", &numbered_lines(LINES)).expect("the file can be written");
        service.set_symbol_locations(relation, vec![place(&target, 400), place(&target, 600)]);

        // Act
        shell.run(command, &[]);
        if relation == SymbolRelation::Implementation {
            shell.run("symbol-results.open", &[("row", "0")]);
        }
        shell.fixture.settle();
        shell.draw();

        // Assert
        assert_eq!(shell.fixture.active_path(), Some(target.to_string_lossy().into_owned()), "case: {case}");
        assert!(is_in_the_middle(&shell, 400), "case: {case}: line 400 in {:?}", shell.lines_in_view());
    }
}

/// Covers GODEF-004: a single implementation is gone to like a definition; the results window stays closed, or keeps the results that it has.
#[test]
fn go_to_implementation_when_there_is_one_place_should_go_there_and_leave_the_results_window_as_it_was() {
    for has_results in [false, true] {
        // Arrange
        let fixture = EditorFixture::new().expect("the shell can be set up");
        let service = Arc::new(FakeLanguageService::default());
        fixture.classify_csharp_semantically_with(&service);
        let target = fixture.file("Target.cs", "// one\nline;\n").expect("the file can be written");
        fixture.open("Use.cs", "class Use;\n").expect("the file opens");
        if has_results {
            service.set_symbol_name("Earlier");
            service.set_symbol_locations(SymbolRelation::Implementation, vec![place(&target, 1), place(&target, 2)]);
            fixture.run("edit.go-to-implementation", &[]);
            fixture.settle();
        }
        let before = results_state(&fixture);
        service.set_symbol_name("Later");
        service.set_symbol_locations(SymbolRelation::Implementation, vec![place(&target, 2)]);

        // Act
        fixture.run("edit.go-to-implementation", &[]);
        fixture.settle();

        // Assert
        assert_eq!(before.get("isShown"), Some(&json!(has_results)), "has results: {has_results}");
        assert_eq!(fixture.active_path(), Some(target.to_string_lossy().into_owned()), "has results: {has_results}");
        assert_eq!(fixture.selection(), (7, 7), "has results: {has_results}: the caret is before the name");
        assert_eq!(results_state(&fixture), before, "has results: {has_results}");
    }
}

/// Covers GODEF-004: the list of the results has the keyboard when the window opens, with nothing selected; Down selects the heading of the first group and
/// then the first place, Enter opens the place, and the document has the keyboard then.
#[test]
fn simulate_keystrokes_when_the_results_have_opened_should_go_through_the_list_and_enter_should_lead_to_the_document() {
    // Arrange
    let mut fixture = EditorFixture::new().expect("the shell can be set up");
    let service = Arc::new(FakeLanguageService::default());
    fixture.classify_csharp_semantically_with(&service);
    let target = fixture.file("Target.cs", "// one\nline;\n").expect("the file can be written");
    fixture.open("Use.cs", "class Use;\n").expect("the file opens");
    service.set_symbol_locations(SymbolRelation::Implementation, vec![place(&target, 2), place(&target, 1)]);
    let mut window = fixture.open_dock_window();

    // Act
    fixture.run("edit.go-to-implementation", &[]);
    window.run_until_parked();
    let at_first = results_state(&fixture);
    press(&mut window, &fixture, "down");
    let after_one = results_state(&fixture);
    press(&mut window, &fixture, "down");
    let after_two = results_state(&fixture);
    press(&mut window, &fixture, "enter");
    let after_enter = (fixture.active_path(), fixture.selection());
    window.simulate_input("x");
    window.run_until_parked();

    // Assert
    let is_heading_selected = |state: &Value| state.pointer("/groups/0/isSelected").cloned().unwrap_or(Value::Null);
    assert_eq!((is_heading_selected(&at_first), at_first.get("selectedRow")), (json!(false), Some(&Value::Null)), "nothing is selected at first");
    assert_eq!((is_heading_selected(&after_one), after_one.get("selectedRow")), (json!(true), Some(&Value::Null)), "Down selects the heading");
    assert_eq!(after_two.get("selectedRow"), Some(&json!(0)), "Down again selects the first place");
    assert_eq!(after_enter, (Some(target.to_string_lossy().into_owned()), (7, 7)), "Enter opens the place");
    assert_eq!(fixture.text(), "// one\nxline;\n", "what is typed then goes into the document, before the name");
}
