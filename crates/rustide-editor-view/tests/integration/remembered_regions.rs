//! Integration tests for `#region` blocks that start collapsed and for what the user has expanded (specs/editor/text-editor.md, EDITOR-150 to EDITOR-154, and
//! specs/shell/solution-folder-state.md, SOLSTATE-019).

use std::{cell::RefCell, path::Path, rc::Rc, sync::Arc};

use gpui::App;
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_editor::{BraceStructureProvider, EditorModel};
use rustide_editor_view::EditorView;
use rustide_language::SymbolRelation;
use rustide_text::{ByteOffset, ComparedSide, LineIndex, TextPosition};
use rustide_user_interface::{CommandDispatcher, DocumentEntry, RenamedFiles, SolutionService, SolutionState};
use rustide_workspace::{DocumentPlace, PlacedSelection, fixtures::SolutionOnDisk};
use serde_json::{Value, json};

use crate::{
    comparison_document::compare,
    editor_fixture::EditorFixture,
    peek_definition::{location, peek, peeking_fixture_on, run_peek},
};

/// The setting of EDITOR-150.
const SETTING: &str = "editor.collapse-regions-on-file-open";

/// A class with a block on line 3 that has another one inside on line 5, a block on line 9, and a method on line 12.
const TEXT: &str = "class A\n{\n#region Outer\nint a;\n#region Inner\nint b;\n#endregion\n#endregion\n#region Last\nint c;\n#endregion\nvoid M()\n{\n}\n}\n";

/// The lines of [`TEXT`] on which its `#region` blocks begin.
const ALL: [u64; 3] = [3, 5, 9];

/// Returns the 1-based lines on which the collapsed regions of the editor with `state` begin.
fn collapsed_in(state: &Value) -> Vec<u64> {
    let regions = state.get("regions").and_then(Value::as_array).cloned().unwrap_or_default();
    regions.iter().filter(|region| region.get("isCollapsed") == Some(&json!(true))).filter_map(|region| region.get("headerLine")?.as_u64()).collect()
}

/// Returns how many regions of `model` are collapsed.
fn count_collapsed(model: &EditorModel) -> usize {
    let regions = model.outlining().regions();
    regions.iter().filter(|region| regions.is_collapsed(region.header)).count()
}

/// Returns the 1-based lines on which the collapsed regions of the active document begin.
fn collapsed(fixture: &EditorFixture) -> Vec<u64> {
    collapsed_in(&fixture.state())
}

/// Clicks the glyph on the 1-based `line`.
fn click_glyph(fixture: &EditorFixture, line: u64) {
    assert_eq!(fixture.run("editor.toggle-outlining-at-line", &[("line", &line.to_string())]), CommandOutcome::Completed, "line {line}");
}

/// Opens the file at `path` as it is on the disk.
fn open_again(fixture: &EditorFixture, path: &Path) {
    assert_eq!(fixture.run("file.open-file", &[("path", &path.to_string_lossy())]), CommandOutcome::Completed);
    fixture.wait_for_structure();
}

/// Closes the active document and opens the file at `path` again.
fn reopen(fixture: &EditorFixture, path: &Path) {
    fixture.run("file.close", &[]);
    open_again(fixture, path);
}

/// Opens the solution `files` in `fixture`, which remembers things with the key of `files` from then on.
#[expect(clippy::expect_used, reason = "a shell that cannot be set up must fail the test that works in it")]
fn open_solution(fixture: &EditorFixture, files: &SolutionOnDisk) {
    fixture.context.update(|app| {
        SolutionState::start(app, Some(files.key_folder()));
        let service = SolutionService::main(app).expect("the shell has a solution");
        service.update(app, |solution, context| solution.open_load(files.load(), context));
    });
    fixture.settle();
}

/// Opens the solution `files` in `fixture` as [`open_solution`] does, and calls `then` in the moment in which it is open: what it remembers is asked for by
/// then, and not taken over yet.
#[expect(clippy::expect_used, reason = "a shell that cannot be set up must fail the test that works in it")]
fn open_solution_and(fixture: &EditorFixture, files: &SolutionOnDisk, then: impl FnOnce(&mut App) + 'static) {
    let _waiting = fixture.context.update(|app| {
        SolutionState::start(app, Some(files.key_folder()));
        let mut waiting = Some(then);
        let subscription = app.observe_global::<SolutionState>(move |open_app| {
            if SolutionState::folder(open_app).is_some()
                && let Some(work) = waiting.take()
            {
                work(open_app);
            }
        });
        let service = SolutionService::main(app).expect("the shell has a solution");
        service.update(app, |solution, context| solution.open_load(files.load(), context));
        subscription
    });
    fixture.settle();
}

