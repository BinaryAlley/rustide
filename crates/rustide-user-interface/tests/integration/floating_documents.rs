//! Integration tests for documents that float in windows of their own (specs/shell/document-well.md, DOCWELL-067 to DOCWELL-076): the commands, their windows,
//! what the mouse does with them, and that nothing unsaved is lost.

use std::path::{Path, PathBuf};

use gpui::{AnyWindowHandle, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, Point, VisualTestContext, point, px, size};
use rustide_commands::CommandOutcome;
use rustide_user_interface::{FloatingHost, Setting, SettingsRegistry, open_at_name, open_at_place};
use rustide_workspace::{SourcePosition, fixtures::SolutionOnDisk};
use serde_json::{Value, json};

use crate::{
    document_well::{bounds_of, tab_bounds},
    file_command_shell::FileCommandShell,
    reopening_shell::ReopeningShell,
};

/// The command that lets a document float.
const FLOAT: &str = "window.float-document";
/// The command that docks it.
const DOCK: &str = "window.dock-document";

/// The shell with its main window and `first.txt`, `second.txt` and `third.txt`, of which the last is active.
struct FloatShell {
    /// The shell.
    shell: FileCommandShell,
    /// The main window.
    main: VisualTestContext,
    /// The documents, in the order in which they were opened.
    paths: [PathBuf; 3],
}

impl FloatShell {
    /// Opens the main window on a desktop where what floats is in `host`.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    fn new(host: FloatingHost) -> Result<Self, String> {
        let mut shell = FileCommandShell::with_floating_host(host)?;
        let mut main = shell.open_window();
        main.update(|window, _| window.activate_window());
        main.simulate_resize(size(px(1_400.0), px(900.0)));
        let paths = ["first.txt", "second.txt", "third.txt"].map(|name| shell.open(name));
        main.run_until_parked();
        Ok(Self { shell, main, paths })
    }

    /// Lets the document at `path` float at a place of its own.
    fn float(&self, path: &Path) -> CommandOutcome {
        self.shell.run(FLOAT, &[("path", &path.to_string_lossy()), ("x", "200"), ("y", "150"), ("width", "600"), ("height", "400")])
    }

    /// Returns the windows besides the main one.
    fn others(&mut self) -> Vec<AnyWindowHandle> {
        let main = self.main.update(|window, _| window.window_handle());
        self.shell.context.windows().into_iter().filter(|window| *window != main).collect()
    }

    /// Returns the entry of the document at `path` in the state `shell.documents`.
    fn document(&self, path: &Path) -> Value {
        let state = self.shell.state("shell.documents");
        let documents = state.get("documents").and_then(Value::as_array).cloned().unwrap_or_default();
        documents.into_iter().find(|document| document.get("path") == Some(&json!(path.to_string_lossy()))).unwrap_or_default()
    }

    /// Returns whether the document at `path` floats.
    fn is_floating(&self, path: &Path) -> bool {
        self.document(path).get("floating").is_some_and(|place| !place.is_null())
    }

    /// Returns the path that the state `shell.documents` has under `name`.
    fn named(&self, name: &str) -> Option<PathBuf> {
        self.shell.state("shell.documents").get(name).and_then(Value::as_str).map(PathBuf::from)
    }

    /// Answers the open question with `answer`.
    fn answer(&self, answer: &str) -> CommandOutcome {
        let question = self.shell.state("shell.question").get("id").map_or_default(Value::to_string);
        self.shell.run("window.answer-question", &[("question", &question), ("answer", answer)])
    }

    /// Returns whether a question is open.
    fn is_asked(&self) -> bool {
        self.shell.state("shell.question").get("id").is_some_and(|id| !id.is_null())
    }

    /// Drags from `start` over `way` with the left button down, and lets go at the end of it.
    fn drag(&mut self, start: Point<Pixels>, way: &[Point<Pixels>]) {
        self.main.simulate_mouse_down(start, MouseButton::Left, Modifiers::none());
        self.main.run_until_parked();
        for position in way {
            self.main.simulate_mouse_move(*position, Some(MouseButton::Left), Modifiers::none());
            self.main.run_until_parked();
        }
        self.main.simulate_mouse_up(way.last().copied().unwrap_or(start), MouseButton::Left, Modifiers::none());
        self.main.run_until_parked();
    }
}

