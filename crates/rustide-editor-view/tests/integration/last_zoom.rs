//! Integration tests for the zoom that the user set last, at which documents open (specs/editor/text-editor.md, EDITOR-139 to EDITOR-141).

use std::{fs, path::Path, time::Duration};

use gpui::{Modifiers, ScrollDelta, point, px};
use rustide_commands::{AgentConnectionId, CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_theme::Theme;
use rustide_user_interface::{AgentFolders, CommandDispatcher, FolderPlace, SettingsRegistry};
use serde_json::{Value, json};

use crate::{
    editor_fixture::EditorFixture,
    peek_definition::{peek, peeking_fixture_on, run_peek},
    split_editor::{bounds, turn_wheel_with_ctrl, zoom_box_of},
    text_surface_shell::{SurfaceShell, numbered_lines},
};

/// The setting that keeps the zoom.
const LAST_ZOOM: &str = "editor.last-zoom";

/// The command that sets the zoom to a level in percent.
const SET_ZOOM: &str = "editor.set-zoom";

/// The command that splits the editor.
const SPLIT: &str = "window.split-editor";

/// The command that goes to the other pane.
const NEXT_PANE: &str = "window.next-split-pane";

/// The connection of an agent.
const CONNECTION: AgentConnectionId = AgentConnectionId::new(1);

/// The agent.
const AGENT: CommandOrigin = CommandOrigin::Agent(Some(CONNECTION));

/// Longer than the settings are collected before they are written.
const WRITING_WAIT: Duration = Duration::from_secs(2);

/// In how many orders the settings file and a document are read: enough for either to be first.
const ORDERS_OF_READING: u64 = 20;

/// Returns the zoom of the active document, in percent.
fn zoom(fixture: &EditorFixture) -> Option<u64> {
    fixture.state().get("zoomPercent").and_then(Value::as_u64)
}

/// Opens the file `name` and returns the zoom at which it does, in percent; `None` when it does not open.
fn zoom_of_new_document(fixture: &EditorFixture, name: &str) -> Option<u64> {
    fixture.open(name, "text\n").ok()?;
    zoom(fixture)
}

/// Runs the command `id` with `arguments` on behalf of an agent, and lets everything happen that follows from it.
fn run_for_agent(fixture: &EditorFixture, id: &'static str, arguments: &[(&str, &str)]) -> CommandOutcome {
    let arguments = arguments.iter().fold(CommandArguments::default(), |all, (name, value)| all.with(*name, *value));
    let outcome =
        fixture.context.update(|app| CommandDispatcher::run_for(app, AGENT, |agent_app| CommandDispatcher::run(CommandId::new(id), &arguments, agent_app)));
    fixture.settle();
    outcome
}

/// Returns what the settings file in `folder` has for the zoom, or `null` when it has nothing.
fn zoom_in_file(folder: &Path) -> Value {
    let settings: Value = fs::read(folder.join("settings.json")).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default();
    settings.get(LAST_ZOOM).cloned().unwrap_or_default()
}

/// Covers EDITOR-139 and EDITOR-140: whichever command the user zooms with, the next document opens at the level that this gave, and the documents that are
/// open keep theirs.
#[test]
fn open_file_when_the_user_has_zoomed_should_start_at_that_level_and_leave_the_open_documents_as_they_are() {
    // Arrange
    let commands = [("view.zoom-in", &[][..]), ("view.zoom-out", &[][..]), ("editor.zoom-200", &[][..]), (SET_ZOOM, &[("percent", "135")][..])];

    for (command, arguments) in commands {
        let fixture = EditorFixture::new().expect("the shell can be set up");
        let first = fixture.open("first.txt", "text\n").expect("the file opens");
        let at_first = zoom(&fixture);
        let second = zoom_of_new_document(&fixture, "second.txt");
        fixture.run(command, arguments);
        let zoomed = zoom(&fixture);

        // Act
        let opened = zoom_of_new_document(&fixture, "third.txt");

        // Assert
        fixture.run("window.activate-document", &[("path", &first.to_string_lossy())]);
        assert_eq!((at_first, second), (Some(100), Some(100)), "case: {command}: documents open at 100% until the user zooms");
        assert!(zoomed.is_some() && zoomed != second, "case: {command}: the document was zoomed: {zoomed:?}");
        assert_eq!(opened, zoomed, "case: {command}");
        assert_eq!(zoom(&fixture), at_first, "case: {command}: a document that was open keeps its zoom");
    }
}

/// Covers EDITOR-139: a file that is opened again starts at the last level too, whatever zoom it had before it was closed.
#[test]
fn open_file_when_the_document_was_closed_at_another_zoom_should_start_at_the_last_level() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let first = fixture.open("first.txt", "text\n").expect("the file opens");
    fixture.open("second.txt", "text\n").expect("the file opens");
    fixture.run(SET_ZOOM, &[("percent", "70")]);
    fixture.run("window.close-document", &[("path", &first.to_string_lossy())]);

    // Act
    let opened = zoom_of_new_document(&fixture, "first.txt");

    // Assert
    assert_eq!(opened, Some(70));
}

