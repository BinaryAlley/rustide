//! Integration tests for [`NavigationService`] as an extension point: document editors reporting caret movements and
//! edits, tool windows taking part with their selected item, and the history list drawn in the main window.

use std::{cell::RefCell, env, path::PathBuf, rc::Rc};

use gpui::{App, AppContext as _, Context, Entity, FocusHandle, Focusable, IntoElement, Modifiers, Render, TestAppContext, VisualTestContext, Window, div, px};
use rustide_commands::{Command, CommandArguments, CommandId, CommandOutcome};
use rustide_text::{ByteOffset, EditedText, LineIndex, TextChange, TextEdit, TextPosition, TextSnapshot, TextVersion};
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, CommandDispatcher, DockSide, DockingService, DocumentEditorFactory, DocumentEntry, DocumentWell, MainWindow, NAVIGATE_BACKWARD,
    NAVIGATION_HISTORY_LIST, NavigationService, OPEN_FILE, SHOW_TOOL_WINDOW, SolutionService, StateRegistry, StatusMessage, ToolWindowEntry, ToolWindowId,
    ToolWindowNavigation, register_docking_commands, register_document_editor, register_shell_commands, register_shell_states, register_tool_window,
    tool_window,
};
use rustide_workspace::HostLaunchOptions;
use serde_json::{Value, json};

use crate::fake_document_view::{FakeDocumentView, report_insertion};

/// The tool window that takes part in the history.
const EXPLORER: ToolWindowId = ToolWindowId::new("explorer");

/// The tool window that does not take part in the history.
const OUTPUT: ToolWindowId = ToolWindowId::new("output");

/// A tool window with nothing in it.
struct BlankToolWindow {
    /// Its focus handle.
    focus_handle: FocusHandle,
}

impl Focusable for BlankToolWindow {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for BlankToolWindow {
    fn render(&mut self, _window: &mut Window, _context: &mut Context<'_, Self>) -> impl IntoElement {
        div()
    }
}

/// The item selected in the explorer, which the test sets, and the items the history selected in it again.
#[derive(Default)]
struct ExplorerSelection {
    /// The key of the item selected now.
    selected: Rc<RefCell<Option<String>>>,
    /// The keys the history asked the explorer to select, in order.
    selected_again: Rc<RefCell<Vec<String>>>,
}

/// The shell with a fake editor for `.txt` files and two tool windows, and what the tests look at.
struct Shell {
    /// The open documents.
    documents: Entity<DocumentWell>,
    /// The docking service.
    docking: Entity<DockingService>,
    /// The solution service.
    solution: Entity<SolutionService>,
    /// The explorer's selection.
    explorer: ExplorerSelection,
}

/// Sets up the shell's commands and states, a fake editor for `.txt` files, and the explorer, which takes part in the
/// history and cannot select the item `gone`, and the output, which does not take part.
fn shell(context: &TestAppContext) -> Result<Shell, String> {
    let explorer = ExplorerSelection::default();
    let reader = Rc::clone(&explorer.selected);
    let selector = Rc::clone(&explorer.selected_again);
    context.update(|app| {
        app.set_global(ActiveTheme(Theme::dark()));
        app.set_global(StatusMessage::default());
        let solution = app.new(|_| SolutionService::new(HostLaunchOptions::from_environment()));
        let documents = app.new(|_| DocumentWell::new());
        let docking = app.new(|_| DockingService::new(0.25));
        register_shell_commands(app, &solution, &documents).map_err(|error| error.to_string())?;
        register_shell_states(app, &solution).map_err(str::to_owned)?;
        register_docking_commands(app, &docking).map_err(|error| error.to_string())?;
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
        let explorer_navigation = ToolWindowNavigation {
            selected_item: Rc::new(move |_| reader.borrow().clone()),
            select_item: Rc::new(move |key, _| {
                if key == "gone" {
                    return Err("the item is gone".to_owned());
                }
                selector.borrow_mut().push(key.to_owned());
                Ok(())
            }),
        };
        for (id, title, show, navigation) in
            [(EXPLORER, "Explorer", "test.show-explorer", Some(explorer_navigation)), (OUTPUT, "Output", "test.show-output", None)]
        {
            let view = app.new(|view_context| BlankToolWindow { focus_handle: view_context.focus_handle() });
            let entry = ToolWindowEntry::new(title, &view, app);
            let registered = tool_window(entry, DockSide::Right);
            let registered = match navigation {
                Some(navigation) => registered.with_navigation(navigation),
                None => registered,
            };
            register_tool_window(app, &docking, id, registered, Command::new(CommandId::new(show), title)).map_err(|error| error.to_string())?;
        }
        Ok(Shell { documents, docking, solution, explorer })
    })
}

/// Runs the command `id` with the arguments `pairs`, as automation does.
fn run(context: &TestAppContext, id: CommandId, pairs: &[(&str, &str)]) -> CommandOutcome {
    let arguments = pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value));
    let outcome = context.update(|app| CommandDispatcher::run(id, &arguments, app));
    context.run_until_parked();
    outcome
}

