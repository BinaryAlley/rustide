//! Integration tests for [`MainWindow`] with a docked tool window, drawn in a headless window, for the save prompt it
//! shows in a dialog window, for the keys and mouse buttons that navigate backward and forward, for the toolbar's file
//! buttons and their shortcuts, and for the tooltips of toolbar buttons.

use std::{env, fs, path::PathBuf, rc::Rc, time::Duration};

use gpui::{
    AnyWindowHandle, App, AppContext as _, Bounds, Context, Entity, FocusHandle, Focusable, IntoElement, Modifiers, MouseButton, NavigationDirection,
    ParentElement as _, Pixels, Point, Render, Styled as _, TestAppContext, VisualTestContext, Window, div, point, px,
};
use rustide_commands::{Command, CommandArguments, CommandId};
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, CLOSE_DOCUMENT, CommandDispatcher, DockSide, DockingService, DocumentEditorFactory, DocumentEntry, DocumentWell, MainWindow, OPEN_FILE,
    SolutionService, StateRegistry, StatusMessage, ToolWindowEntry, ToolWindowId, ToolbarButton, install_key_bindings, main_menus, register_docking_commands,
    register_document_editor, register_shell_commands, register_tool_window, tool_window as tool_window_registration, toolbar_separator,
};
use rustide_workspace::HostLaunchOptions;
use serde_json::{Value, json};

use crate::{
    fake_document_view::FakeDocumentView,
    file_command_shell::{EXPLORER, FileCommandShell, OUTPUT, UNTOUCHED, one},
};

/// The test tool window's identifier.
const TOOLS: ToolWindowId = ToolWindowId::new("tools");

/// A tool window whose content is one toolbar.
struct ToolbarWindow {
    /// Its focus handle.
    focus_handle: FocusHandle,
}

