//! Integration tests for the shortcuts in a floating tool window of the [`rustide::Workbench`] (DOCK-045): the real Solution Explorer floats, and its window
//! has the keys.

use std::{error::Error, fs};

use gpui::VisualTestContext;
use rustide_commands::CommandOutcome;
use serde_json::{Value, json};

use crate::{
    edit_shell::{EditShell, Place},
    focus_after_closing::is_explorer_open,
    visible_build::close_windows,
    workbench::{git_that_reads_nothing, tree_row_key},
};

/// The text of the document at first.
const TEXT: &str = "one\ntwo\n";

/// The solution, which lists the document.
const SOLUTION: &str = "<Solution><Folder Name=\"/docs/\"><File Path=\"Notes.txt\" /></Folder></Solution>";

/// The places in the floating Solution Explorer that can hold the focus.
const PLACES: [Place; 2] = [Place::Tree, Place::SearchBox];

/// The workbench with a changed document in its main window, and a tool window that floats and has the keys.
struct FloatingShell {
    /// The workbench with its main window.
    shell: EditShell,
    /// The floating window.
    floating: VisualTestContext,
    /// The path of the document.
    path: String,
}

impl FloatingShell {
    /// Opens the document, types "new " at its start, makes the Solution Explorer float with the document selected in it, and gives `place` the focus.
    ///
    /// # Errors
    ///
    /// Returns why the workbench could not be made or the window not float.
    fn new(place: Place) -> Result<Self, Box<dyn Error>> {
        let shell = EditShell::with_solution(SOLUTION, git_that_reads_nothing())?;
        let path = shell.open("Notes.txt", TEXT)?;
        shell.run("editor.insert-text", &[("text", "new ")]);
        for (text, command) in [("docs", "solution-explorer.expand-node"), ("Notes.txt", "solution-explorer.select-node")] {
            let key = tree_row_key(&shell.state("solution-explorer.tree"), text);
            let outcome = shell.run(command, &[("node", &key)]);
            if outcome != CommandOutcome::Completed {
                return Err(format!("{text}: {outcome:?}").into());
            }
        }
        let mut floating_shell = Self::float(shell, "solution-explorer", path)?;
        floating_shell.shell.focus(place);
        Ok(floating_shell)
    }

    /// Makes the tool window `id` of `shell` float, and gives its window the keys. `path` is that of the document.
    ///
    /// # Errors
    ///
    /// Returns that the window did not open.
    fn float(shell: EditShell, id: &str, path: String) -> Result<Self, Box<dyn Error>> {
        let before = shell.context.windows();
        shell.run("window.float", &[("toolWindow", id)]);
        let handle = shell.context.windows().into_iter().find(|handle| !before.contains(handle)).ok_or("the tool window does not float")?;
        let mut floating = VisualTestContext::from_window(handle, &shell.context);
        floating.update(|window, _| window.activate_window());
        floating.run_until_parked();
        Ok(Self { shell, floating, path })
    }

    /// Presses `keys` in the floating window, and lets what they started settle.
    fn press(&mut self, keys: &str) {
        self.floating.simulate_keystrokes(keys);
        self.floating.run_until_parked();
    }

    /// Returns whether the floating window still has the keys.
    fn is_active(&mut self) -> bool {
        self.floating.update(|window, _| window.is_window_active())
    }

    /// Returns the text of the document's file.
    fn on_disk(&self) -> String {
        fs::read_to_string(&self.path).unwrap_or_default()
    }
}

/// Covers DOCK-045 and FILECMD-020: Ctrl+S saves the selected file, as from the docked window, and the user works on where they were.
#[test]
fn press_when_save_is_pressed_in_a_floating_window_should_write_the_file_and_leave_the_focus() {
    for place in PLACES {
        // Arrange
        let mut shell = FloatingShell::new(place).expect("the window floats");
        let before = shell.on_disk();

        // Act
        shell.press("ctrl-s");
        let written = shell.on_disk();
        shell.floating.simulate_input("x");
        shell.floating.run_until_parked();

        // Assert
        assert_eq!((before.as_str(), written.as_str()), (TEXT, "new one\ntwo\n"), "{place:?}");
        assert!(shell.is_active(), "{place:?}");
        assert_eq!(shell.shell.text(), "new one\ntwo\n", "{place:?}: what was typed went into the document");
        assert_eq!(shell.shell.search_text(), if place == Place::SearchBox { "x" } else { "" }, "{place:?}");
    }
}

/// Covers DOCK-045 and BUILD-002: both shortcuts start a build.
#[test]
fn press_when_build_solution_is_pressed_in_a_floating_window_should_start_a_build() {
    for place in PLACES {
        for keys in ["f6", "ctrl-shift-b"] {
            // Arrange
            let mut shell = FloatingShell::new(place).expect("the window floats");

            // Act
            shell.press(keys);

            // Assert
            let status = shell.shell.state("build.status");
            assert_eq!(status.pointer("/current/number"), Some(&json!(1)), "{keys} in {place:?}: {status}");
        }
    }
}