/// Opens the file `name` and returns its path.
fn open(context: &TestAppContext, name: &str) -> PathBuf {
    let path = env::temp_dir().join(name);
    run(context, OPEN_FILE, &[("path", &path.to_string_lossy())]);
    path
}

/// Shows the tool window `id`.
fn show(context: &TestAppContext, id: ToolWindowId) -> CommandOutcome {
    run(context, SHOW_TOOL_WINDOW, &[("toolWindow", id.as_str())])
}

/// Returns the position at `line` and `column`, both counted from 0.
fn at(line: usize, column: usize) -> TextPosition {
    TextPosition::new(LineIndex::new(line), ByteOffset::new(column))
}

/// Returns the rows of the `shell.navigation-history` state, top to bottom.
fn rows(context: &TestAppContext) -> Vec<Value> {
    let history = context.read(|app| StateRegistry::read(app, "shell.navigation-history")).unwrap_or_default();
    history.get("rows").and_then(Value::as_array).cloned().unwrap_or_default()
}

/// Returns the line, counted from 1, of each document row, and `None` for each tool window row, top to bottom.
fn lines(context: &TestAppContext) -> Vec<Option<u64>> {
    rows(context).iter().map(|row| row.get("line").and_then(Value::as_u64)).collect()
}

/// Returns the index, from the top, of the row of the current place.
fn current_row(context: &TestAppContext) -> Option<usize> {
    rows(context).iter().position(|row| row.get("isCurrent") == Some(&json!(true)))
}

/// Returns whether the history list is open.
fn is_list_open(context: &TestAppContext) -> Option<bool> {
    context.read(|app| StateRegistry::read(app, "shell.navigation-history"))?.get("isListOpen").and_then(Value::as_bool)
}

/// Covers NAVHIST-020: a caret movement of 11 lines or more in the active document records a jump; one in another
/// document records nothing.
#[test]
fn report_caret_movement_when_the_caret_moves_far_should_record_it_only_for_the_active_document() {
    // Arrange
    let context = TestAppContext::single();
    shell(&context).expect("the shell can be set up");
    let first = open(&context, "service-moves-first.txt");
    let second = open(&context, "service-moves-second.txt");

    // Act
    context.update(|app| {
        NavigationService::report_caret_movement(app, &second, at(0, 0), at(30, 4));
        NavigationService::report_caret_movement(app, &first, at(0, 0), at(40, 0));
    });

    // Assert
    assert_eq!(lines(&context), [Some(31), Some(1), Some(1)], "rows: {:?}", rows(&context));
    assert_eq!(rows(&context).first().and_then(|row| row.get("character")), Some(&json!(5)), "past the end of a line, each byte counts as a character");
}

/// Covers NAVHIST-023: an edit moves the document's places with their text, and an edit far from the current place
/// records a place.
#[test]
fn report_edit_when_lines_are_inserted_above_places_should_move_them_and_record_the_edit() {
    // Arrange
    let context = TestAppContext::single();
    shell(&context).expect("the shell can be set up");
    let path = open(&context, "service-edits.txt");
    context.update(|app| NavigationService::report_caret_movement(app, &path, at(0, 0), at(30, 0)));

    // Act
    context.update(|app| report_insertion(app, &path, at(10, 0), &"\n".repeat(5)));

    // Assert
    assert_eq!(lines(&context), [Some(16), Some(36), Some(1)], "rows: {:?}", rows(&context));
}