impl Focusable for ToolbarWindow {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for ToolbarWindow {
    fn render(&mut self, _window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_row()
            .child(ToolbarButton::new(CommandId::new("test.plain"), "collapse-all", "Plain"))
            .child(toolbar_separator(context))
            .child(ToolbarButton::new(CommandId::new("test.checked"), "file-nesting", "Checked").with_drop_down().checked(true))
    }
}

/// Opens an empty solution in a service whose language host cannot start, and waits for it to load.
fn loaded_service(context: &mut TestAppContext, path: PathBuf) -> Entity<SolutionService> {
    let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
    let service = context.update(|app| app.new(|_| SolutionService::new(options)));
    let (signal, done) = async_channel::bounded::<()>(1);
    let subscription = context.update(|app| {
        app.observe(&service, move |service, app| {
            if service.read(app).session().is_some() && !service.read(app).is_loading() {
                signal.close();
            }
        })
    });
    service.update(context, |service, service_context| service.open(path, service_context));
    context.executor().allow_parking();
    let outcome = context.foreground_executor().block_test(done.recv());
    assert!(matches!(outcome, Err(async_channel::RecvError)), "the signal is only ever closed");
    drop(subscription);
    service
}

#[test]
fn render_when_a_tool_window_is_docked_should_draw_its_frame_and_run_its_buttons() {
    // Arrange
    let mut context = TestAppContext::single();
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("Sample.slnx");
    fs::write(&path, "<Solution />").expect("the solution file can be written");
    let solution = loaded_service(&mut context, path);
    context
        .update(|app| {
            let documents = app.new(|_| DocumentWell::new());
            register_shell_commands(app, &solution, &documents)?;
            CommandDispatcher::register(app, Command::new(CommandId::new("test.plain"), "Plain").not_implemented(), None)?;
            CommandDispatcher::register(app, Command::new(CommandId::new("test.checked"), "Checked").not_implemented(), None)
        })
        .expect("the ids are new");
    let tool_window = context.update(|app| app.new(|view_context| ToolbarWindow { focus_handle: view_context.focus_handle() }));
    let entry = context.update(|app| ToolWindowEntry::new("Tools", &tool_window, app));
    let metrics = Theme::dark().metrics;
    let docking = context.update(|app| app.new(|_| DockingService::new(metrics.side_pane_width_fraction)));
    context
        .update(|app| {
            register_docking_commands(app, &docking)?;
            let show = Command::new(CommandId::new("test.show-tools"), "Tools");
            register_tool_window(app, &docking, TOOLS, tool_window_registration(entry.clone(), DockSide::Right), show)
        })
        .expect("the ids are new");
    let (_main_window, window) = context.add_window_view(|window, window_context| {
        MainWindow::new(solution.clone(), docking.clone(), window_context.new(|_| DocumentWell::new()), window, window_context)
    });
    window.update(|window, app| window.focus(entry.focus_handle(), app));
    window.run_until_parked();
    let margin = metrics.frame_margin.get();
    let window_width = f32::from(window.update(|window, _| window.viewport_size().width));
    let pane_width = (window_width - 2.0 * margin - metrics.splitter_width.get()) * metrics.side_pane_width_fraction;
    let pane_left = window_width - margin - pane_width;
    let dock_top = 34.0 + 24.0 + 13.0;
    let toolbar_y = px(dock_top + 18.0 + 11.0);
    let first_button = point(px(pane_left + 14.0), toolbar_y);

    // Act
    window.simulate_mouse_move(first_button, None, Modifiers::none());
    window.run_until_parked();
    window.simulate_click(first_button, Modifiers::none());
    window.run_until_parked();
    let after_button = window.update(|_, app| StatusMessage::text(app));
    window.simulate_click(point(px(window_width - margin - 10.0), px(dock_top + 10.0)), Modifiers::none());
    window.run_until_parked();
    let is_open_after_close = context.read(|app| docking.read(app).layout().is_open(TOOLS));

    // Assert
    assert_eq!(entry.title().as_ref(), "Tools");
    assert_eq!(after_button.as_ref(), "Plain is not available in Rustide yet.");
    assert!(!is_open_after_close, "DOCK-025: the close button closes the tool window");
    assert_eq!(main_menus().len(), 13);
}

#[test]
fn render_when_close_solution_runs_should_forget_the_solution() {
    // Arrange
    let mut context = TestAppContext::single();
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("Sample.slnx");
    fs::write(&path, "<Solution />").expect("the solution file can be written");
    let solution = loaded_service(&mut context, path);
    let documents = context.update(|app| app.new(|_| DocumentWell::new()));
    context.update(|app| register_shell_commands(app, &solution, &documents)).expect("the ids are new");
    let docking = context.update(|app| app.new(|_| DockingService::new(0.25)));
    let (_main_window, window) =
        context.add_window_view(|window, window_context| MainWindow::new(solution.clone(), docking, documents, window, window_context));
    window.run_until_parked();

    // Act
    window.update(|_, app| CommandDispatcher::run(CommandId::new("file.close-solution"), &CommandArguments::default(), app));
    window.run_until_parked();

    // Assert
    assert!(window.update(|_, app| solution.read(app).session().is_none()));
}

/// A main window showing one open document with unsaved changes, and what the tests look at.
struct ChangedDocumentWindow {
    /// The main window.
    window: VisualTestContext,
    /// The document's view.
    view: Entity<FakeDocumentView>,
    /// The document's path.
    path: PathBuf,
}

/// Opens a main window over a new document well with a fake editor for `.txt` files, opens `name` in it and gives it
/// unsaved changes; `None` when the shell's commands cannot be registered or the document does not open.
fn changed_document_window(context: &mut TestAppContext, name: &str) -> Option<ChangedDocumentWindow> {
    let document_path = env::temp_dir().join(name);
    let (documents, docking, solution) = context.update(|app| {
        app.set_global(ActiveTheme(Theme::dark()));
        app.set_global(StatusMessage::default());
        (app.new(|_| DocumentWell::new()), app.new(|_| DockingService::new(0.25)), app.new(|_| SolutionService::new(HostLaunchOptions::from_environment())))
    });
    context.update(|app| register_shell_commands(app, &solution, &documents)).ok()?;
    context.update(|app| {
        register_document_editor(
            app,
            DocumentEditorFactory {
                id: "fake",
                can_open: |path| path.extension().is_some_and(|extension| extension == "txt"),
                open: Rc::new(|path, open_app| {
                    let view = open_app.new(|view_context| FakeDocumentView::new(&path, view_context));
                    DocumentEntry::new(&view, open_app)
                }),
            },
        );
    });
    let (_main_window, added) = context.add_window_view(|window, window_context| MainWindow::new(solution, docking, documents.clone(), window, window_context));
    let mut window = added.clone();
    window.update(|_, app| CommandDispatcher::run(OPEN_FILE, &CommandArguments::default().with("path", document_path.to_string_lossy()), app));
    window.run_until_parked();
    let view = window.update(|_, app| documents.read(app).find(&document_path).map(|entry| entry.view().clone()))?.downcast::<FakeDocumentView>().ok()?;
    window.update(|_, app| view.update(app, |fake, _| fake.is_dirty = true));
    Some(ChangedDocumentWindow { window, view, path: document_path })
}

/// Closes the changed document, which opens the save prompt, and returns the prompt's dialog window, if it opened.
fn open_save_prompt(context: &TestAppContext, opened: &mut ChangedDocumentWindow) -> Option<VisualTestContext> {
    let main_handle = opened.window.update(|window, _| window.window_handle());
    opened.window.update(|_, app| CommandDispatcher::run(CLOSE_DOCUMENT, &CommandArguments::default(), app));
    opened.window.run_until_parked();
    let dialog: AnyWindowHandle = context.windows().into_iter().find(|handle| *handle != main_handle)?;
    let dialog = VisualTestContext::from_window(dialog, context);
    dialog.run_until_parked();
    Some(dialog)
}

/// Returns the open question as the `shell.question` state shows it, or `null` when none is open.
fn save_prompt(context: &TestAppContext) -> Value {
    let state = context.read(|app| StateRegistry::read(app, "shell.question")).unwrap_or_else(|| json!("the state is not registered"));
    if state.get("id").is_some_and(Value::is_null) { Value::Null } else { state }
}

/// Returns whether the document of `opened` is still open, and how many times it was saved.
fn is_open_and_saves(context: &TestAppContext, opened: &ChangedDocumentWindow) -> (bool, usize) {
    context.read(|app| {
        let is_open = StateRegistry::read(app, "shell.documents")
            .and_then(|state| state.get("documents").and_then(Value::as_array).cloned())
            .is_some_and(|open| open.iter().any(|document| document.get("path") == Some(&json!(opened.path.to_string_lossy()))));
        (is_open, opened.view.read(app).saves)
    })
}

#[test]
fn simulate_close_when_a_document_has_unsaved_changes_should_keep_the_main_window_and_open_the_save_prompt_window() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut opened = changed_document_window(&mut context, "unsaved.txt").expect("the shell is set up and the document opens");

