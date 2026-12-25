//! Integration tests for what the text editor does as a text surface: reading, selecting, scrolling and telling of changes, and who may use it
//! (QUICKFIND-004, QUICKFIND-010, QUICKFIND-011, QUICKFIND-014; AGENTS.md rules 24, 25 and 63).

use std::{cell::Cell, path::Path, rc::Rc, slice};

use gpui::App;
use rustide_commands::{AgentConnectionId, CommandArguments, CommandId, CommandOrigin};
use rustide_text::{Bias, ByteOffset, TextVersion};
use rustide_user_interface::{AgentFolders, ClosedFolder, ClosedFolders, CommandDispatcher, FolderPlace, TextSurfaceHandle};
use serde_json::{Value, json};

use crate::{
    editor_fixture::EditorFixture,
    text_surface_shell::{LOWER, SurfaceShell, line_range, lower_fill, numbered_lines, offsets, surface_of},
};

/// What an agent is told about the closed folder of these tests.
const REFUSAL: &str = "This did not run. The folder is closed.";

/// Returns a text with the word "needle" in a region that begins in line 401, with many lines before and after it.
fn needle_in_a_region() -> String {
    format!("{}block\n{{\n    needle;\n}}\n{}", "hay\n".repeat(400), "hay\n".repeat(400))
}

/// Returns how many places the navigation history has.
fn place_count(shell: &SurfaceShell) -> usize {
    shell.fixture.navigation_history().get("rows").and_then(Value::as_array).map_or(0, Vec::len)
}

#[test]
fn reading_when_a_document_is_open_should_give_its_text_selection_and_the_part_in_view() {
    // Arrange
    let text = numbered_lines(500);
    let mut shell = SurfaceShell::new("Long.txt", &text).expect("the document opens");
    let selected = line_range(&text, 3);
    shell.run("editor.set-selection", &[("anchor", &selected.end.to_string()), ("head", &selected.start.to_string())]);

    // Act
    let (snapshot, selection, visible) = shell.read(|surface, app| (surface.text_snapshot(app), surface.selected_range(app), surface.visible_range(app)));

    // Assert
    assert_eq!(snapshot.map(|snapshot| snapshot.to_text()).as_ref(), Some(&text));
    assert_eq!(selection, Some(offsets(selected)), "from its start to its end, whatever the direction");
    let visible = visible.expect("the document was drawn");
    assert_eq!(visible.start, ByteOffset::new(0), "the view is at the top");
    let end = visible.end.get();
    assert!(end > line_range(&text, 10).end && end < line_range(&text, 400).start, "the part ends at {end}, the lines are {:?}", shell.lines_in_view());
}

/// Covers AGENTS.md rule 25.
#[test]
fn map_offset_when_the_text_was_edited_should_say_where_an_offset_is_now() {
    // Arrange
    let mut shell = SurfaceShell::new("Short.txt", "one two").expect("the document opens");
    let version = shell.read(TextSurfaceHandle::text_snapshot).expect("the document has its text").version();
    shell.run("editor.insert-text", &[("text", "new ")]);

    // Act
    let mapped = shell.read(|surface, app| {
        [(4, version, Bias::Left), (0, version, Bias::Left), (0, version, Bias::Right), (0, TextVersion::new(u64::MAX), Bias::Left)]
            .map(|(offset, of_version, bias)| surface.map_offset(ByteOffset::new(offset), of_version, bias, app).map(ByteOffset::get))
    });

    // Assert
    assert_eq!(mapped, [Some(8), Some(0), Some(4), None], "the text does not know the last version");
}

/// Covers QUICKFIND-011, QUICKFIND-014, QUICKFIND-019 and NAVHIST-020: one selection, the region that hides it open, the place in view, and one jump.
#[test]
fn select_range_when_the_place_is_far_away_in_a_collapsed_region_should_show_it_and_record_one_jump() {
    // Arrange
    let text = needle_in_a_region();
    let mut shell = SurfaceShell::new("Block.cs", &text).expect("the document opens");
    shell.run("editor.toggle-outlining-at-line", &[("line", "401")]);
    shell.run("edit.insert-caret", &[("anchor", "8")]);
    let (count_before, start) = (place_count(&shell), text.find("needle").expect("the text has the word"));

    // Act
    shell.update(|surface, app| surface.select_range(offsets(start..start + 6), app));

    // Assert
    let state = shell.fixture.state();
    assert_eq!(state["selection"], json!({ "anchor": start, "head": start + 6 }), "the caret is at the end");
    assert_eq!(state["selections"].as_array().map(Vec::len), Some(1));
    assert_eq!(state["regions"][0]["isCollapsed"], false);
    assert!(shell.is_in_view(403), "line 403 is not among {:?}", shell.lines_in_view());
    assert_eq!(place_count(&shell), count_before + 1, "{}", shell.fixture.navigation_history());
}