/// Covers DOCWELL-067, DOCWELL-069, DOCWELL-070 and DOCWELL-076: the document has a window, its tab is gone from the well, which shows another one, and docking
/// it closes the window again. Its unsaved changes stay.
#[test]
fn float_document_when_run_and_taken_back_should_open_and_close_a_window_and_keep_the_changes() {
    // Arrange
    let mut floats = FloatShell::new(FloatingHost::OwnWindow).expect("the shell can be set up");
    let [_, second, third] = floats.paths.clone();
    floats.shell.change(&third);

    // Act
    let floated = floats.float(&third);
    let while_floating = (floats.others().len(), floats.is_floating(&third), floats.named("shownInWell"), tab_bounds(&mut floats.main, "third.txt"));
    let active = floats.shell.tabs().1;
    let docked = floats.shell.run(DOCK, &[("path", &third.to_string_lossy()), ("index", "0")]);

    // Assert
    assert_eq!((floated, docked), (CommandOutcome::Completed, CommandOutcome::Completed));
    assert_eq!(while_floating, (1, true, Some(second), None));
    assert_eq!(active.as_ref(), Some(&third));
    assert_eq!((floats.others().len(), floats.is_floating(&third)), (0, false));
    assert_eq!((floats.shell.tabs().0.first(), floats.shell.tabs().1.as_ref()), (Some(&third), Some(&third)));
    assert_eq!(floats.shell.changes_and_saves(&third), Some((true, 0)), "the changes stay, and nothing is saved");
}

/// Covers DOCWELL-070: a place that is no number, one with a monitor that is not there and a document that is not open are refused, and nothing floats.
#[test]
fn float_document_when_an_argument_is_wrong_should_change_nothing() {
    let mut floats = FloatShell::new(FloatingHost::OwnWindow).expect("the shell can be set up");
    let first = floats.paths[0].to_string_lossy().into_owned();
    for arguments in [[("path", first.as_str()), ("x", "left")], [("path", first.as_str()), ("monitor", "nowhere")], [("path", "nothing.txt"), ("x", "1")]] {
        // Act
        let outcome = floats.shell.run(FLOAT, &arguments);

        // Assert
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{arguments:?}: {outcome:?}");
        assert_eq!(floats.others().len(), 0, "{arguments:?}");
    }
}

/// Covers DOCWELL-070: every document of the well floats, the active one stays that, and without one in the well the command cannot run.
#[test]
fn float_all_documents_when_run_should_empty_the_well() {
    // Arrange
    let mut floats = FloatShell::new(FloatingHost::OwnWindow).expect("the shell can be set up");
    let active = floats.shell.tabs().1;
    let was_enabled = floats.shell.is_enabled("window.float-all-documents");

    // Act
    let outcome = floats.shell.run("window.float-all-documents", &[]);

    // Assert
    assert_eq!((was_enabled, outcome), (true, CommandOutcome::Completed));
    assert_eq!((floats.others().len(), floats.named("shownInWell"), floats.shell.tabs().1), (3, None, active));
    assert!(!floats.shell.is_enabled("window.float-all-documents"));
}

/// Covers DOCWELL-072: Next Document goes through the tabs of the well and then through the floating documents, and round again.
#[test]
fn next_document_when_a_document_floats_should_go_to_it_after_the_tabs() {
    // Arrange
    let floats = FloatShell::new(FloatingHost::OwnWindow).expect("the shell can be set up");
    floats.float(&floats.paths[0]);
    let order = floats.shell.tabs().0;

    // Act
    let visited: Vec<Option<PathBuf>> = (0..3)
        .map(|_| {
            floats.shell.run("window.next-document", &[]);
            floats.shell.tabs().1
        })
        .collect();

    // Assert
    assert_eq!(order.last(), Some(&floats.paths[0]), "the floating one comes last");
    assert_eq!(visited, [order.first(), order.get(1), order.last()].map(Option::<&PathBuf>::cloned));
}