/// Covers NAVHIST-023 and QUICKFIND-024: a change that a feature makes moves the document's places with their text, but is no place itself.
#[test]
fn report_change_when_lines_are_inserted_above_places_should_move_them_and_record_nothing() {
    // Arrange
    let context = TestAppContext::single();
    shell(&context).expect("the shell can be set up");
    let path = open(&context, "service-changes.txt");
    context.update(|app| NavigationService::report_caret_movement(app, &path, at(0, 0), at(30, 0)));
    let before = TextSnapshot::new(&"\n".repeat(40), TextVersion::default());
    let place = ByteOffset::new(10);
    let edited = EditedText::new(&before, &[TextEdit::new(place..place, "\n".repeat(5))]).expect("the place is in the text");
    let change = TextChange { start: place, old_end: place, new_end: ByteOffset::new(15) };

    // Act
    context.update(|app| NavigationService::report_change(app, &path, &before, edited.after(), change));

    // Assert
    assert_eq!(lines(&context), [Some(36), Some(1)], "rows: {:?}", rows(&context));
}

/// Covers NAVHIST-024: showing a participating tool window records it with its selected item, a new selection in it
/// updates that place, and going back to it shows it and selects the item again.
#[test]
fn navigate_backward_when_a_tool_window_place_is_reached_should_show_it_and_select_its_item_again() {
    // Arrange
    let context = TestAppContext::single();
    let shell = shell(&context).expect("the shell can be set up");
    open(&context, "service-tool-first.txt");
    shell.explorer.selected.replace(Some("Shop".to_owned()));
    show(&context, EXPLORER);
    shell.explorer.selected.replace(Some("Shop/Order.cs".to_owned()));
    context.update(|app| NavigationService::record_tool_window_activation(app, EXPLORER));
    open(&context, "service-tool-second.txt");

    // Act
    let outcome = run(&context, NAVIGATE_BACKWARD, &[]);

    // Assert
    assert!(matches!(outcome, CommandOutcome::Completed), "{outcome:?}");
    let explorer_row = rows(&context).get(1).cloned().unwrap_or_default();
    assert_eq!(
        explorer_row,
        json!({ "kind": "toolWindow", "toolWindow": "explorer", "selectedItem": "Shop/Order.cs", "text": "Explorer", "isCurrent": true }),
        "rows: {:?}",
        rows(&context)
    );
    assert_eq!(rows(&context).len(), 3);
    assert_eq!(*shell.explorer.selected_again.borrow(), ["Shop/Order.cs"]);
    assert_eq!(context.read(|app| shell.docking.read(app).active()), Some(EXPLORER));
}

/// Covers NAVHIST-024: a tool window that does not take part records nothing, and an item that cannot be selected
/// again still brings the tool window back.
#[test]
fn record_tool_window_activation_when_the_tool_window_does_not_take_part_or_its_item_is_gone_should_record_nothing_or_still_go_there() {
    // Arrange
    let context = TestAppContext::single();
    let shell = shell(&context).expect("the shell can be set up");
    open(&context, "service-gone.txt");
    show(&context, OUTPUT);
    let after_output = rows(&context).len();
    shell.explorer.selected.replace(Some("gone".to_owned()));
    show(&context, EXPLORER);
    open(&context, "service-gone-second.txt");

    // Act
    let outcome = run(&context, NAVIGATE_BACKWARD, &[]);

    // Assert
    assert_eq!(after_output, 1, "rows: {:?}", rows(&context));
    assert!(matches!(outcome, CommandOutcome::Completed), "{outcome:?}");
    assert_eq!(current_row(&context), Some(1));
    assert!(shell.explorer.selected_again.borrow().is_empty());
}

/// Covers NAVHIST-024: working in the active document again after a tool window, by moving its caret a little or
/// editing it, records a jump from the tool window.
#[test]
fn report_caret_movement_and_report_edit_when_the_user_was_in_a_tool_window_should_record_a_jump_from_it() {
    // Arrange
    let context = TestAppContext::single();
    shell(&context).expect("the shell can be set up");
    let path = open(&context, "service-back-to-text.txt");
    show(&context, EXPLORER);

    // Act
    context.update(|app| NavigationService::report_caret_movement(app, &path, at(0, 0), at(2, 0)));
    run(&context, CommandId::new("test.show-explorer"), &[]);
    context.update(|app| report_insertion(app, &path, at(2, 0), "x"));

    // Assert
    let rows = rows(&context);
    let kinds: Vec<Option<&str>> = rows.iter().map(|row| row.get("kind").and_then(Value::as_str)).collect();
    assert_eq!(kinds, [Some("document"), Some("toolWindow"), Some("document"), Some("toolWindow"), Some("document")], "rows: {rows:?}");
}