/// Covers NAVHIST-020: a place that is near is no jump.
#[test]
fn select_range_when_the_place_is_near_should_record_no_jump() {
    // Arrange
    let text = numbered_lines(50);
    let mut shell = SurfaceShell::new("Short.txt", &text).expect("the document opens");
    let before = place_count(&shell);

    // Act
    shell.update(|surface, app| surface.select_range(offsets(line_range(&text, 4)), app));

    // Assert
    assert_eq!(place_count(&shell), before);
}

/// Covers QUICKFIND-010 and QUICKFIND-014: only the view moves. A collapsed region stays so, and the line that stands for it is shown.
#[test]
fn show_range_when_the_place_is_out_of_view_should_scroll_and_change_nothing_else() {
    // Arrange
    let text = needle_in_a_region();
    let mut shell = SurfaceShell::new("Block.cs", &text).expect("the document opens");
    shell.run("editor.toggle-outlining-at-line", &[("line", "401")]);
    let all_but_the_view = |surface_shell: &SurfaceShell| {
        let state = surface_shell.fixture.state();
        (state["selections"].clone(), state["regions"].clone(), state["version"].clone(), surface_shell.fixture.navigation_history())
    };
    let (before, was_in_view) = (all_but_the_view(&shell), shell.is_in_view(401));
    let start = text.find("needle").expect("the text has the word");

    // Act
    shell.update(|surface, app| surface.show_range(offsets(start..start + 6), app));

    // Assert
    assert!(!was_in_view && shell.is_in_view(401), "line 401 is not among {:?}", shell.lines_in_view());
    assert_eq!(all_but_the_view(&shell), before);
}

/// Covers QUICKFIND-010: what is in view already does not move.
#[test]
fn show_range_when_the_place_is_in_view_should_not_scroll() {
    // Arrange
    let text = numbered_lines(500);
    let mut shell = SurfaceShell::new("Long.txt", &text).expect("the document opens");
    shell.update(|surface, app| surface.show_range(offsets(line_range(&text, 250)), app));
    let (first, last) = shell.lines_in_view();
    let line = usize::try_from(u64::midpoint(first, last)).expect("the text has few lines");

    // Act
    shell.update(|surface, app| surface.show_range(offsets(line_range(&text, line)), app));

    // Assert
    assert_eq!(shell.lines_in_view(), (first, last));
}

/// Covers QUICKFIND-004: the view can go back to where it was, and not past the end of a text that has become shorter. Neither is a movement of the caret.
#[test]
fn scroll_to_place_when_the_view_has_moved_should_bring_it_back() {
    // Arrange
    let text = numbered_lines(500);
    let mut shell = SurfaceShell::new("Long.txt", &text).expect("the document opens");
    shell.update(|surface, app| surface.show_range(offsets(line_range(&text, 250)), app));
    let in_view = shell.lines_in_view();
    let place = shell.read(TextSurfaceHandle::scroll_place).expect("the document is open");
    shell.update(|surface, app| surface.show_range(offsets(line_range(&text, 1)), app));
    let (moved, history) = (shell.lines_in_view(), shell.fixture.navigation_history());

    // Act
    shell.update(|surface, app| surface.scroll_to_place(place, app));
    let back = (shell.lines_in_view(), shell.fixture.selection(), shell.fixture.navigation_history());
    shell.run("edit.select-all", &[]);
    shell.run("editor.insert-text", &[("text", "short\ntext")]);
    shell.update(|surface, app| surface.scroll_to_place(place, app));

    // Assert
    assert_ne!(moved, in_view);
    assert_eq!(back, (in_view, (0, 0), history));
    assert!((1..=2).contains(&shell.lines_in_view().0), "{:?}", shell.lines_in_view());
}