    // Act
    let is_closed = opened.window.simulate_close();
    opened.window.run_until_parked();

    // Assert
    assert!(!is_closed, "EDITOR-121: the save prompt decides whether the main window closes");
    let prompt = save_prompt(&context);
    assert_eq!(prompt.get("kind"), Some(&json!("documents.save-changes-before-exit")), "{prompt}");
    assert_eq!(prompt.pointer("/items/0/path"), Some(&json!(opened.path.to_string_lossy())), "{prompt}");
    assert_eq!(context.windows().len(), 2, "the prompt shows in a window of its own");
}

#[test]
fn simulate_close_when_no_document_has_unsaved_changes_should_let_the_main_window_close() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut opened = changed_document_window(&mut context, "clean.txt").expect("the shell is set up and the document opens");
    opened.window.update(|_, app| opened.view.update(app, |fake, _| fake.is_dirty = false));

    // Act
    let is_closed = opened.window.simulate_close();

    // Assert
    assert!(is_closed, "nothing is unsaved, so Rustide quits");
    assert_eq!(save_prompt(&context), Value::Null);
}

#[test]
fn simulate_keystrokes_when_the_save_prompt_window_gets_escape_should_cancel_and_close_the_window() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut opened = changed_document_window(&mut context, "escape.txt").expect("the shell is set up and the document opens");
    let mut dialog = open_save_prompt(&context, &mut opened).expect("the save prompt opened its window");

    // Act
    dialog.simulate_keystrokes("escape");
    opened.window.run_until_parked();

    // Assert
    assert_eq!(save_prompt(&context), Value::Null, "the prompt is gone");
    assert_eq!(is_open_and_saves(&context, &opened), (true, 0), "the document stays open, unsaved");
    assert_eq!(context.windows().len(), 1, "the prompt's window closed");
}

#[test]
fn simulate_keystrokes_when_the_save_prompt_window_gets_enter_should_save_and_close_the_document() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut opened = changed_document_window(&mut context, "enter.txt").expect("the shell is set up and the document opens");
    let mut dialog = open_save_prompt(&context, &mut opened).expect("the save prompt opened its window");

    // Act
    dialog.simulate_keystrokes("enter");
    opened.window.run_until_parked();

    // Assert
    assert_eq!(save_prompt(&context), Value::Null, "the prompt is gone");
    assert_eq!(is_open_and_saves(&context, &opened), (false, 1), "Enter presses Save, the default button");
    assert_eq!(context.windows().len(), 1, "the prompt's window closed");
}

#[test]
fn simulate_close_when_the_save_prompt_window_is_closed_by_its_title_bar_should_cancel() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut opened = changed_document_window(&mut context, "title-bar.txt").expect("the shell is set up and the document opens");
    let mut dialog = open_save_prompt(&context, &mut opened).expect("the save prompt opened its window");

    // Act
    let is_closed = dialog.simulate_close();
    opened.window.run_until_parked();

    // Assert
    assert!(!is_closed, "the window closes when the prompt does, not on its own");
    assert_eq!(save_prompt(&context), Value::Null, "the close button cancels");
    assert_eq!(is_open_and_saves(&context, &opened), (true, 0), "the document stays open, unsaved");
    assert_eq!(context.windows().len(), 1, "the prompt's window closed");
}

#[test]
fn simulate_click_when_dont_save_is_clicked_in_the_save_prompt_window_should_close_the_document_unsaved() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut opened = changed_document_window(&mut context, "dont-save.txt").expect("the shell is set up and the document opens");
    let mut dialog = open_save_prompt(&context, &mut opened).expect("the save prompt opened its window");
    let save = dialog.debug_bounds("dialog-button-Save").expect("the Save button is drawn");
    let dont_save = dialog.debug_bounds("dialog-button-Don't Save").expect("the Don't Save button is drawn");
    let cancel = dialog.debug_bounds("dialog-button-Cancel").expect("the Cancel button is drawn");

    // Act
    dialog.simulate_click(dont_save.center(), Modifiers::none());
    opened.window.run_until_parked();

    // Assert
    assert!(save.right() < dont_save.left() && dont_save.right() < cancel.left(), "EDITOR-121: Save, Don't Save and Cancel, left to right");
    assert_eq!(save_prompt(&context), Value::Null, "the prompt is gone");
    assert_eq!(is_open_and_saves(&context, &opened), (false, 0), "the document closed without being saved");
    assert_eq!(context.windows().len(), 1, "the prompt's window closed");
}