/// Covers NAVHIST-020: reports about a document that is not the active one record nothing.
#[test]
fn report_caret_movement_when_nothing_is_open_should_record_nothing() {
    // Arrange
    let context = TestAppContext::single();
    shell(&context).expect("the shell can be set up");
    let path = env::temp_dir().join("service-not-open.txt");

    // Act
    context.update(|app| {
        NavigationService::report_caret_movement(app, &path, at(0, 0), at(50, 0));
        report_insertion(app, &path, at(0, 0), &"\n".repeat(30));
    });

    // Assert
    assert!(rows(&context).is_empty(), "rows: {:?}", rows(&context));
}

/// Covers NAVHIST-037: closing the solution closes the history list too.
#[test]
fn close_solution_when_the_list_is_open_should_close_it() {
    // Arrange
    let context = TestAppContext::single();
    let shell = shell(&context).expect("the shell can be set up");
    open(&context, "service-close-first.txt");
    open(&context, "service-close-second.txt");
    run(&context, NAVIGATION_HISTORY_LIST, &[]);

    // Act
    context.update(|app| shell.solution.update(app, SolutionService::close));

    // Assert
    assert_eq!(is_list_open(&context), Some(false));
    assert_eq!(rows(&context), Vec::<Value>::new());
}

/// Opens a main window over the shell of `context` with two documents open, and returns it with their paths; `None`
/// when the shell cannot be set up.
fn main_window(context: &mut TestAppContext, names: [&str; 2]) -> Option<(VisualTestContext, [PathBuf; 2])> {
    let shell = shell(context).ok()?;
    let documents = shell.documents.clone();
    let (_main_window, added) =
        context.add_window_view(|window, window_context| MainWindow::new(shell.solution.clone(), shell.docking.clone(), documents, window, window_context));
    let window = added.clone();
    let paths = names.map(|name| open(context, name));
    window.run_until_parked();
    Some((window, paths))
}

/// Returns the path of the active document, read in `window`.
fn active(window: &mut VisualTestContext) -> Option<PathBuf> {
    let documents = window.update(|_, app| StateRegistry::read(app, "shell.documents"))?;
    documents.get("active").and_then(Value::as_str).map(PathBuf::from)
}

/// Covers NAVHIST-010 and NAVHIST-013: the drop-down part of Navigate Backward opens the list under it, and a click on
/// a row goes to its place and closes the list.
#[test]
fn simulate_click_when_a_row_of_the_open_list_is_clicked_should_go_to_its_place_and_close_the_list() {
    // Arrange
    let mut context = TestAppContext::single();
    let (mut window, [first, _second]) = main_window(&mut context, ["window-list-first.txt", "window-list-second.txt"]).expect("the shell can be set up");
    let drop_down = window.debug_bounds("view.navigation-history-list-drop-down").expect("Navigate Backward has a drop-down part");
    window.simulate_click(drop_down.center(), Modifiers::none());
    window.run_until_parked();
    let is_open_after_click = is_list_open(&context);
    let row = window.debug_bounds("menu-choice-1").expect("the list shows a row for the first document");

    // Act
    window.simulate_click(row.center(), Modifiers::none());
    window.run_until_parked();

    // Assert
    assert_eq!(is_open_after_click, Some(true));
    assert!(row.top() >= drop_down.bottom() - px(1.0), "the list opens under the button");
    assert_eq!(is_list_open(&context), Some(false));
    assert_eq!(active(&mut window), Some(first));
    assert!(window.debug_bounds("menu-choice-0").is_none(), "the list is gone");
}

/// Covers NAVHIST-013: Esc closes the open list without going anywhere, and the command closes it as well.
#[test]
fn simulate_keystrokes_when_escape_is_pressed_in_the_open_list_should_close_it_and_stay() {
    // Arrange
    let mut context = TestAppContext::single();
    let (mut window, [_first, second]) = main_window(&mut context, ["window-escape-first.txt", "window-escape-second.txt"]).expect("the shell can be set up");
    run(&context, NAVIGATION_HISTORY_LIST, &[]);
    window.run_until_parked();

    // Act
    window.simulate_keystrokes("escape");
    window.run_until_parked();
    let after_escape = is_list_open(&context);
    run(&context, NAVIGATION_HISTORY_LIST, &[]);
    window.run_until_parked();
    run(&context, NAVIGATION_HISTORY_LIST, &[]);
    window.run_until_parked();

    // Assert
    assert_eq!(after_escape, Some(false));
    assert_eq!(is_list_open(&context), Some(false), "running the list's command again closes it");
    assert!(window.debug_bounds("menu-choice-0").is_none());
    assert_eq!(active(&mut window), Some(second));
}