/// Covers AGENTS.md rule 22: without a window nothing is in view, and what was to be shown is shown once the text is drawn.
#[test]
fn show_range_when_there_is_no_window_yet_should_show_the_place_with_the_first_drawing() {
    for is_selecting in [false, true] {
        // Arrange
        let mut fixture = EditorFixture::new().expect("the shell can be set up");
        let text = numbered_lines(500);
        fixture.open("Long.txt", &text).expect("the document opens");
        let surface = surface_of(&fixture).expect("the document shows a text");
        let visible = fixture.context.read(|app| surface.visible_range(app));
        let place = offsets(line_range(&text, 300));

        // Act
        fixture.context.update(|app| if is_selecting { surface.select_range(place, app) } else { surface.show_range(place, app) });
        let window = fixture.open_window();

        // Assert
        window.run_until_parked();
        assert_eq!(visible, None);
        let state = fixture.state();
        let first = state["firstVisibleLine"].as_u64().unwrap_or_default();
        let row_count = state["visibleRowCount"].as_u64().unwrap_or_default();
        assert!((first..first + row_count).contains(&300), "selecting: {is_selecting}: {row_count} rows from {first}");
    }
}

/// Covers QUICKFIND-018: the feature hears of edits, caret movements and scrolling, until it no longer wants to.
#[test]
fn observe_when_the_view_changes_should_tell_while_the_subscription_is_kept() {
    // Arrange
    let mut shell = SurfaceShell::new("Long.txt", &numbered_lines(500)).expect("the document opens");
    let count = Rc::new(Cell::new(0_usize));
    let counted = Rc::clone(&count);
    let callback: Rc<dyn Fn(&mut App)> = Rc::new(move |_| counted.set(counted.get() + 1));
    let subscription = shell.update(|surface, app| surface.observe(app, callback)).expect("the document is open");
    let changes: [(&str, &[(&str, &str)]); 3] = [("editor.insert-text", &[("text", "x")]), ("editor.caret-down", &[]), ("editor.scroll-line-down", &[])];

    for (command, arguments) in changes {
        let before = count.get();

        // Act
        shell.run(command, arguments);

        // Assert
        assert!(count.get() > before, "{command} was not told");
    }
    drop(subscription);
    let before = count.get();
    shell.run("editor.insert-text", &[("text", "x")]);
    assert_eq!(count.get(), before, "nobody listens any more");
}

#[test]
fn id_when_documents_differ_should_tell_them_apart() {
    // Arrange
    let shell = SurfaceShell::new("First.txt", "one").expect("the document opens");
    let again = surface_of(&shell.fixture).expect("the document shows a text");
    shell.fixture.open("Second.txt", "two").expect("the document opens");
    let other = surface_of(&shell.fixture).expect("the document shows a text");

    // Act
    let ids = [shell.surface.id(), again.id(), other.id()];

    // Assert
    assert!(ids[0] == ids[1] && ids[0] != ids[2], "{ids:?}");
}

/// Covers QUICKFIND-006: a feature that keeps the surface does not keep the document, and nothing that it does then has an effect.
#[test]
fn using_when_the_document_was_closed_should_give_nothing_and_do_nothing() {
    // Arrange
    let mut shell = SurfaceShell::new("First.txt", "one two").expect("the document opens");
    let marks = shell.marks(slice::from_ref(&(0..3)));
    let place = shell.read(TextSurfaceHandle::scroll_place).expect("the document is open");
    let was_open = shell.surface.is_open();
    shell.run("window.close-document", &[]);
    shell.fixture.open("Second.txt", "one two").expect("the document opens");

    // Act
    let is_observed = shell.update(|surface, app| {
        surface.select_range(offsets(4..7), app);
        surface.show_range(offsets(4..7), app);
        surface.scroll_to_place(place, app);
        surface.set_marks(&LOWER, Some(marks), app);
        surface.observe(app, Rc::new(|_| {})).is_some()
    });

    // Assert
    assert!(was_open && !shell.surface.is_open() && !is_observed);
    let has_something = shell.read(|surface, app| {
        surface.text_snapshot(app).is_some()
            || surface.selected_range(app).is_some()
            || surface.visible_range(app).is_some()
            || surface.scroll_place(app).is_some()
            || surface.map_offset(ByteOffset::new(0), TextVersion::default(), Bias::Left, app).is_some()
    });
    assert!(!has_something);
    assert_eq!(shell.fixture.selection(), (0, 0), "the other document is untouched");
    assert!(shell.painted(lower_fill).is_empty(), "the other document has no marks");
}