/// Opens `names` in the main window of `opened`, after its own document, binds every command's shortcut, and returns
/// the paths opened.
fn open_more_with_key_bindings(opened: &mut ChangedDocumentWindow, names: &[&str]) -> Vec<PathBuf> {
    let paths: Vec<PathBuf> = names.iter().map(|name| env::temp_dir().join(name)).collect();
    for path in &paths {
        opened.window.update(|_, app| CommandDispatcher::run(OPEN_FILE, &CommandArguments::default().with("path", path.to_string_lossy()), app));
        opened.window.run_until_parked();
    }
    opened.window.update(|_, app| install_key_bindings(app));
    opened.window.run_until_parked();
    paths
}

/// Returns the path of the active document, read in `window`.
fn active_document_path(window: &mut VisualTestContext) -> Option<PathBuf> {
    let documents = window.update(|_, app| StateRegistry::read(app, "shell.documents"))?;
    documents.get("active").and_then(Value::as_str).map(PathBuf::from)
}

/// Covers NAVHIST-015: Ctrl+- runs Navigate Backward and Ctrl+Shift+- runs Navigate Forward.
#[test]
fn simulate_keystrokes_when_ctrl_minus_and_ctrl_shift_minus_are_pressed_should_navigate_backward_and_forward() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut opened = changed_document_window(&mut context, "keys-first.txt").expect("the shell is set up and the document opens");
    let more = open_more_with_key_bindings(&mut opened, &["keys-second.txt", "keys-third.txt"]);

    // Act
    opened.window.simulate_keystrokes("ctrl--");
    opened.window.run_until_parked();
    let after_backward = active_document_path(&mut opened.window);
    opened.window.simulate_keystrokes("ctrl-shift--");
    opened.window.run_until_parked();

    // Assert
    assert_eq!(after_backward.as_ref(), more.first(), "one press goes back one place");
    assert_eq!(active_document_path(&mut opened.window).as_ref(), more.get(1));
}

/// Covers NAVHIST-039: the mouse's back and forward side buttons run Navigate Backward and Navigate Forward, anywhere in
/// the main window.
#[test]
fn simulate_mouse_down_when_the_side_buttons_are_pressed_should_navigate_backward_and_forward() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut opened = changed_document_window(&mut context, "mouse-first.txt").expect("the shell is set up and the document opens");
    let more = open_more_with_key_bindings(&mut opened, &["mouse-second.txt", "mouse-third.txt"]);
    let size = opened.window.update(|window, _| window.viewport_size());
    let positions = [point(size.width / 2.0, size.height / 2.0), point(px(30.0), px(45.0))];
    let mut reached = Vec::new();

    for position in positions {
        // Act
        for direction in [NavigationDirection::Back, NavigationDirection::Forward] {
            opened.window.simulate_mouse_down(position, MouseButton::Navigate(direction), Modifiers::none());
            opened.window.simulate_mouse_up(position, MouseButton::Navigate(direction), Modifiers::none());
            opened.window.run_until_parked();
            reached.push(active_document_path(&mut opened.window));
        }
    }

    // Assert
    let second = more.first().cloned();
    let third = more.get(1).cloned();
    assert_eq!(reached, [second.clone(), third.clone(), second, third], "one press is one step, over the documents and over the toolbar row");
}

/// Opens two changed documents in the window of `shell`, selects the first in the explorer, gives the explorer the focus,
/// and returns the paths of the selected and the active document.
fn open_selected_and_active(shell: &FileCommandShell, names: [&str; 2]) -> (PathBuf, PathBuf) {
    let [selected, active] = names.map(|name| shell.open(name));
    shell.change(&selected);
    shell.change(&active);
    shell.select(&one(names[0]), &[&selected]);
    shell.show(EXPLORER);
    (selected, active)
}