/// Covers DOCWELL-073: closing asks about unsaved changes; Cancel and a save that fails keep the document with its window and its changes, and Don't Save
/// closes both.
#[test]
fn close_document_when_a_floating_one_has_changes_should_lose_nothing_unasked() {
    for (answer, does_saving_fail, stays) in [("cancel", false, true), ("save", true, true), ("save", false, false), ("dont-save", false, false)] {
        // Arrange
        let mut floats = FloatShell::new(FloatingHost::OwnWindow).expect("the shell can be set up");
        let third = floats.paths[2].clone();
        floats.float(&third);
        floats.shell.change(&third);
        if does_saving_fail {
            floats.shell.fail_saving(&third, "the disk is full");
        }

        // Act
        floats.shell.run("window.close-document", &[("path", &third.to_string_lossy())]);
        let was_asked = (floats.is_asked(), floats.others().is_empty());
        floats.answer(answer);

        // Assert
        let case = format!("{answer}, saving fails: {does_saving_fail}");
        assert_eq!(was_asked, (true, false), "{case}: the window waits for the answer");
        assert_eq!(floats.is_floating(&third), stays, "{case}");
        assert_eq!(floats.shell.tabs().0.contains(&third), stays, "{case}");
        if stays {
            assert_eq!(floats.shell.changes_and_saves(&third).map(|(is_dirty, _)| is_dirty), Some(true), "{case}: the changes are lost");
        }
    }
}

/// Covers DOCWELL-073: the close button of the window closes the document, with the question, and the window stays until it is answered.
#[test]
fn simulate_close_when_the_document_has_changes_should_ask_and_keep_the_window() {
    // Arrange
    let mut floats = FloatShell::new(FloatingHost::OwnWindow).expect("the shell can be set up");
    let third = floats.paths[2].clone();
    floats.float(&third);
    floats.shell.change(&third);
    let handle = floats.others().first().copied().expect("the document has a window");
    let mut window = VisualTestContext::from_window(handle, &floats.shell.context);

    // Act
    let did_close = window.simulate_close();
    window.run_until_parked();

    // Assert
    assert_eq!((did_close, floats.is_asked(), floats.others().contains(&handle)), (false, true, true));
    floats.answer("cancel");
    assert_eq!((floats.is_floating(&third), floats.shell.changes_and_saves(&third)), (true, Some((true, 0))));
}

/// Covers DOCWELL-067 with the exit: a floating document with changes is asked about as one in the well.
#[test]
fn exit_when_a_floating_document_has_changes_should_ask_about_it() {
    // Arrange
    let floats = FloatShell::new(FloatingHost::OwnWindow).expect("the shell can be set up");
    let third = floats.paths[2].clone();
    floats.float(&third);
    floats.shell.change(&third);

    // Act
    floats.shell.run("file.exit", &[]);
    let question = floats.shell.state("shell.question");
    floats.answer("cancel");

    // Assert
    assert_eq!(question.pointer("/items/0/path"), Some(&json!(third.to_string_lossy())), "{question}");
    assert_eq!((floats.is_floating(&third), floats.shell.changes_and_saves(&third)), (true, Some((true, 0))));
}

/// Covers DOCWELL-073: closing the solution asks about a floating document with changes; Cancel and a save that fails keep the document, its window, its
/// changes and the solution, and otherwise its window goes with it.
#[test]
fn close_solution_when_a_floating_document_has_changes_should_lose_nothing_unasked() {
    for (answer, does_saving_fail, stays) in [("cancel", false, true), ("save", true, true), ("save", false, false), ("dont-save", false, false)] {
        // Arrange
        let mut floats = FloatShell::new(FloatingHost::OwnWindow).expect("the shell can be set up");
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        floats.shell.start_with_solution_in(folder.path()).expect("the solution can be written");
        let third = floats.paths[2].clone();
        floats.float(&third);
        floats.shell.change(&third);
        if does_saving_fail {
            floats.shell.fail_saving(&third, "the disk is full");
        }

        // Act
        floats.shell.run("file.close-solution", &[]);
        let was_asked = (floats.is_asked(), floats.is_floating(&third));
        floats.answer(answer);

        // Assert
        let case = format!("{answer}, saving fails: {does_saving_fail}");
        assert_eq!(was_asked, (true, true), "{case}: the document waits for the answer");
        assert_eq!((floats.is_floating(&third), floats.others().is_empty()), (stays, !stays), "{case}");
        if stays {
            assert_eq!(floats.shell.changes_and_saves(&third).map(|(is_dirty, _)| is_dirty), Some(true), "{case}");
        }
    }
}