/// Covers AGENTS.md rule 63 and MCPOPTIONS-054: a command of an agent gets no surface of a closed document. One that the user has goes on working meanwhile.
#[test]
fn text_surface_when_the_document_is_closed_to_agents_should_refuse_an_agent_only() {
    // Arrange
    let mut shell = SurfaceShell::new("Closed.txt", "one two").expect("the document opens");
    let path = shell.fixture.active_path().expect("a document is open");
    let folder = Path::new(&path).parent().expect("the file is in a folder").to_path_buf();
    // The agent may use what is around the folder, since of a place outside it is not told that it is closed (MCPOPTIONS-062).
    let connection = AgentConnectionId::new(1);
    let around = folder.parent().map(|parent| FolderPlace::new(parent).follow()).expect("the folder is in another one");
    shell.fixture.context.update(|app| {
        AgentFolders::give(app, connection, vec![around]);
        ClosedFolders::close(app, ClosedFolder::new(folder, REFUSAL));
    });
    let entry = shell.fixture.context.read(|app| shell.fixture.documents.read(app).active().cloned()).expect("a document is open");

    for (origin, place, expected) in [(CommandOrigin::Agent(Some(connection)), 4..7, Err(REFUSAL.to_owned())), (CommandOrigin::User, 0..3, Ok(true))] {
        // Act
        let (taken, selected) = shell.update(|surface, app| {
            CommandDispatcher::run_for(app, origin, |origin_app| {
                surface.select_range(offsets(place.clone()), origin_app);
                (entry.text_surface(origin_app).map(|taken| taken.is_some()), surface.selected_range(origin_app))
            })
        });

        // Assert
        assert_eq!(taken, expected, "{origin:?}");
        assert_eq!(selected, Some(offsets(place)), "{origin:?}: the surface that the user has goes on working");
    }
}

/// Covers AGENTS.md rule 24: while the file loads there is no text yet, and asking for it does not wait.
#[test]
fn text_snapshot_when_the_file_is_still_loading_should_be_none() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let path = fixture.file("Slow.txt", "one").expect("the file can be written");
    let arguments = CommandArguments::default().with("path", path.to_string_lossy());
    fixture.context.update(|app| CommandDispatcher::run(CommandId::new("file.open-file"), &arguments, app));
    let surface = surface_of(&fixture).expect("the document will show a text");
    let status = fixture.status();

    // Act
    let while_loading = fixture.context.read(|app| (surface.text_snapshot(app).is_some(), surface.selected_range(app)));

    // Assert
    assert_eq!((status.as_str(), while_loading), ("loading", (false, None)));
    fixture.settle();
    assert_eq!(fixture.context.read(|app| surface.text_snapshot(app)).map(|snapshot| snapshot.to_text()), Some("one".to_owned()));
}

/// Covers QUICKFIND-034 and QUICKFIND-038: what a feature needs to know to limit a search: the carets, a selected rectangle and the structure of the text.
#[test]
fn reading_when_a_rectangle_is_selected_should_give_what_it_has_in_each_line() {
    // Arrange
    let mut shell = SurfaceShell::new("Cart.cs", "cart\n\ncarts\n").expect("the document opens");
    let before = shell.read(|surface, app| (surface.caret_count(app), surface.selected_rectangle(app)));

    // Act
    for command in ["editor.column-extend-down", "editor.column-extend-down", "editor.column-extend-right"] {
        shell.run(command, &[]);
    }

    // Assert
    let (carets, rectangle, structure) =
        shell.read(|surface, app| (surface.caret_count(app), surface.selected_rectangle(app), surface.structure_provider(app).is_some()));
    assert_eq!(before, (Some(1), None));
    assert_eq!((carets, rectangle, structure), (Some(3), Some(vec![offsets(0..1), offsets(6..7)]), true));
}