/// Covers FILECMD-005 and FILECMD-020: Ctrl+S works in the document and in the explorer, and saves what the one clicked
/// into last applies to. Clicking into the document counts although its caret does not move.
#[test]
fn simulate_keystrokes_when_ctrl_s_is_pressed_should_save_for_the_document_or_the_explorer_clicked_into_last() {
    // Arrange
    let mut shell = FileCommandShell::new().expect("the shell can be set up");
    let mut window = shell.open_window();
    let (selected, active) = open_selected_and_active(&shell, ["keys-selected.txt", "keys-active.txt"]);
    let document = window.debug_bounds("fake-document").expect("the active document is drawn").center();
    let explorer = window.debug_bounds("explorer").expect("the explorer is drawn").center();

    // Act
    window.simulate_click(document, Modifiers::none());
    window.simulate_keystrokes("ctrl-s");
    let after_document = (shell.changes_and_saves(&selected), shell.changes_and_saves(&active));
    shell.change(&active);
    window.simulate_click(explorer, Modifiers::none());
    window.simulate_keystrokes("ctrl-s");
    let after_explorer = (shell.changes_and_saves(&selected), shell.changes_and_saves(&active));

    // Assert
    assert_eq!(after_document, (Some((true, 0)), Some((false, 1))), "the document was clicked into");
    assert_eq!(after_explorer, (Some((false, 1)), Some((true, 1))), "the explorer was clicked into");
}

/// Covers FILECMD-005, FILECMD-010 and FILECMD-015: the other three shortcuts work while the explorer has the focus.
#[test]
fn simulate_keystrokes_when_the_explorer_has_the_focus_should_run_the_other_file_commands_too() {
    // Arrange
    let mut shell = FileCommandShell::new().expect("the shell can be set up");
    let mut window = shell.open_window();
    let (selected, active) = open_selected_and_active(&shell, ["global-selected.txt", "global-active.txt"]);
    shell.set_status(UNTOUCHED);

    // Act
    window.simulate_keystrokes("ctrl-shift-n");
    let after_new_project = shell.status();
    window.simulate_keystrokes("ctrl-o");
    let has_asked_for_a_file = shell.context.did_prompt_for_paths();
    window.simulate_keystrokes("ctrl-shift-s");

    // Assert
    assert!(after_new_project.contains("New Project"), "Ctrl+Shift+N says that New Project is not implemented: {after_new_project}");
    assert!(has_asked_for_a_file, "Ctrl+O shows the operating system's file picker");
    assert_eq!(shell.changes_and_saves(&selected), Some((false, 1)), "Ctrl+Shift+S saves every changed document");
    assert_eq!(shell.changes_and_saves(&active), Some((false, 1)));
}

/// Covers FILECMD-024: with nothing to apply to, the save shortcuts do nothing and show no message.
#[test]
fn simulate_keystrokes_when_the_save_commands_are_disabled_should_leave_the_status_bar_alone() {
    // Arrange
    let mut shell = FileCommandShell::new().expect("the shell can be set up");
    let mut window = shell.open_window();
    shell.show(OUTPUT);
    shell.set_status(UNTOUCHED);
    let cases = [("Save Selected Items", "ctrl-s"), ("Save All", "ctrl-shift-s")];

    for (case, keystrokes) in cases {
        // Act
        window.simulate_keystrokes(keystrokes);

        // Assert
        assert_eq!(shell.status(), UNTOUCHED, "case: {case}");
    }
}

/// Covers FILECMD-005: clicking a toolbar button leaves the focus where it is, so Save Selected Items saves what is
/// selected in the focused explorer.
#[test]
fn simulate_click_when_the_save_button_is_clicked_should_save_the_selected_file_and_keep_the_focus() {
    // Arrange
    let mut shell = FileCommandShell::new().expect("the shell can be set up");
    let mut window = shell.open_window();
    let (selected, active) = open_selected_and_active(&shell, ["click-selected.txt", "click-active.txt"]);
    let explorer_focus = shell.explorer_focus();
    let is_focused_before = window.update(|window, _| explorer_focus.is_focused(window));
    let save = window.debug_bounds("file.save-button").expect("the Save Selected Items button is drawn");

    // Act
    window.simulate_click(save.center(), Modifiers::none());
    window.run_until_parked();

    // Assert
    assert!(is_focused_before, "the explorer had the focus");
    assert!(window.update(|window, _| explorer_focus.is_focused(window)), "the explorer still has the focus");
    assert_eq!(shell.changes_and_saves(&selected), Some((false, 1)));
    assert_eq!(shell.changes_and_saves(&active), Some((true, 0)));
}

/// Covers FILECMD-001 and FILECMD-002: the four buttons stand side by side, after Navigate Forward, and only New Project,
/// as wide as Navigate Backward, has a drop-down part.
#[test]
fn render_when_the_toolbar_is_drawn_should_show_the_file_buttons_side_by_side_after_the_navigation_buttons() {
    // Arrange
    let mut shell = FileCommandShell::new().expect("the shell can be set up");

    // Act
    let mut window = shell.open_window();

    // Assert
    let bounds = [
        "view.navigate-backward-button",
        "view.navigate-forward-button",
        "file.new-project-button",
        "file.open-file-button",
        "file.save-button",
        "file.save-all-button",
    ]
    .map(|selector| window.debug_bounds(selector).expect("every toolbar button is drawn"));
    let [backward, forward, new_project, open_file, save, save_all] = bounds;
    assert!(forward.right() < new_project.left(), "a separator stands between the groups");
    assert_eq!([new_project.right(), open_file.right(), save.right()], [open_file.left(), save.left(), save_all.left()], "the buttons touch each other");
    assert_eq!(new_project.size, backward.size, "a split button like Navigate Backward");
    assert_eq!([open_file.size, save.size, save_all.size], [forward.size; 3]);
    assert!(new_project.size.width > open_file.size.width);
}