/// Covers EDITOR-150: all blocks are collapsed as soon as there is a text to draw, blocks inside of others too, and nothing else is.
#[test]
fn open_when_a_file_has_regions_should_have_them_collapsed_with_its_text() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let path = fixture.file("A.cs", TEXT).expect("the file can be written");
    let seen = Rc::new(RefCell::new(Vec::new()));

    // Act
    let _view = fixture.context.update(|app| {
        let view = EditorView::open(path.clone(), app);
        let noted = Rc::clone(&seen);
        app.observe(&view, move |changed, observer_app| {
            if let Some(model) = changed.read(observer_app).model() {
                noted.borrow_mut().push(count_collapsed(model));
            }
        })
        .detach();
        let entry = DocumentEntry::new(&view, app);
        fixture.documents.update(app, |well, context| well.open(entry, context));
        view
    });
    fixture.settle();

    // Assert
    assert_eq!(collapsed(&fixture), ALL);
    assert_eq!(seen.borrow().first(), Some(&ALL.len()), "with the first text there is");
}

/// Covers EDITOR-151: what the user expanded is expanded again after the tab was closed, and what the user collapsed again is not.
#[test]
fn reopen_when_the_user_expanded_a_region_should_have_it_expanded() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let path = fixture.open("A.cs", TEXT).expect("the file can be opened");

    // Act
    click_glyph(&fixture, 3);
    click_glyph(&fixture, 9);
    reopen(&fixture, &path);
    let after_expanding = collapsed(&fixture);
    click_glyph(&fixture, 9);
    reopen(&fixture, &path);

    // Assert
    assert_eq!((after_expanding, collapsed(&fixture)), (vec![5], vec![5, 9]));
}

/// Covers EDITOR-150 and EDITOR-151: with the setting off blocks start expanded, except those that the user collapsed, and each value has its own memory.
#[test]
fn reopen_when_the_setting_is_off_should_have_collapsed_what_the_user_collapsed() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let path = fixture.open("A.cs", TEXT).expect("the file can be opened");
    click_glyph(&fixture, 3);
    fixture.choose_setting(SETTING, json!(false));

    // Act
    reopen(&fixture, &path);
    let at_first = collapsed(&fixture);
    click_glyph(&fixture, 9);
    reopen(&fixture, &path);
    let after_collapsing = collapsed(&fixture);
    fixture.choose_setting(SETTING, json!(true));
    reopen(&fixture, &path);

    // Assert
    assert_eq!((at_first, after_collapsing, collapsed(&fixture)), (Vec::new(), vec![9], vec![5, 9]));
}

/// Covers EDITOR-151: Toggle All Outlining counts for every block, and Stop Outlining for none.
#[test]
fn reopen_when_all_regions_were_changed_at_once_should_remember_only_toggling_all() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let path = fixture.open("A.cs", TEXT).expect("the file can be opened");

    // Act
    fixture.run("edit.stop-outlining", &[]);
    fixture.run("edit.start-automatic-outlining", &[]);
    reopen(&fixture, &path);
    let after_stopping = collapsed(&fixture);
    // Some are collapsed, so this expands all.
    fixture.run("edit.toggle-all-outlining", &[]);
    let toggled = collapsed(&fixture);
    reopen(&fixture, &path);

    // Assert
    assert_eq!((after_stopping, toggled, collapsed(&fixture)), (ALL.to_vec(), Vec::new(), Vec::new()));
}

/// Covers EDITOR-152: a block is recognized wherever it is now, and one with another name starts collapsed.
#[test]
fn reopen_when_the_file_changed_meanwhile_should_recognize_regions_by_their_names() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let path = fixture.open("A.cs", TEXT).expect("the file can be opened");
    fixture.run("edit.toggle-all-outlining", &[]);
    fixture.run("file.close", &[]);

    // Act
    fixture.file("A.cs", format!("// one\n// two\n{}", TEXT.replace("#region Last", "#region Renamed"))).expect("the file can be written");
    open_again(&fixture, &path);

    // Assert
    assert_eq!(collapsed(&fixture), [11]);
}

