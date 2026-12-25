//! Behavior tests for the requirements in specs/debugger/running-and-stepping.md about where the next statement of a paused program may lead
//! (DEBUGRUN-040, DEBUGRUN-043, DEBUGRUN-044), with what specs/options/mcp-page.md says of the files of agents (MCPOPTIONS-054, MCPOPTIONS-055,
//! MCPOPTIONS-059) and specs/editor/split-editor.md of the two panes of an editor (SPLIT-015). The debugger names the file of the newest frame, and the
//! program that is debugged decides what the debugger names, so the name is hostile input: it can lead out of the solution, into a folder that is closed to
//! agents, or to something that is no file.

use std::fs;

use gpui::VisualTestContext;
use rustide_commands::CommandOutcome;
use rustide_editor_view::register_text_editor;
use rustide_theme::{Theme, ThemeColor, ThemeColors};
use rustide_user_interface::to_color;
use serde_json::{Value, json};

use crate::debugging_shell::{CONTINUE, DebuggingShell, START, STEP_OVER};

/// The state that tells the next statement (DEBUGRUN-045).
const NEXT_STATEMENT: &str = "debug.next-statement";

/// The text of the file in which the program of these tests pauses. Its seventh and eighth line are statements that begin at the ninth column.
const SOURCE: &str = "namespace Shop;\n\nclass Vault\n{\n    decimal Total()\n    {\n        var total = Sum(prices);\n        return total;\n    }\n}\n";

/// The name of the file that holds [`SOURCE`], which no other document of these tests has.
const FILE_NAME: &str = "Vault.cs";

/// Where the statement of the seventh line is, as the debugger tells it: the lines and columns of its beginning and of its end.
const SEVENTH: [u32; 4] = [7, 9, 7, 33];

/// Where the statement of the eighth line is.
const EIGHTH: [u32; 4] = [8, 9, 8, 22];

/// The device that takes everything and holds nothing, as Windows names it. Reading it ends at once, so a test that opens it by mistake does no harm.
#[cfg(windows)]
const NULL_DEVICE: &str = r"\\.\NUL";

/// Sets up the debugging shell with the text editor, which opens every file, as it does in Rustide.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn shell_with_text_editor() -> Result<DebuggingShell, String> {
    let debugging = DebuggingShell::new()?;
    debugging.shell.context.update(register_text_editor).map_err(|error| error.to_string())?;
    Ok(debugging)
}

/// Returns a frame of the call stack as the protocol writes it, at `place` of the file that the debugger names `path`.
fn frame_at(path: &str, place: [u32; 4]) -> Value {
    let [line, column, end_line, end_column] = place;
    let source = json!({"name": FILE_NAME, "path": path});
    json!({"id": 10, "name": "Vault.Total()", "line": line, "column": column, "endLine": end_line, "endColumn": end_column, "moduleId": "m", "source": source})
}

/// Returns the paths of the open documents, as the state `shell.documents` lists them.
fn open_documents(debugging: &DebuggingShell) -> Vec<String> {
    let documents = debugging.shell.state("shell.documents");
    let listed = documents.get("documents").and_then(Value::as_array).cloned().unwrap_or_default();
    listed.iter().filter_map(|document| document.get("path").and_then(Value::as_str).map(str::to_owned)).collect()
}

/// Returns the state of the next statement.
fn statement(debugging: &DebuggingShell) -> Value {
    debugging.shell.state(NEXT_STATEMENT)
}

/// Waits until the state of the next statement says that an open document shows the mark, and returns whether that happened in time.
fn wait_for_mark(debugging: &DebuggingShell) -> bool {
    debugging.shell.wait_until_shown(|waiting| waiting.state(NEXT_STATEMENT).get("isMarked") == Some(&json!(true)))
}

/// Returns how many quads `window` has painted in `color` of the theme, after drawing what there is to draw.
fn painted_in(window: &mut VisualTestContext, color: fn(&ThemeColors) -> ThemeColor) -> usize {
    window.run_until_parked();
    window.update(|drawn, _| drawn.refresh());
    window.run_until_parked();
    let wanted = to_color(color(&Theme::dark().colors));
    window.update(|drawn, _| drawn.painted_quads()).iter().filter(|quad| quad.background.as_solid() == Some(wanted)).count()
}

/// Covers DEBUGRUN-040 and DEBUGRUN-044: the file of the next statement need not belong to the solution. For a person who debugs, a file in another folder
/// comes to the front as a document, and its statement gets the mark.
#[test]
fn pause_when_a_person_debugs_and_the_file_is_outside_the_folder_of_the_solution_should_show_and_mark_the_statement() {
    // Arrange
    let debugging = shell_with_text_editor().expect("the shell can be set up");
    let elsewhere = tempfile::tempdir().expect("a folder can be made");
    let vault = elsewhere.path().join(FILE_NAME);
    fs::write(&vault, SOURCE).expect("the source file can be written");
    debugging.fake_adapter.set_frames(vec![frame_at(&vault.to_string_lossy(), SEVENTH)]);

    // Act
    debugging.start_paused().expect("the program pauses");
    let is_marked = wait_for_mark(&debugging);

    // Assert
    assert!(is_marked, "the statement is not marked: {}", statement(&debugging));
    let open = open_documents(&debugging);
    assert!(open.iter().any(|path| path.ends_with(FILE_NAME)), "the file of the next statement is not open: {open:?}");
}