/// Covers FILECMD-010, FILECMD-011 and MAINWIN-041: the glyph part runs New Project, the drop-down part opens its list, and
/// Esc closes the list and gives the focus back.
#[test]
fn simulate_click_when_the_parts_of_new_project_are_clicked_should_report_it_or_open_its_list() {
    // Arrange
    let mut shell = FileCommandShell::new().expect("the shell can be set up");
    let mut window = shell.open_window();
    shell.show(EXPLORER);
    shell.set_status(UNTOUCHED);
    let button = window.debug_bounds("file.new-project-button").expect("the New Project button is drawn");
    let drop_down = window.debug_bounds("file.new-project-list-drop-down").expect("its drop-down part is drawn");
    let glyph = point((button.left() + drop_down.left()) / 2.0, button.center().y);
    let is_list_open = |current: &FileCommandShell| current.toolbar_button("file.new-project").pointer("/dropDown/isOpen").cloned();

    // Act
    window.simulate_click(glyph, Modifiers::none());
    window.run_until_parked();
    let after_glyph = (shell.status(), is_list_open(&shell));
    window.simulate_click(drop_down.center(), Modifiers::none());
    window.run_until_parked();
    let after_drop_down = is_list_open(&shell);
    window.simulate_keystrokes("escape");
    let after_escape = is_list_open(&shell);

    // Assert
    assert!(after_glyph.0.contains("New Project"), "the status bar says that New Project is not implemented: {}", after_glyph.0);
    assert_eq!(after_glyph.1, Some(json!(false)), "the glyph part opens no list");
    assert_eq!(after_drop_down, Some(json!(true)));
    assert_eq!(after_escape, Some(json!(false)));
    let explorer_focus = shell.explorer_focus();
    assert!(window.update(|window, _| explorer_focus.is_focused(window)), "the focus is back where it was");
}

/// Covers FILECMD-037: a drawn button follows edits and the selection, so one drawn disabled works once there is something
/// to save.
#[test]
fn simulate_click_when_a_selected_file_gains_changes_after_the_button_was_drawn_disabled_should_save_it() {
    // Arrange
    let cases = [("the selected file is edited", true), ("a changed file is selected", false)];

    for (case, is_selected_first) in cases {
        let mut shell = FileCommandShell::new().expect("the shell can be set up");
        let mut window = shell.open_window();
        let path = shell.open("follows.txt");
        shell.show(EXPLORER);
        if is_selected_first {
            shell.select(&one("follows.txt"), &[&path]);
        } else {
            shell.change(&path);
        }
        let save = window.debug_bounds("file.save-button").expect("the Save Selected Items button is drawn").center();
        window.simulate_click(save, Modifiers::none());
        window.run_until_parked();
        let saves_while_disabled = shell.changes_and_saves(&path).map(|(_, saves)| saves);
        if is_selected_first {
            shell.change(&path);
        } else {
            shell.select(&one("follows.txt"), &[&path]);
        }

        // Act
        window.simulate_click(save, Modifiers::none());
        window.run_until_parked();

        // Assert
        assert_eq!(saves_while_disabled, Some(0), "case: {case}: the disabled button saves nothing");
        assert_eq!(shell.changes_and_saves(&path), Some((false, 1)), "case: {case}");
    }
}

/// Covers FILECMD-020 and FILECMD-025: an open menu holds the keyboard, but the user still works in the explorer, so the
/// menu's Save row names the item selected there.
#[test]
fn simulate_click_when_the_file_menu_is_opened_from_the_explorer_should_still_name_the_selected_item() {
    // Arrange
    let mut shell = FileCommandShell::new().expect("the shell can be set up");
    let mut window = shell.open_window();
    let (selected, active) = open_selected_and_active(&shell, ["menu-selected.txt", "menu-active.txt"]);
    let explorer_focus = shell.explorer_focus();
    let metrics = Theme::dark().metrics;
    let file_title = point(px(metrics.frame_margin.get() + metrics.menu_item_padding.get()), px(metrics.menu_strip_height.get() / 2.0));

    // Act
    window.simulate_click(file_title, Modifiers::none());
    window.run_until_parked();
    let is_menu_open = !window.update(|window, _| explorer_focus.is_focused(window));
    let row_while_open = shell.file_menu_row("file.save");
    window.simulate_keystrokes("escape");
    window.simulate_keystrokes("ctrl-s");

    // Assert
    assert!(is_menu_open, "the open menu holds the keyboard focus");
    assert_eq!(row_while_open, (Some("Save menu-selected.txt".to_owned()), Some(true)));
    assert_eq!(shell.changes_and_saves(&selected), Some((false, 1)));
    assert_eq!(shell.changes_and_saves(&active), Some((true, 0)));
}