/// Covers EDITOR-140: a level that the editor has already is one that the user set last as well.
#[test]
fn set_zoom_when_the_editor_has_the_level_already_should_count_as_the_last_level() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let first = fixture.open("first.txt", "text\n").expect("the file opens");
    fixture.run(SET_ZOOM, &[("percent", "70")]);
    fixture.open("second.txt", "text\n").expect("the file opens");
    fixture.run(SET_ZOOM, &[("percent", "200")]);
    fixture.run("window.activate-document", &[("path", &first.to_string_lossy())]);
    let before = zoom(&fixture);

    // Act
    let outcome = fixture.run(SET_ZOOM, &[("percent", "70")]);

    // Assert
    assert_eq!((before, outcome), (Some(70), CommandOutcome::Completed));
    assert_eq!(zoom_of_new_document(&fixture, "third.txt"), Some(70));
}

/// Covers EDITOR-140 and SPLIT-022: in a split editor the level of the pane that was zoomed last counts. Going to the other pane and removing the split set
/// none.
#[test]
fn open_file_when_a_pane_of_a_split_editor_was_zoomed_should_start_at_the_level_of_that_pane() {
    // Arrange
    let cases = [("the split stays", None), ("the pane that was zoomed last goes", Some("upper")), ("the pane that was zoomed last stays", Some("lower"))];

    for (case, keep) in cases {
        let fixture = EditorFixture::new().expect("the shell can be set up");
        fixture.open("first.txt", "text\n").expect("the file opens");
        fixture.run(SPLIT, &[]);
        fixture.run(NEXT_PANE, &[]);
        fixture.run(SET_ZOOM, &[("percent", "70")]);
        fixture.run(NEXT_PANE, &[]);
        fixture.run(SET_ZOOM, &[("percent", "150")]);
        fixture.run(NEXT_PANE, &[]);
        let in_upper = zoom(&fixture);
        if let Some(pane) = keep {
            fixture.run("window.remove-split", &[("keep", pane)]);
        }

        // Act
        let opened = zoom_of_new_document(&fixture, "second.txt");

        // Assert
        assert_eq!(in_upper, Some(70), "case: {case}: each pane has its own zoom");
        assert_eq!(opened, Some(150), "case: {case}");
    }
}

/// Covers EDITOR-139 and SPLIT-023: a new pane starts at the level of the pane it is split from, not at the last one.
#[test]
fn split_editor_when_another_document_was_zoomed_last_should_start_the_new_pane_at_the_level_of_its_editor() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let first = fixture.open("first.txt", "text\n").expect("the file opens");
    fixture.open("second.txt", "text\n").expect("the file opens");
    fixture.run(SET_ZOOM, &[("percent", "150")]);
    fixture.run("window.activate-document", &[("path", &first.to_string_lossy())]);

    // Act
    fixture.run(SPLIT, &[]);

    // Assert
    let state = fixture.state();
    let of_pane = |pane: usize| state.pointer(&format!("/split/panes/{pane}/zoomPercent")).and_then(Value::as_u64);
    assert_eq!((of_pane(0), of_pane(1)), (Some(100), Some(100)));
    assert_eq!(zoom_of_new_document(&fixture, "third.txt"), Some(150), "the split set no level");
}

/// Covers EDITOR-140 and SPLIT-022: Ctrl with the wheel counts for the pane under the pointer, also when that pane does not have the focus.
#[test]
fn open_file_when_the_wheel_zoomed_a_pane_should_start_at_the_level_of_that_pane() {
    for selector in ["editor-pane-upper", "editor-pane-lower"] {
        // Arrange
        let mut shell = SurfaceShell::new("notes.txt", &numbered_lines(200)).expect("the window can be opened");
        shell.run(SPLIT, &[]);
        shell.draw();
        for _ in 0..3 {
            turn_wheel_with_ctrl(&mut shell, selector, ScrollDelta::Lines(point(0.0, 1.0)));
        }

        // Act
        let opened = zoom_of_new_document(&shell.fixture, "second.txt");

        // Assert
        assert_eq!(opened, Some(130), "case: {selector}: three steps of the wheel");
    }
}