/// Covers MCPOPTIONS-055, MCPOPTIONS-059 and MCPOPTIONS-054 with DEBUGRUN-040: what a command of an agent leaves for later is checked like the command, and
/// Rustide looks at the folders of the agent wherever it opens a file for it, however the file was named. So a program that an agent started and stepped
/// under the debugger opens no file for the agent that lies outside its folders or in the folder `.rt` beside the solution, wherever the debugger says the
/// program is.
///
/// What is wrong: the file that the frame names is opened on behalf of Rustide, which may use every file, so the agent gets a document of a file outside
/// its folders, and of one in a closed folder, and reads it as an open document.
#[test]
fn pause_when_an_agent_started_and_stepped_the_program_should_open_no_file_that_is_closed_to_the_agent() {
    let cases = [("a file outside the folder of the solution", false), ("a file in the folder .rt beside the solution", true)];

    for (case, is_beside_the_solution) in cases {
        // Arrange
        let debugging = shell_with_text_editor().expect("the shell can be set up");
        let elsewhere = tempfile::tempdir().expect("a folder can be made");
        let folder = if is_beside_the_solution { debugging.shell.path_of(".rt") } else { elsewhere.path().to_path_buf() };
        fs::create_dir_all(&folder).expect("the folder can be made");
        let vault = folder.join(FILE_NAME);
        fs::write(&vault, SOURCE).expect("the source file can be written");
        debugging.fake_adapter.set_frames(vec![frame_at(&vault.to_string_lossy(), SEVENTH)]);
        debugging.let_agents_run_programs();
        let is_closed_file = |path: &String| path.ends_with(FILE_NAME);

        // Act
        let starting = debugging.run_as_allowed_agent(START);
        let program = debugging.finish_start(&starting).expect("the agent starts the program");
        let is_running = debugging.wait_for_session("running");
        program.pause("breakpoint");
        let has_paused = debugging.wait_for_pause(1);
        debugging.shell.settle();
        let open_after_the_start = open_documents(&debugging);
        debugging.fake_adapter.set_frames(vec![frame_at(&vault.to_string_lossy(), EIGHTH)]);
        let stepping = debugging.run_as_allowed_agent(STEP_OVER);
        let has_paused_again = debugging.wait_for_pause(2);
        debugging.shell.settle();
        let open_after_the_step = open_documents(&debugging);

        // Assert
        assert!(is_running && has_paused && has_paused_again, "{case}: the session is {}, the step returned {stepping:?}", debugging.session());
        assert!(!open_after_the_start.iter().any(is_closed_file), "{case}: after the pause of the program that the agent started: {open_after_the_start:?}");
        assert!(!open_after_the_step.iter().any(is_closed_file), "{case}: after the step of the agent: {open_after_the_step:?}");
    }
}

/// Covers DEBUGRUN-044 and DEBUGRUN-026 for a debugger that names a device where the file of the frame should be: a device is no file that can be opened
/// as text, so nothing is opened, the state says why nothing is marked, and the session goes on. Only Windows has a device that is safe to name here.
///
/// What is wrong: Rustide opens whatever absolute path the debugger names, so the device is opened and read as a document.
#[cfg(windows)]
#[test]
fn pause_when_the_debugger_names_a_device_as_the_file_should_open_nothing_and_say_why() {
    // Arrange
    let debugging = shell_with_text_editor().expect("the shell can be set up");
    debugging.fake_adapter.set_frames(vec![frame_at(NULL_DEVICE, SEVENTH)]);

    // Act
    debugging.start_paused().expect("the program pauses");
    let has_reason = debugging.shell.wait_until_shown(|waiting| waiting.state(NEXT_STATEMENT).get("reason").is_some());
    debugging.shell.settle();

    // Assert
    assert_eq!(open_documents(&debugging), Vec::<String>::new(), "a device was opened as a document: {}", statement(&debugging));
    assert!(has_reason, "nothing says why the statement is not marked: {}", statement(&debugging));
    assert_eq!(debugging.session().get("state"), Some(&json!("paused")), "the session goes on");
}

/// Covers DEBUGRUN-040 and DEBUGRUN-043 with SPLIT-015: the panes of a split editor share the marks of features, and each draws them for its own lines. So
/// the next statement has its fill in both panes while both show its line, and in neither once the program runs on.
#[test]
fn split_editor_when_the_program_is_paused_should_draw_the_mark_in_both_panes_until_the_program_runs_on() {
    // Arrange
    let mut debugging = shell_with_text_editor().expect("the shell can be set up");
    let mut window = debugging.shell.open_window();
    let fill: fn(&ThemeColors) -> ThemeColor = |colors| colors.next_statement_fill;
    let vault = debugging.shell.path_of(FILE_NAME);
    fs::write(&vault, SOURCE).expect("the source file can be written");
    debugging.fake_adapter.set_frames(vec![frame_at(&vault.to_string_lossy(), SEVENTH)]);
    debugging.start_paused().expect("the program pauses");
    let was_marked = wait_for_mark(&debugging);
    let painted_in_one_pane = painted_in(&mut window, fill);

    // Act
    let splitting = debugging.shell.run("window.split-editor");
    let painted_in_two_panes = painted_in(&mut window, fill);
    debugging.shell.run(CONTINUE);
    let has_run_on = debugging.shell.wait_until_shown(|waiting| waiting.state(NEXT_STATEMENT) == json!({}));
    let painted_while_running = painted_in(&mut window, fill);

    // Assert
    assert!(was_marked && has_run_on, "the next statement: {}", statement(&debugging));
    assert_eq!(splitting, CommandOutcome::Completed);
    assert!(painted_in_one_pane > 0, "the statement has no fill before the split");
    assert!(painted_in_two_panes > painted_in_one_pane, "the new pane does not draw the mark: {painted_in_two_panes} fills after {painted_in_one_pane}");
    assert_eq!(painted_while_running, 0, "a pane keeps the mark while the program runs");
}