/// Covers DOCK-045 and MENUBAR-026: a shortcut of two strokes, which opens another tool window in the main window.
#[test]
fn press_when_a_chord_is_pressed_in_a_floating_window_should_open_the_other_tool_window() {
    // Arrange
    let shell = EditShell::new().expect("the workbench can be created");
    close_windows(&shell).expect("the windows can be added");
    shell.run("window.close-tool-window", &[("toolWindow", "solution-explorer")]);
    shell.run("view.output", &[]);
    let mut shell = FloatingShell::float(shell, "output", String::new()).expect("the window floats");
    shell.shell.run("view.output", &[]);
    let was_open = is_explorer_open(&shell.shell);

    // Act
    shell.press("ctrl-w");
    let is_open_after_one_stroke = is_explorer_open(&shell.shell);
    shell.press("s");

    // Assert
    assert_eq!((was_open, is_open_after_one_stroke), (false, false));
    assert!(is_explorer_open(&shell.shell), "the chord did nothing");
    assert_eq!(shell.shell.state("shell.docking").get("active"), Some(&json!("solution-explorer")));
}

/// Covers DOCK-045, EDITOR-121 and QUESTION-027: Alt+F4 in a floating window exits Rustide, not only that window, so it asks about the changed document. While
/// the question is open, the shortcuts wait in the floating window as everywhere.
#[test]
fn press_when_exit_is_pressed_in_a_floating_window_should_ask_about_unsaved_changes() {
    for place in PLACES {
        // Arrange
        let mut shell = FloatingShell::new(place).expect("the window floats");
        let windows_before = shell.shell.context.windows();
        let question_before = shell.shell.state("shell.question").get("id").cloned().unwrap_or_default();

        // Act
        shell.press("alt-f4");
        let question = shell.shell.state("shell.question");
        shell.press("ctrl-s");

        // Assert
        assert_eq!(question_before, Value::Null, "{place:?}");
        assert!(question.get("id").is_some_and(Value::is_number), "{place:?}: nothing is asked: {question}");
        assert!(question.to_string().contains("Notes.txt"), "{place:?}: {question}");
        let windows = shell.shell.context.windows();
        assert!(windows_before.iter().all(|window| windows.contains(window)), "{place:?}: a window closed before the answer");
        assert_eq!(shell.on_disk(), TEXT, "{place:?}: Save ran behind the question");
    }
}

/// Covers DOCK-044 and DOCK-045: Shift+Esc closes the floating window it is pressed in, and typing goes on in the document.
#[test]
fn press_when_close_is_pressed_in_a_floating_window_should_go_back_to_the_document() {
    for place in PLACES {
        // Arrange
        let mut shell = FloatingShell::new(place).expect("the window floats");

        // Act
        shell.press("shift-escape");

        // Assert
        assert!(!is_explorer_open(&shell.shell), "{place:?}: the window is still open");
        let main_window = shell.shell.window.update(|window, _| window.window_handle());
        assert_eq!(shell.shell.context.update(|app| app.active_window()), Some(main_window), "{place:?}");
        shell.shell.window.simulate_input("x");
        shell.shell.window.run_until_parked();
        assert_eq!(shell.shell.text(), "new xone\ntwo\n", "{place:?}");
    }
}

/// Covers DOCK-045 and UNDOREDO-010: a shortcut acts on what is in use: Ctrl+Z on the text in the search box, or from the tree on the document, one step each
/// time. What was typed in one go is one step (UNDOREDO-012).
#[test]
fn press_when_undo_is_pressed_in_a_floating_window_should_act_on_the_history_in_use() {
    // Arrange
    let mut in_the_box = FloatingShell::new(Place::SearchBox).expect("the window floats");
    in_the_box.floating.simulate_input("abc");
    let typed = in_the_box.shell.search_text();
    let mut in_the_tree = FloatingShell::new(Place::Tree).expect("the window floats");

    // Act
    in_the_box.press("ctrl-z");
    in_the_tree.press("ctrl-z");

    // Assert
    assert_eq!(typed, "abc");
    assert_eq!((in_the_box.shell.search_text().as_str(), in_the_box.shell.text().as_str()), ("", "new one\ntwo\n"));
    assert_eq!(in_the_tree.shell.text(), TEXT);
}

/// Covers DOCK-045: the shortcuts of the editor's text do nothing in a floating window, as the focus is not in that text.
#[test]
fn press_when_a_shortcut_of_the_editor_is_pressed_in_a_floating_window_should_not_change_the_document() {
    for place in PLACES {
        // Arrange
        let mut shell = FloatingShell::new(place).expect("the window floats");
        let caret_before = shell.shell.editor().get("caret").cloned();

        for keys in ["ctrl-l", "ctrl-shift-l", "ctrl-enter", "alt-down", "ctrl-shift-u", "ctrl-e v", "ctrl-k ctrl-c", "ctrl-end"] {
            // Act
            shell.press(keys);

            // Assert
            assert_eq!(shell.shell.text(), "new one\ntwo\n", "{keys} in {place:?}");
            assert_eq!(shell.shell.editor().get("caret").cloned(), caret_before, "{keys} in {place:?}: the caret moved");
        }
    }
}

/// Covers DOCK-045: what is typed in the floating window's own box stays there, with the letters that end a chord and the keys that edit the text.
#[test]
fn type_when_the_box_of_a_floating_window_has_the_focus_should_stay_in_the_box() {
    // Arrange
    let mut shell = FloatingShell::new(Place::SearchBox).expect("the window floats");

    // Act
    shell.floating.simulate_input("svd notes");
    shell.press("backspace");
    let typed = shell.shell.search_text();
    shell.press("ctrl-a");
    shell.floating.simulate_input("y");
    shell.floating.run_until_parked();

    // Assert
    assert_eq!((typed.as_str(), shell.shell.search_text().as_str()), ("svd note", "y"));
    assert_eq!((shell.shell.text().as_str(), shell.on_disk().as_str()), ("new one\ntwo\n", TEXT));
    assert!(shell.is_active());
}