/// Covers EDITOR-140 and EDITOR-042: a level typed into the zoom box counts, and so does one chosen from its list.
#[test]
fn open_file_when_a_level_was_given_in_the_zoom_box_should_start_at_it() {
    // Arrange
    let mut shell = SurfaceShell::new("notes.txt", &numbered_lines(200)).expect("the window can be opened");
    shell.run(SPLIT, &[]);
    shell.draw();
    let in_box = zoom_box_of(&mut shell, "editor-pane-upper");
    shell.window.simulate_click(in_box, Modifiers::none());
    shell.draw();
    shell.window.simulate_input("135%");
    shell.window.simulate_keystrokes("enter");
    shell.draw();

    // Act
    let after_typing = zoom_of_new_document(&shell.fixture, "second.txt");
    shell.run(SPLIT, &[]);
    shell.draw();
    let in_lower_box = zoom_box_of(&mut shell, "editor-pane-lower");
    let arrow = point(bounds(&mut shell, "editor-pane-lower").left() + px(Theme::dark().metrics.zoom_box_width.get() - 4.0), in_lower_box.y);
    shell.window.simulate_click(arrow, Modifiers::none());
    shell.draw();
    let sixth_row = bounds(&mut shell, "menu-0-row-5");
    shell.window.simulate_click(sixth_row.center(), Modifiers::none());
    shell.draw();
    let after_choosing = zoom_of_new_document(&shell.fixture, "third.txt");

    // Assert
    assert_eq!((after_typing, after_choosing), (Some(135), Some(200)));
}

/// Covers EDITOR-139 and EDITOR-140: an agent zooms its editor and nothing else, and a document that it opens starts at the user's level as well.
#[test]
fn set_zoom_when_an_agent_runs_it_should_not_change_the_level_that_documents_start_at() {
    // Arrange
    let zooms: [(&str, &[(&str, &str)]); 3] = [(SET_ZOOM, &[("percent", "70")]), ("view.zoom-in", &[]), ("editor.zoom-50", &[])];

    for users_level in [None, Some(150)] {
        for (command, arguments) in zooms {
            let fixture = EditorFixture::new().expect("the shell can be set up");
            fixture.open("first.txt", "text\n").expect("the file opens");
            if let Some(level) = users_level {
                fixture.run(SET_ZOOM, &[("percent", &level.to_string())]);
            }
            let before = zoom(&fixture);
            let by_agent = fixture.file("by-agent.txt", "text\n").expect("the file can be written");
            let folder = by_agent.parent().map_or_default(Path::to_path_buf);
            fixture.context.update(|app| AgentFolders::give(app, CONNECTION, vec![FolderPlace::new(&folder).follow()]));

            // Act
            let outcome = run_for_agent(&fixture, command, arguments);

            // Assert
            let after = zoom(&fixture);
            let opened_by_user = zoom_of_new_document(&fixture, "second.txt");
            run_for_agent(&fixture, "file.open-file", &[("path", &by_agent.to_string_lossy())]);
            let expected = users_level.or(Some(100));
            assert_eq!(outcome, CommandOutcome::Completed, "case: {command}, {users_level:?}");
            assert!(after.is_some() && after != before, "case: {command}, {users_level:?}: the agent zoomed the editor: {after:?}");
            assert_eq!(opened_by_user, expected, "case: {command}, {users_level:?}: the user opens a document");
            assert_eq!(fixture.active_path(), Some(by_agent.to_string_lossy().into_owned()), "case: {command}, {users_level:?}");
            assert_eq!(zoom(&fixture), expected, "case: {command}, {users_level:?}: the agent opens a document");
        }
    }
}

/// Covers EDITOR-140: a level that is refused does not count.
#[test]
fn set_zoom_when_the_level_is_refused_should_leave_the_last_level_as_it_is() {
    for refused in ["401", "19", "135.5", "big", ""] {
        // Arrange
        let fixture = EditorFixture::new().expect("the shell can be set up");
        fixture.open("first.txt", "text\n").expect("the file opens");
        fixture.run(SET_ZOOM, &[("percent", "150")]);

        // Act
        let outcome = fixture.run(SET_ZOOM, &[("percent", refused)]);

        // Assert
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "case: {refused:?}: {outcome:?}");
        assert_eq!(zoom_of_new_document(&fixture, "second.txt"), Some(150), "case: {refused:?}");
    }
}

/// Covers EDITOR-140 and PEEK-005: the editor inside a peek view starts at 100% whatever the last level is, and zooming it sets none.
#[test]
fn peek_definition_when_the_user_has_zoomed_should_zoom_the_editor_inside_by_itself() {
    // Arrange
    let (fixture, _service, _target) = peeking_fixture_on("class Use { Target target; }\n").expect("the fixture can be set up");
    fixture.run(SET_ZOOM, &[("percent", "150")]);

    // Act
    run_peek(&fixture);

    // Assert
    let at_first = peek(&fixture)["editor"]["zoomPercent"].clone();
    fixture.run(SET_ZOOM, &[("percent", "70")]);
    let zoomed = peek(&fixture)["editor"]["zoomPercent"].clone();
    assert_eq!((at_first, zoomed), (json!(100), json!(70)), "the editor inside has a zoom of its own");
    assert_eq!(zoom(&fixture), Some(150), "the document keeps its own");
    assert_eq!(zoom_of_new_document(&fixture, "second.txt"), Some(150), "the zoom of the editor inside is not the last level");
}