/// Covers DOCWELL-072: going to a definition, and to an error or the line where the debugger stopped, goes to the place in the document that floats, which
/// stays where it is, and brings its window forward.
#[test]
fn open_at_place_when_the_document_floats_should_go_there_in_its_window() {
    for is_name in [true, false] {
        // Arrange
        let mut floats = FloatShell::new(FloatingHost::OwnWindow).expect("the shell can be set up");
        let [first, ..] = floats.paths.clone();
        floats.shell.set_lines(&first, &["one", "two", "three"]);
        floats.float(&first);
        let window = floats.others().first().copied();
        floats.main.update(|main, _| main.activate_window());
        floats.shell.run("window.activate-document", &[("path", &floats.paths[1].to_string_lossy())]);
        let before = (floats.shell.context.update(|app| app.active_window()) == window, floats.shell.tabs().1);
        let place = SourcePosition { line: 3, column: Some(2) };
        let documents = floats.shell.documents.clone();

        // Act
        let outcome = floats.shell.context.update(|app| {
            if is_name { open_at_name(&documents, &first, place..place, app) } else { open_at_place(&documents, &first, Some(place..place), app) }
        });
        floats.shell.settle();

        // Assert
        assert_eq!((outcome, before), (Ok(()), (false, Some(floats.paths[1].clone()))), "a name: {is_name}");
        assert_eq!((floats.shell.tabs().1, floats.is_floating(&first)), (Some(first.clone()), true), "a name: {is_name}");
        assert_eq!(floats.shell.caret(&first), Some((2, 1)), "a name: {is_name}");
        assert_eq!(floats.shell.context.update(|app| app.active_window()), window, "a name: {is_name}: its window is in front");
        assert_eq!(floats.others().len(), 1, "a name: {is_name}: it has no second window");
    }
}

/// Covers DOCWELL-071: a tab that is dragged out of the strip shows a frame on the way and floats where it is let go; let go on the strip again, or after Esc,
/// it stays a tab.
#[test]
fn render_when_a_tab_is_dragged_out_should_float_it_only_when_it_is_let_go_outside() {
    for (way, floats_then) in [("outside", true), ("on the strip", false), ("escape", false)] {
        // Arrange
        let mut floats = FloatShell::new(FloatingHost::OwnWindow).expect("the shell can be set up");
        let second = floats.paths[1].clone();
        let tab = tab_bounds(&mut floats.main, "second.txt").expect("the tab is drawn");
        let (start, outside) = (tab.origin + point(px(10.0), px(8.0)), tab.origin + point(px(200.0), px(300.0)));

        // Act
        match way {
            "outside" => floats.drag(start, &[start + point(px(0.0), px(60.0)), outside]),
            "on the strip" => floats.drag(start, &[outside, start]),
            _ => {
                floats.main.simulate_mouse_down(start, MouseButton::Left, Modifiers::none());
                floats.main.run_until_parked();
                floats.main.simulate_mouse_move(outside, Some(MouseButton::Left), Modifiers::none());
                floats.main.run_until_parked();
                assert!(bounds_of(&mut floats.main, "document-drag-outline".to_owned()).is_some(), "the frame shows");
                floats.main.simulate_keystrokes("escape");
                floats.main.simulate_mouse_up(outside, MouseButton::Left, Modifiers::none());
                floats.main.run_until_parked();
            }
        }

        // Assert
        assert_eq!((floats.is_floating(&second), floats.others().len()), (floats_then, usize::from(floats_then)), "{way}");
        assert_eq!(bounds_of(&mut floats.main, "document-drag-outline".to_owned()), None, "{way}: the frame is gone");
    }
}

/// Covers DOCWELL-071: Ctrl and a double click on the tab in its own window dock the document, and a double click without Ctrl does not.
#[test]
fn render_when_the_tab_of_a_floating_document_is_double_clicked_should_dock_it_only_with_control() {
    for modifiers in [Modifiers::none(), Modifiers::control()] {
        // Arrange
        let mut floats = FloatShell::new(FloatingHost::OwnWindow).expect("the shell can be set up");
        let third = floats.paths[2].clone();
        floats.float(&third);
        let handle = floats.others().first().copied().expect("the document has a window");
        let mut window = VisualTestContext::from_window(handle, &floats.shell.context);
        let position = tab_bounds(&mut window, "third.txt").expect("the window has the tab").origin + point(px(10.0), px(8.0));

        // Act
        window.simulate_event(MouseDownEvent { button: MouseButton::Left, position, modifiers, click_count: 2, first_mouse: false });
        window.run_until_parked();
        if !modifiers.control {
            window.simulate_event(MouseUpEvent { button: MouseButton::Left, position, modifiers, click_count: 2 });
        }

        // Assert
        assert_eq!(floats.is_floating(&third), !modifiers.control, "{modifiers:?}");
    }
}