/// Covers EDITOR-153: a jump expands the blocks around its place, and that is not remembered.
#[test]
fn go_to_line_when_the_line_is_inside_a_collapsed_region_should_expand_it_for_now() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let path = fixture.open("A.cs", TEXT).expect("the file can be opened");

    // Act
    fixture.run("edit.go-to-line", &[("line", "6")]);
    let after_jump = collapsed(&fixture);
    reopen(&fixture, &path);

    // Assert
    assert_eq!((after_jump, collapsed(&fixture)), (vec![9], ALL.to_vec()));
}

/// Covers EDITOR-153: a command that puts the main caret or an end of its selection into a block expands it like a jump, which is not remembered. The other
/// blocks stay collapsed, and so do all when the command is refused.
#[test]
fn set_selection_when_an_end_is_inside_a_collapsed_region_should_expand_it_for_now() {
    let (outer, inner, last) = (TEXT.find("int a").unwrap_or_default(), TEXT.find("int b").unwrap_or_default(), TEXT.find("int c").unwrap_or_default());
    let cases = [
        ("editor.set-selection", outer.to_string(), "0".to_owned(), vec![5, 9]),
        ("editor.set-selection", "0".to_owned(), inner.to_string(), vec![9]),
        ("edit.insert-caret", last.to_string(), last.to_string(), vec![3, 5]),
        ("editor.set-primary-selection", last.to_string(), last.to_string(), vec![3, 5]),
        ("editor.set-selection", inner.to_string(), "nowhere".to_owned(), ALL.to_vec()),
    ];
    for (command, anchor, head, expected) in cases {
        // Arrange
        let fixture = EditorFixture::new().expect("the shell can be set up");
        let path = fixture.open("A.cs", TEXT).expect("the file can be opened");

        // Act
        fixture.run(command, &[("anchor", &anchor), ("head", &head)]);
        let after_command = collapsed(&fixture);
        reopen(&fixture, &path);

        // Assert
        assert_eq!((after_command, collapsed(&fixture)), (expected, ALL.to_vec()), "{command} from {anchor} to {head}");
    }
}

/// Covers EDITOR-153: carets that come back with a document are never hidden.
#[test]
fn put_place_when_a_caret_was_inside_a_region_should_expand_it() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let path = fixture.file("A.cs", TEXT).expect("the file can be written");
    let caret = TextPosition::new(LineIndex::new(9), ByteOffset::new(2));
    let wanted = DocumentPlace { selections: vec![PlacedSelection { anchor: caret, head: caret }], main: 0, first_line: LineIndex::new(0), first_column: 0 };

    // Act
    let entry = fixture.context.update(|app| {
        let view = EditorView::open(path, app);
        let entry = DocumentEntry::new(&view, app);
        entry.put_place(wanted.clone(), app);
        let opened = entry.clone();
        fixture.documents.update(app, |well, context| well.open(opened, context));
        entry
    });
    fixture.settle();

    // Assert
    assert_eq!(collapsed(&fixture), [3, 5]);
    assert_eq!(fixture.context.read(|app| entry.place(app)).map(|place| place.selections), Some(wanted.selections));
}

/// Covers EDITOR-150: a block that is typed into an open document stays open, and those that were collapsed stay collapsed.
#[test]
fn type_text_when_it_is_a_new_region_should_leave_it_open() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("A.cs", TEXT).expect("the file can be opened");
    fixture.run("editor.set-selection", &[("anchor", "0"), ("head", "0")]);

    // Act
    fixture.type_text("#region New\n#endregion\n");
    fixture.wait_for_structure();

    // Assert
    assert!(fixture.text().contains("#region New"), "{}", fixture.text());
    assert_eq!(collapsed(&fixture).len(), ALL.len());
    assert!(!collapsed(&fixture).contains(&1));
}