/// Covers MAINWIN-042 and MAINWIN-041: the tooltip shows while the pointer rests on a button, but not over the list that a press
/// on its drop-down part opened, also when the press came before the tooltip did.
#[test]
fn render_when_the_new_project_list_is_open_should_not_show_the_buttons_tooltip_over_it() {
    for is_pressed in [false, true] {
        // Arrange
        let mut shell = FileCommandShell::new().expect("the shell can be set up");
        let mut window = shell.open_window();
        let drop_down = window.debug_bounds("file.new-project-list-drop-down").expect("the drop-down part is drawn").center();
        window.simulate_mouse_move(drop_down, None, Modifiers::none());

        // Act
        if is_pressed {
            window.simulate_click(drop_down, Modifiers::none());
        }
        window.executor().advance_clock(Duration::from_secs(1));
        window.run_until_parked();

        // Assert
        assert_eq!(window.debug_bounds("tooltip").is_some(), !is_pressed, "pressed: {is_pressed}");
    }
}

/// Moves the pointer to `position`, lets it rest there for longer than the pause before a tooltip, and returns where the
/// tooltip is drawn, or `None` when none shows.
pub(crate) fn tooltip_after_resting_at(window: &mut VisualTestContext, position: Point<Pixels>) -> Option<Bounds<Pixels>> {
    window.simulate_mouse_move(position, None, Modifiers::none());
    window.executor().advance_clock(Duration::from_secs(1));
    window.run_until_parked();
    window.debug_bounds("tooltip")
}

/// Covers MAINWIN-042: the tooltip opens just below the toolbar, near the pointer, and covers no button of it, wherever in
/// the button the pointer rests; in the main toolbar and in a tool window's.
#[test]
fn render_when_the_pointer_rests_on_a_toolbar_button_should_show_its_tooltip_below_the_toolbar() {
    // Arrange
    let mut shell = FileCommandShell::new().expect("the shell can be set up");
    shell
        .context
        .update(|app| {
            CommandDispatcher::register(app, Command::new(CommandId::new("test.plain"), "Plain").not_implemented(), None)?;
            CommandDispatcher::register(app, Command::new(CommandId::new("test.checked"), "Checked").not_implemented(), None)?;
            let tool_window = app.new(|view_context| ToolbarWindow { focus_handle: view_context.focus_handle() });
            let registration = tool_window_registration(ToolWindowEntry::new("Tools", &tool_window, app), DockSide::Right);
            register_tool_window(app, &shell.docking, TOOLS, registration, Command::new(CommandId::new("test.show-tools"), "Tools"))
        })
        .expect("the ids are new");
    let mut window = shell.open_window();
    shell.show(TOOLS);
    let main_toolbar = vec![
        "view.navigate-backward-button",
        "view.navigate-forward-button",
        "file.new-project-button",
        "file.open-file-button",
        "file.save-button",
        "file.save-all-button",
    ];
    let cases = [("file.save-button", main_toolbar), ("test.plain-button", vec!["test.plain-button", "test.checked-button"])];

    for (selector, toolbar) in cases {
        let button = window.debug_bounds(selector).expect("the button is drawn");
        let toolbar: Vec<Bounds<Pixels>> = toolbar.into_iter().filter_map(|other| window.debug_bounds(other)).collect();
        let inset = px(3.0);
        let near_top = point(button.left() + inset, button.top() + inset);
        let near_bottom = point(button.right() - inset, button.bottom() - inset);

        // Act
        let tooltips = [near_top, near_bottom].map(|pointer| {
            let away = tooltip_after_resting_at(&mut window, point(button.left(), button.bottom() + px(200.0)));
            (pointer, away, tooltip_after_resting_at(&mut window, pointer).expect("the tooltip shows"))
        });

        // Assert
        for (pointer, away, tooltip) in tooltips {
            let case = format!("{selector} {button:?}, pointer at {pointer:?}, tooltip {tooltip:?}");
            assert_eq!(away, None, "{case}: no tooltip shows away from the toolbar");
            assert!(toolbar.iter().all(|other| tooltip.top() > other.bottom()), "{case}: it is below the toolbar");
            assert!(toolbar.iter().all(|other| !tooltip.intersects(other)), "{case}: it covers no button");
            assert!(tooltip.top() - button.bottom() < tooltip.size.height, "{case}: it is close to the toolbar");
            assert!((tooltip.left() - pointer.x).abs() < button.size.width / 2.0, "{case}: its left edge is near the pointer");
        }
        assert_eq!(tooltips[0].2.top(), tooltips[1].2.top(), "{selector}: the height of the pointer in the button does not matter");
    }
}