/// Covers DOCWELL-071 and DOCWELL-074: where floating documents are panels, one that is dragged over the row of tabs shows the page with its tab, and becomes a
/// tab at that place when it is let go.
#[test]
fn render_when_a_panel_is_dragged_onto_the_tabs_should_dock_it_at_that_place() {
    // Arrange
    let mut floats = FloatShell::new(FloatingHost::MainWindow).expect("the shell can be set up");
    let third = floats.paths[2].clone();
    floats.float(&third);
    let first_name = floats.shell.tabs().0.first().and_then(|path| path.file_name()).map_or_default(|name| name.to_string_lossy().into_owned());
    let target = tab_bounds(&mut floats.main, &first_name).expect("the first tab is drawn").center();
    let title = point(px(260.0), px(160.0));
    let windows = floats.others().len();

    // Act
    floats.main.simulate_mouse_down(title, MouseButton::Left, Modifiers::none());
    floats.main.run_until_parked();
    for position in [title + point(px(0.0), px(40.0)), target] {
        floats.main.simulate_mouse_move(position, Some(MouseButton::Left), Modifiers::none());
        floats.main.run_until_parked();
    }
    let preview = ["drop-preview", "drop-preview-tab"].map(|part| bounds_of(&mut floats.main, part.to_owned()).is_some());
    floats.main.simulate_mouse_up(target, MouseButton::Left, Modifiers::none());
    floats.main.run_until_parked();

    // Assert
    assert_eq!((windows, preview), (0, [true, true]), "the panel is in the main window, and the preview shows");
    assert_eq!((floats.is_floating(&third), floats.shell.tabs().0.first()), (false, Some(&third)));
}

/// Covers DOCWELL-074: the close button of a panel closes its document, with the question about its changes.
#[test]
fn render_when_a_panel_is_closed_should_ask_about_the_changes_of_its_document() {
    // Arrange
    let mut floats = FloatShell::new(FloatingHost::MainWindow).expect("the shell can be set up");
    let third = floats.paths[2].clone();
    floats.float(&third);
    floats.shell.change(&third);
    let close = bounds_of(&mut floats.main, "floating-document-close-1".to_owned()).expect("the panel has a close button");

    // Act
    floats.main.simulate_click(close.center(), Modifiers::none());
    floats.main.run_until_parked();

    // Assert
    assert_eq!((floats.is_asked(), floats.is_floating(&third)), (true, true));
    floats.answer("cancel");
    assert_eq!(floats.shell.changes_and_saves(&third), Some((true, 0)), "the changes stay");
}

/// Covers DOCWELL-075: a pinned document that floats is no longer pinned unless the setting keeps that.
#[test]
fn float_document_when_it_is_pinned_should_follow_the_setting() {
    let setting = Setting { name: "document-well.keep-pinned-when-floating", default: false, description: "" };
    for is_kept in [false, true] {
        // Arrange
        let floats = FloatShell::new(FloatingHost::OwnWindow).expect("the shell can be set up");
        let third = &floats.paths[2];
        floats.shell.context.update(|app| SettingsRegistry::set(app, &setting, is_kept));
        floats.shell.run("window.pin-tab", &[("path", &third.to_string_lossy())]);

        // Act
        floats.float(third);

        // Assert
        assert_eq!(floats.document(third).get("isPinned"), Some(&json!(is_kept)));
    }
}

/// Covers SOLSTATE-036: a document that floated with the solution floats at that place again, and the others have their tabs.
#[test]
fn open_solution_when_a_document_floated_should_let_it_float_there_again() {
    // Arrange
    let files = SolutionOnDisk::new();
    let [first, second] = ["Shop/a.txt", "Shop/b.txt"].map(|name| files.write(name, "text\n"));
    let before = ReopeningShell::new(&files);
    before.open_solution(&files);
    before.open(&[&first, &second]);
    before.run(FLOAT, &[("path", &first.to_string_lossy()), ("x", "-300"), ("y", "40"), ("width", "500"), ("height", "350")]);
    before.close_solution();
    let after = ReopeningShell::new(&files);

    // Act
    after.open_solution(&files);

    // Assert
    let state = after.state("shell.documents");
    let documents = state.get("documents").and_then(Value::as_array).cloned().unwrap_or_default();
    let places: Vec<Value> = documents.iter().map(|document| document.get("floating").cloned().unwrap_or_default()).collect();
    assert_eq!(places, [Value::Null, json!({ "x": -300.0, "y": 40.0, "width": 500.0, "height": 350.0, "monitor": null })], "{state}");
}