/// Covers EDITOR-139 and EDITOR-141: the level is there after a restart, where the settings file has it as a number.
#[test]
fn open_file_when_rustide_starts_again_should_start_at_the_level_of_the_run_before() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let start = || EditorFixture::with_settings_folder(Some(folder.path())).expect("the shell can be set up");
    let fixture = start();
    fixture.open("first.txt", "text\n").expect("the file opens");
    fixture.run(SET_ZOOM, &[("percent", "135")]);
    fixture.quit();

    // Act
    let opened = zoom_of_new_document(&start(), "second.txt");

    // Assert
    assert_eq!(zoom_in_file(folder.path()), json!(135));
    assert_eq!(opened, Some(135));
}

/// Covers EDITOR-141: steps that follow each other quickly are written once, later than they are made.
#[test]
fn zoom_in_when_repeated_quickly_should_write_the_settings_file_once_for_all_steps() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let fixture = EditorFixture::with_settings_folder(Some(folder.path())).expect("the shell can be set up");
    fixture.open("first.txt", "text\n").expect("the file opens");
    let mut while_zooming = Vec::new();

    // Act
    for level in ["110", "120", "130"] {
        fixture.run(SET_ZOOM, &[("percent", level)]);
        while_zooming.push(zoom_in_file(folder.path()));
    }
    fixture.context.executor().advance_clock(WRITING_WAIT);
    fixture.settle();

    // Assert
    assert_eq!(while_zooming, [Value::Null, Value::Null, Value::Null], "no step writes the file by itself");
    assert_eq!(zoom_in_file(folder.path()), json!(130));
}

/// Covers EDITOR-141: what the settings file has counts when it is a whole number from 20 to 400, and as 100% when it is anything else.
#[test]
fn open_file_when_the_settings_file_has_a_level_should_start_at_it_or_at_100_percent_when_it_is_none() {
    // Arrange
    let cases = [
        (json!(20), 20),
        (json!(400), 400),
        (json!(19), 100),
        (json!(401), 100),
        (json!(-150), 100),
        (json!(1_000_000), 100),
        (json!(150.5), 100),
        (json!("150"), 100),
        (json!(null), 100),
        (json!([150]), 100),
        (json!({ "percent": 150 }), 100),
    ];

    for (value, expected) in cases {
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        fs::write(folder.path().join("settings.json"), json!({ LAST_ZOOM: value }).to_string()).expect("the settings file can be written");
        let fixture = EditorFixture::with_settings_folder(Some(folder.path())).expect("the shell can be set up");

        // Act
        let opened = zoom_of_new_document(&fixture, "first.txt");

        // Assert
        assert_eq!(opened, Some(expected), "case: {value}");
    }
}

/// Covers EDITOR-139: a document that is opened while the settings file is still being read waits for the level in it, whichever of the two files is read
/// first.
#[test]
fn open_file_when_the_settings_are_still_being_read_should_start_at_the_level_in_them() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    fs::write(folder.path().join("settings.json"), json!({ LAST_ZOOM: 150 }).to_string()).expect("the settings file can be written");

    for seed in 0..ORDERS_OF_READING {
        let fixture = EditorFixture::with_seed(seed).expect("the shell can be set up");
        let path = fixture.file("first.txt", "text\n").expect("the file can be written");
        let arguments = CommandArguments::default().with("path", path.to_string_lossy());

        // Act
        let outcome = fixture.context.update(|app| {
            SettingsRegistry::start(app, Some(folder.path().to_path_buf()));
            CommandDispatcher::run(CommandId::new("file.open-file"), &arguments, app)
        });
        fixture.settle();

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "seed: {seed}");
        assert_eq!((fixture.status().as_str(), zoom(&fixture)), ("ready", Some(150)), "seed: {seed}");
    }
}

/// Covers EDITOR-141 and ADR 0004: the level is a registered setting, with a description.
#[test]
fn register_text_editor_when_called_should_register_the_setting_of_the_last_zoom() {
    // Act
    let fixture = EditorFixture::new().expect("the shell can be set up");

    // Assert
    let registered = fixture.setting_names();
    assert!(registered.contains(&LAST_ZOOM), "{registered:?}");
}