/// Covers EDITOR-089 and EDITOR-150: a block without its end is none, and the text after it is not hidden.
#[test]
fn open_when_a_region_has_no_end_should_hide_nothing() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");

    // Act
    fixture.open("A.cs", "#region A\nint a;\nint b;\n").expect("the file can be opened");
    fixture.wait_for_structure();

    // Assert
    assert_eq!(collapsed(&fixture), Vec::<u64>::new());
}

/// Covers EDITOR-150 and EDITOR-151: ten thousand blocks in a file all start collapsed, and one of them is remembered.
#[test]
fn reopen_when_a_file_has_ten_thousand_regions_should_remember_the_one_that_was_expanded() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let path = fixture.open("A.cs", &"#region A\nint a;\n#endregion\n".repeat(10_000)).expect("the file can be opened");
    let at_first = collapsed(&fixture).len();

    // Act
    click_glyph(&fixture, 15_001);
    reopen(&fixture, &path);

    // Assert
    let now = collapsed(&fixture);
    assert_eq!((at_first, now.len(), now.contains(&15_001)), (10_000, 9_999, false));
}

/// Covers EDITOR-151 and SPLIT-015: what is expanded in one pane of a split editor is remembered for the file.
#[test]
fn reopen_when_a_region_was_expanded_in_the_other_pane_should_have_it_expanded() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let path = fixture.open("A.cs", TEXT).expect("the file can be opened");
    fixture.run("window.split-editor", &[]);
    let after_splitting = collapsed(&fixture);

    // Act
    fixture.run("window.next-split-pane", &[]);
    click_glyph(&fixture, 9);
    reopen(&fixture, &path);

    // Assert
    assert_eq!((after_splitting, collapsed(&fixture)), (ALL.to_vec(), vec![3, 5]));
}

/// Covers SOLSTATE-019: what the user does while the solution's file is still being read goes before what it says: a block that is collapsed again stays
/// collapsed, one that is expanded is, and what the file says of the others counts.
#[test]
fn toggle_when_the_regions_are_still_being_read_should_go_before_what_was_remembered() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    files.add_project("Core", &["A.cs"]);
    let path = files.write("A.cs", TEXT);
    let first = EditorFixture::new().expect("the shell can be set up");
    open_solution(&first, &files);
    open_again(&first, &path);
    click_glyph(&first, 3);
    click_glyph(&first, 9);
    first.settle();
    first.quit();
    let second = EditorFixture::new().expect("the shell can be set up");
    open_again(&second, &path);

    // Act
    open_solution_and(&second, &files, |app| {
        for line in ["9", "9", "5"] {
            let named = CommandArguments::default().with("line", line.to_owned());
            assert_eq!(CommandDispatcher::run(CommandId::new("editor.toggle-outlining-at-line"), &named, app), CommandOutcome::Completed, "line {line}");
        }
    });
    second.settle();
    reopen(&second, &path);

    // Assert
    assert_eq!(collapsed(&second), [9]);
}

/// Covers SOLSTATE-019: what the solution's file says about a file that is renamed while it is being read goes along to the new name.
#[test]
fn rename_when_the_regions_are_still_being_read_should_take_them_along() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    files.add_project("Core", &["A.cs"]);
    let path = files.write("A.cs", TEXT);
    let first = EditorFixture::new().expect("the shell can be set up");
    open_solution(&first, &files);
    open_again(&first, &path);
    click_glyph(&first, 3);
    first.settle();
    first.quit();
    let second = EditorFixture::new().expect("the shell can be set up");
    let renamed = files.write("B.cs", TEXT);

    // Act
    let (old, new) = (path, renamed.clone());
    open_solution_and(&second, &files, move |app| RenamedFiles::report(app, &old, &new));
    open_again(&second, &renamed);

    // Assert
    assert_eq!(collapsed(&second), [5, 9]);
}

/// Covers EDITOR-151 and SOLSTATE-019: what was expanded in a solution is expanded again after a restart, also when it is opened with the solution at once, and
/// it is unknown without the solution.
#[test]
fn reopen_when_rustide_was_started_again_should_know_it_from_the_solution() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    files.add_project("Core", &["A.cs"]);
    let path = files.write("A.cs", TEXT);
    let first = EditorFixture::new().expect("the shell can be set up");
    open_solution(&first, &files);
    open_again(&first, &path);
    click_glyph(&first, 3);
    first.settle();
    first.quit();

    // Act
    let second = EditorFixture::new().expect("the shell can be set up");
    open_again(&second, &path);
    let without_solution = collapsed(&second);
    second.run("file.close", &[]);
    let opened = CommandArguments::default().with("path", path.to_string_lossy());
    open_solution_and(&second, &files, move |app| {
        assert_eq!(CommandDispatcher::run(CommandId::new("file.open-file"), &opened, app), CommandOutcome::Completed);
    });
    second.wait_for_structure();

    // Assert
    assert_eq!((without_solution, collapsed(&second)), (ALL.to_vec(), vec![5, 9]));
}