/// Covers MAINWIN-042: a press on the button, enabled or not, takes a tooltip away that shows or is about to, and none comes
/// back until the pointer has left the button and rested on it again.
#[test]
fn simulate_mouse_down_when_the_pointer_rests_on_a_button_should_keep_its_tooltip_away_until_the_pointer_comes_back() {
    let cases = [(true, false), (true, true), (false, false), (false, true)];

    for (is_enabled, is_showing) in cases {
        // Arrange
        let mut shell = FileCommandShell::new().expect("the shell can be set up");
        let mut window = shell.open_window();
        if is_enabled {
            shell.open("pressed.txt");
        }
        let button = window.debug_bounds("file.save-button").expect("the Save Selected Items button is drawn");
        let (pressed, moved) = (button.center(), button.center() + point(px(2.0), px(2.0)));
        let mut shown_before = None;
        if is_showing {
            shown_before = tooltip_after_resting_at(&mut window, pressed);
        } else {
            window.simulate_mouse_move(pressed, None, Modifiers::none());
        }

        // Act
        window.simulate_mouse_down(pressed, MouseButton::Left, Modifiers::none());
        window.run_until_parked();
        let right_after_press = window.debug_bounds("tooltip");
        window.executor().advance_clock(Duration::from_secs(1));
        window.run_until_parked();
        let while_held = window.debug_bounds("tooltip");
        window.simulate_mouse_up(pressed, MouseButton::Left, Modifiers::none());
        let after_release = tooltip_after_resting_at(&mut window, pressed);
        let after_move_inside = tooltip_after_resting_at(&mut window, moved);
        let away = tooltip_after_resting_at(&mut window, button.center() + point(px(0.0), px(200.0)));
        let after_coming_back = tooltip_after_resting_at(&mut window, pressed);

        // Assert
        let case = format!("enabled: {is_enabled}, showing: {is_showing}");
        assert_eq!(shown_before.is_some(), is_showing, "{case}: before the press");
        assert_eq!(right_after_press, None, "{case}: right after the press");
        assert_eq!(while_held, None, "{case}: while the button is held down");
        assert_eq!(after_release, None, "{case}: the pointer has not moved since the press");
        assert_eq!(after_move_inside, None, "{case}: the pointer has not left the button since the press");
        assert_eq!(away, None, "{case}: the pointer is away from the button");
        assert!(after_coming_back.is_some(), "{case}: the pointer came back and rested");
    }
}

/// Covers MAINWIN-041: the list's top border runs along the button's bottom edge, and its left border is right of the button's.
#[test]
fn simulate_click_when_the_new_project_list_opens_should_hang_it_from_the_buttons_bottom_edge() {
    // Arrange
    let mut shell = FileCommandShell::new().expect("the shell can be set up");
    let mut window = shell.open_window();
    let drop_down = window.debug_bounds("file.new-project-list-drop-down").expect("the drop-down part is drawn").center();

    // Act
    window.simulate_click(drop_down, Modifiers::none());
    window.run_until_parked();

    // Assert
    let button = window.debug_bounds("file.new-project-button").expect("the button is drawn");
    let list = window.debug_bounds("menu-0").expect("the list is drawn");
    let border = px(1.0);
    assert_eq!(list.left(), button.left() + border);
    assert_eq!(list.top(), button.bottom() - border);
}

/// Covers DOCK-027: pressing Ctrl while the pointer rests takes the guides away, and letting it go brings them back, also while the focus is outside the dock
/// area, where changed modifier keys do not go through it.
#[test]
fn simulate_modifiers_change_when_the_focus_is_outside_the_dock_area_should_still_reach_the_drag() {
    // Arrange
    let mut shell = FileCommandShell::new().expect("the shell can be set up");
    let mut window = shell.open_window();
    let title = window.debug_bounds("tool-window-title-text").expect("the title bar is drawn").center();
    let aside = title - point(px(300.0), px(-100.0));
    window.update(|drawn, _| drawn.activate_window());
    window.run_until_parked();
    window.simulate_mouse_down(title, MouseButton::Left, Modifiers::none());
    for _ in 0..2 {
        window.simulate_mouse_move(aside, Some(MouseButton::Left), Modifiers::none());
        window.run_until_parked();
    }
    let elsewhere = window.update(|drawn, app| {
        // Nothing drawn has this focus, so it goes to the main window itself (DOCK-044).
        let elsewhere = app.focus_handle();
        drawn.focus(&elsewhere, app);
        elsewhere
    });
    window.run_until_parked();
    let is_in_main_window = window.update(|drawn, app| drawn.focused(app).is_some_and(|focused| focused != elsewhere));
    let at_first = window.debug_bounds("dock-edge-plate-left");

    // Act
    window.simulate_modifiers_change(Modifiers::control());
    window.run_until_parked();
    let while_held = window.debug_bounds("dock-edge-plate-left");
    window.simulate_modifiers_change(Modifiers::none());
    window.run_until_parked();
    let after_release = window.debug_bounds("dock-edge-plate-left");

    // Assert
    assert!(is_in_main_window, "the focus did not go to the main window");
    assert!(at_first.is_some(), "the guides are not drawn");
    assert_eq!((while_held, after_release), (None, at_first));
}