/// Covers SOLSTATE-019: in a solution that an agent opened, blocks start as in a file that was never seen, and what is expanded there is not written.
#[test]
fn reopen_when_an_agent_opened_the_solution_should_start_afresh_and_write_nothing() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    files.add_project("Core", &["A.cs"]);
    let path = files.write("A.cs", TEXT);
    let first = EditorFixture::new().expect("the shell can be set up");
    open_solution(&first, &files);
    open_again(&first, &path);
    click_glyph(&first, 3);
    first.settle();
    first.quit();

    // Act
    let of_agent = EditorFixture::new().expect("the shell can be set up");
    of_agent.context.update(|app| {
        CommandDispatcher::run_for(app, CommandOrigin::Agent(None), |agent_app| {
            SolutionState::start(agent_app, Some(files.key_folder()));
            let service = SolutionService::main(agent_app).expect("the shell has a solution");
            service.update(agent_app, |solution, context| solution.open_load(files.load(), context));
        });
    });
    of_agent.settle();
    open_again(&of_agent, &path);
    let at_first = collapsed(&of_agent);
    click_glyph(&of_agent, 9);
    of_agent.settle();
    reopen(&of_agent, &path);
    let while_open = collapsed(&of_agent);
    of_agent.quit();
    let later = EditorFixture::new().expect("the shell can be set up");
    open_solution(&later, &files);
    open_again(&later, &path);

    // Assert
    assert_eq!((at_first, while_open, collapsed(&later)), (ALL.to_vec(), vec![3, 5], vec![5, 9]));
}

/// Covers SOLSTATE-019: a file that is renamed takes what is remembered along.
#[test]
fn reopen_when_the_file_was_renamed_should_still_know_what_was_expanded() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let old = fixture.open("A.cs", TEXT).expect("the file can be opened");
    click_glyph(&fixture, 9);
    fixture.run("file.close", &[]);
    let new = fixture.file("B.cs", TEXT).expect("the file can be written");

    // Act
    fixture.context.update(|app| RenamedFiles::report(app, &old, &new));
    open_again(&fixture, &new);

    // Assert
    assert_eq!(collapsed(&fixture), [3, 5]);
}

/// Covers EDITOR-154: neither side of a comparison has a collapsed block.
#[test]
fn compare_when_the_texts_have_regions_should_show_everything() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");

    // Act
    let (_file, comparison) = compare(&fixture, TEXT, &TEXT.replace("int c", "int d")).expect("the comparison opens");

    // Assert
    let counts = [ComparedSide::Left, ComparedSide::Right]
        .map(|side| fixture.context.read(|app| comparison.read(app).editor(side).read(app).model().map(count_collapsed)));
    assert_eq!(counts, [Some(0), Some(0)]);
}

/// Covers EDITOR-154: the peek view shows everything, and what is collapsed in it is not remembered.
#[test]
fn peek_definition_when_the_file_has_regions_should_show_everything() {
    // Arrange
    let (fixture, service, _target) = peeking_fixture_on("class Use { Target target; }\n").expect("the fixture can be set up");
    fixture.register_structure_provider(|path| path.extension().is_some_and(|extension| extension == "cs"), Arc::new(BraceStructureProvider));
    let path = fixture.file("Regions.cs", TEXT).expect("the file can be written");
    service.set_symbol_locations(SymbolRelation::Definition, vec![location(&path, 6, 5, 6)]);

    // Act
    run_peek(&fixture);
    fixture.wait_for_structure();

    // Assert
    let editor = peek(&fixture).get("editor").cloned().unwrap_or_default();
    assert_eq!((editor["status"].as_str(), collapsed_in(&editor)), (Some("ready"), Vec::new()));
}
