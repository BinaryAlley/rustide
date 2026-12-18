//! Integration tests for [`SolutionExplorer`], drawn in a headless window with a loaded solution.

use std::{
    cell::RefCell,
    fs,
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui::{AppContext as _, Entity, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, TestAppContext, point, px};
use rustide_commands::{Command, CommandArguments, CommandAvailability, CommandId, CommandOutcome, CommandParameter, ParameterKind};
use rustide_solution_explorer::SolutionExplorer;
use rustide_testkit::Override;
use rustide_user_interface::{
    CommandDispatcher, CommandHandler, DockingService, DocumentEditorFactory, DocumentEntry, DocumentView, DocumentWell, OPEN_FILE, SolutionService,
    StateRegistry, StatusMessage, register_docking_commands, register_document_editor, register_shell_commands,
};
use rustide_workspace::{
    HostLaunchOptions,
    fixtures::{SolutionFileFixture, SolutionFileOverrides},
};

/// Returns a service that has loaded the solution at `path`.
fn loaded_service(context: &mut TestAppContext, path: PathBuf) -> Entity<SolutionService> {
    let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
    let service = context.update(|app| app.new(|_| SolutionService::new(options)));
    let (signal, done) = async_channel::bounded::<()>(1);
    let subscription = context.update(|app| {
        app.observe(&service, move |service, app| {
            if service.read(app).tree().is_some() && !service.read(app).is_loading() {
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

/// Returns the vertical middle of tree row `index`, in the window, for the explorer at the window's top.
fn row_middle(index: u16) -> gpui::Pixels {
    let toolbar = 31.0;
    let search = 21.0;
    let gap = 2.0;
    px(toolbar + search + gap + f32::from(index).mul_add(19.0, 9.5))
}

#[test]
fn create_when_called_should_register_its_commands_once() {
    // Arrange
    let context = TestAppContext::single();
    let options = HostLaunchOptions::new(PathBuf::from("dotnet"), PathBuf::from("Rustide.Host.dll"));
    let service = context.update(|app| app.new(|_| SolutionService::new(options)));

    // Act
    let first = context.update(|app| SolutionExplorer::create(&service, app).map(|_| ()));
    let second = context.update(|app| SolutionExplorer::create(&service, app).map(|_| ()));

    // Assert
    assert_eq!(first, Ok(()));
    assert!(second.is_err());
    let collapse_all = context.read(|app| CommandDispatcher::command(app, CommandId::new("solution-explorer.collapse-all")));
    assert_eq!(collapse_all.map(|command| command.availability), Some(CommandAvailability::Available));
}

#[test]
fn render_when_rows_are_toggled_and_right_clicked_should_expand_collapse_and_open_menus() {
    // Arrange
    let mut context = TestAppContext::single();
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("Sample.slnx");
    fs::write(&path, "<Solution><Folder Name=\"/docs/\"><File Path=\"readme.md\" /></Folder><Folder Name=\"/src/\" /></Solution>")
        .expect("the solution file can be written");
    let service = loaded_service(&mut context, path);
    let explorer = context.update(|app| SolutionExplorer::create(&service, app)).expect("the commands are registered once");
    let (_root, window) = context.add_window_view(|_, _| ExplorerHost(explorer.clone()));
    window.run_until_parked();
    let description = |visual: &mut gpui::VisualTestContext| visual.update(|_, app| format!("{:?}", explorer.read(app)));

    // Act
    window.simulate_click(point(px(28.0), row_middle(1)), Modifiers::none());
    window.run_until_parked();
    let expanded = description(window);
    window.simulate_mouse_down(point(px(60.0), row_middle(2)), MouseButton::Right, Modifiers::none());
    window.run_until_parked();
    let with_menu = description(window);
    window.update(|_, app| {
        CommandDispatcher::run(CommandId::new("solution-explorer.copy-full-path"), &CommandArguments::default(), app);
        CommandDispatcher::run(CommandId::new("solution-explorer.collapse-all-descendants"), &CommandArguments::default(), app);
        CommandDispatcher::run(CommandId::new("solution-explorer.collapse-all"), &CommandArguments::default(), app);
        CommandDispatcher::run(CommandId::new("solution-explorer.properties"), &CommandArguments::default(), app);
    });
    window.run_until_parked();

    // Assert
    assert!(expanded.contains("depth: 2"), "explorer: {expanded}");
    assert!(with_menu.contains("context_menu: Some"), "explorer: {with_menu}");
    assert_eq!(window.update(|_, app| StatusMessage::text(app)).as_ref(), "Properties is not available in Rustide yet.");
    assert!(!description(window).contains("depth: 2"));
}

/// A window root that shows the explorer, as the main window's frame would.
struct ExplorerHost(Entity<SolutionExplorer>);

impl gpui::Render for ExplorerHost {
    fn render(&mut self, _window: &mut gpui::Window, _context: &mut gpui::Context<'_, Self>) -> impl gpui::IntoElement {
        use gpui::{ParentElement as _, Styled as _};
        gpui::div().size_full().child(self.0.clone())
    }
}

/// Returns the key of the visible row whose text is `text` in the Solution Explorer's state `state`.
fn row_key(state: &serde_json::Value, text: &str) -> Option<String> {
    state.get("rows")?.as_array()?.iter().find(|row| row.get("text").and_then(serde_json::Value::as_str) == Some(text))?.get("key")?.as_str().map(str::to_owned)
}

#[test]
fn run_when_node_commands_are_run_should_change_the_tree_and_its_state() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut solution_fixture = SolutionFileFixture::default();
    let solution_file = solution_fixture.create_with(SolutionFileOverrides {
        solution_folders: Override::Fixed(vec![("docs".to_owned(), vec!["readme.md".to_owned()]), ("tools".to_owned(), vec!["notes.md".to_owned()])]),
        ..SolutionFileOverrides::default()
    });
    let service = loaded_service(&mut context, solution_file.path().to_path_buf());
    let _explorer = context.update(|app| SolutionExplorer::create(&service, app)).expect("the commands are registered once");
    let read_state = |test_context: &TestAppContext| test_context.read(|app| StateRegistry::read(app, "solution-explorer.tree")).unwrap_or_default();
    let run = |test_context: &TestAppContext, id: &'static str, node: &str| {
        test_context.update(|app| CommandDispatcher::run(CommandId::new(id), &CommandArguments::default().with("node", node), app))
    };
    let docs = row_key(&read_state(&context), "docs").unwrap_or_default();

    // Act
    let expanded = run(&context, "solution-explorer.expand-node", &docs);
    let after_expand = read_state(&context);
    let readme = row_key(&after_expand, "readme.md").unwrap_or_default();
    let collapsed = run(&context, "solution-explorer.collapse-node", &docs);
    let after_collapse = read_state(&context);
    let selected = run(&context, "solution-explorer.select-node", &readme);
    let after_select = read_state(&context);
    let leaf_expanded = run(&context, "solution-explorer.expand-node", &readme);
    let unknown = run(&context, "solution-explorer.select-node", "no/such/node");

    // Assert
    assert_eq!(expanded, CommandOutcome::Completed);
    assert_ne!(readme, "");
    assert_eq!(collapsed, CommandOutcome::Completed);
    assert_eq!(row_key(&after_collapse, "readme.md"), None);
    assert_eq!(selected, CommandOutcome::Completed);
    assert_eq!(after_select.get("selectedNode").and_then(serde_json::Value::as_str), Some(readme.as_str()));
    assert!(
        after_select
            .get("contextMenu")
            .and_then(serde_json::Value::as_array)
            .is_some_and(|rows| rows.iter().any(|row| row.get("command") == Some(&serde_json::json!("solution-explorer.copy-full-path"))))
    );
    assert!(matches!(leaf_expanded, CommandOutcome::Failed { .. }));
    assert!(matches!(unknown, CommandOutcome::Failed { message } if message.contains("no/such/node")));
}

#[test]
fn state_when_no_solution_is_open_should_have_no_rows() {
    // Arrange
    let context = TestAppContext::single();
    let options = HostLaunchOptions::new(PathBuf::from("dotnet"), PathBuf::from("Rustide.Host.dll"));
    let service = context.update(|app| app.new(|_| SolutionService::new(options)));
    let _explorer = context.update(|app| SolutionExplorer::create(&service, app)).expect("the commands are registered once");

    // Act
    let state = context.read(|app| StateRegistry::read(app, "solution-explorer.tree"));
    let selected =
        context.update(|app| CommandDispatcher::run(CommandId::new("solution-explorer.select-node"), &CommandArguments::default().with("node", "any"), app));

    // Assert
    let state = state.unwrap_or_default();
    assert_eq!(state.get("rows"), Some(&serde_json::json!([])), "state: {state}");
    assert_eq!(state.get("selectedNode"), Some(&serde_json::Value::Null), "state: {state}");
    assert_eq!(state.get("contextMenu"), Some(&serde_json::Value::Null), "state: {state}");
    assert_eq!(state.get("isContextMenuOpen"), Some(&serde_json::json!(false)), "state: {state}");
    assert!(matches!(selected, CommandOutcome::Failed { .. }));
}

/// Covers NOTDONE-003 and NOTDONE-006: the toolbar is on screen, and listed, before any solution is open.
#[test]
fn state_when_no_solution_is_open_should_still_list_the_toolbar_buttons_with_whether_each_is_implemented() {
    // Arrange
    let context = TestAppContext::single();
    let options = HostLaunchOptions::new(PathBuf::from("dotnet"), PathBuf::from("Rustide.Host.dll"));
    let service = context.update(|app| app.new(|_| SolutionService::new(options)));
    let _explorer = context.update(|app| SolutionExplorer::create(&service, app)).expect("the commands are registered once");

    // Act
    let state = context.read(|app| StateRegistry::read(app, "solution-explorer.tree")).unwrap_or_default();

    // Assert
    let buttons: Vec<serde_json::Value> = state
        .get("toolbar")
        .and_then(serde_json::Value::as_array)
        .map_or_else(Vec::new, |entries| entries.iter().filter(|entry| entry.get("command").is_some()).cloned().collect());
    let marks: Vec<(&str, Option<&str>, Option<bool>)> = buttons
        .iter()
        .map(|button| {
            (
                button.get("command").and_then(serde_json::Value::as_str).unwrap_or_default(),
                button.get("tooltip").and_then(serde_json::Value::as_str),
                button.get("isImplemented").and_then(serde_json::Value::as_bool),
            )
        })
        .collect();
    assert_eq!(
        marks,
        [
            ("solution-explorer.switch-views", Some("Switch between the solution and the other available views"), Some(false)),
            ("solution-explorer.pending-changes-filter", Some("Pending Changes Filter (Ctrl+[, P)"), Some(false)),
            ("solution-explorer.sync-with-active-document", Some("Sync with Active Document (Ctrl+[, S)"), Some(false)),
            ("solution-explorer.collapse-all", Some("Collapse All"), Some(true)),
            ("solution-explorer.show-all-files", Some("Show All Files"), Some(false)),
            ("solution-explorer.file-nesting", Some("File nesting: on. Settings: Default"), Some(false)),
            ("solution-explorer.properties", Some("Properties (Alt+Enter)"), Some(false)),
            ("solution-explorer.preview-selected-items", Some("Preview Selected Items"), Some(false)),
        ],
        "state: {state}"
    );
}

/// Paths that the stand-in for File > Open > File... was asked to open.
type OpenedPaths = Rc<RefCell<Vec<String>>>;

/// Registers a stand-in for `file.open-file` that records the paths it is given, as the document well would open them.
fn record_open_file(context: &TestAppContext) -> Result<OpenedPaths, rustide_commands::CommandError> {
    let opened: OpenedPaths = Rc::default();
    let recorded = Rc::clone(&opened);
    let handler: CommandHandler = Rc::new(move |arguments, _| {
        recorded.borrow_mut().push(arguments.get("path").unwrap_or_default().to_owned());
        Ok(())
    });
    let parameters: &'static [CommandParameter] = &[CommandParameter { name: "path", description: "The file.", kind: ParameterKind::Path, is_required: false }];
    context.update(|app| CommandDispatcher::register(app, Command::new(OPEN_FILE, "File...").with_parameters(parameters), Some(handler)))?;
    Ok(opened)
}

#[test]
fn open_when_a_file_is_double_clicked_or_entered_should_open_it_and_refuse_other_nodes() {
    // Arrange
    let mut context = TestAppContext::single();
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("Sample.slnx");
    fs::write(&path, "<Solution><Folder Name=\"/docs/\"><File Path=\"readme.md\" /></Folder></Solution>").expect("the solution file can be written");
    let service = loaded_service(&mut context, path);
    let explorer = context.update(|app| SolutionExplorer::create(&service, app)).expect("the commands are registered once");
    let unknown_editor = context.update(|app| CommandDispatcher::run(CommandId::new("solution-explorer.open"), &CommandArguments::default(), app));
    let opened = record_open_file(&context).expect("the stand-in is the only open-file command");
    let (_root, window) = context.add_window_view(|_, _| ExplorerHost(explorer.clone()));
    window.run_until_parked();
    window.simulate_click(point(px(28.0), row_middle(1)), Modifiers::none());
    window.run_until_parked();
    let docs_folder = window.update(|_, app| CommandDispatcher::run(CommandId::new("solution-explorer.open"), &CommandArguments::default(), app));
    let readme_row = point(px(80.0), row_middle(2));

    // Act
    window.simulate_event(MouseDownEvent { button: MouseButton::Left, position: readme_row, modifiers: Modifiers::none(), click_count: 2, first_mouse: false });
    window.simulate_event(MouseUpEvent { button: MouseButton::Left, position: readme_row, modifiers: Modifiers::none(), click_count: 2 });
    window.run_until_parked();
    window.simulate_keystrokes("enter");
    window.run_until_parked();

    // Assert
    assert!(matches!(unknown_editor, CommandOutcome::Failed { .. }), "nothing is selected yet: {unknown_editor:?}");
    assert!(matches!(&docs_folder, CommandOutcome::Failed { message } if message.contains("not a file")), "{docs_folder:?}");
    let expected = folder.path().join("readme.md").to_string_lossy().into_owned();
    assert_eq!(*opened.borrow(), vec![expected.clone(), expected], "a double click and Enter each open the file");
}

/// Covers NOTDONE-001, NOTDONE-002 and NOTDONE-006.
#[test]
fn state_when_the_solution_node_is_selected_should_mark_its_not_implemented_context_menu_rows() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut solution_fixture = SolutionFileFixture::default();
    let solution_file = solution_fixture.create_with(SolutionFileOverrides {
        solution_folders: Override::Fixed(vec![("docs".to_owned(), vec!["readme.md".to_owned()])]),
        ..SolutionFileOverrides::default()
    });
    let service = loaded_service(&mut context, solution_file.path().to_path_buf());
    let _explorer = context.update(|app| SolutionExplorer::create(&service, app)).expect("the commands are registered once");
    let before = context.read(|app| StateRegistry::read(app, "solution-explorer.tree")).unwrap_or_default();
    let solution_key = before
        .get("rows")
        .and_then(serde_json::Value::as_array)
        .and_then(|rows| rows.iter().find(|row| row.get("kind") == Some(&serde_json::json!("Solution"))))
        .and_then(|row| row.get("key"))
        .and_then(serde_json::Value::as_str)
        .map_or_else(String::new, str::to_owned);
    let selected = context.update(|app| {
        CommandDispatcher::run(CommandId::new("solution-explorer.select-node"), &CommandArguments::default().with("node", solution_key.as_str()), app)
    });

    // Act
    let state = context.read(|app| StateRegistry::read(app, "solution-explorer.tree")).unwrap_or_default();

    // Assert
    assert_eq!(selected, CommandOutcome::Completed, "state before: {before}");
    let menu = state.get("contextMenu").and_then(serde_json::Value::as_array).cloned().unwrap_or_default();
    let mark =
        |key: &str, value: &str| menu.iter().find(|row| row.get(key) == Some(&serde_json::json!(value))).and_then(|row| row.get("isImplemented")).cloned();
    assert_eq!(mark("command", "solution-explorer.build-solution"), Some(serde_json::json!(false)), "Build Solution does nothing yet: {state}");
    assert_eq!(mark("command", "solution-explorer.batch-build"), Some(serde_json::json!(false)), "menu: {state}");
    assert_eq!(mark("command", "solution-explorer.copy-full-path"), Some(serde_json::json!(true)), "menu: {state}");
    assert_eq!(mark("command", "solution-explorer.collapse-all-descendants"), Some(serde_json::json!(true)), "implemented, even when dimmed: {state}");
    assert_eq!(mark("label", "Add"), Some(serde_json::json!(false)), "a submenu with no command rows offers nothing that works: {state}");
}

/// Covers NOTDONE-003 and NOTDONE-006.
#[test]
fn state_when_a_solution_is_open_should_list_the_toolbar_buttons_with_whether_each_is_implemented() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut solution_fixture = SolutionFileFixture::default();
    let solution_file = solution_fixture.create();
    let service = loaded_service(&mut context, solution_file.path().to_path_buf());
    let _explorer = context.update(|app| SolutionExplorer::create(&service, app)).expect("the commands are registered once");

    // Act
    let state = context.read(|app| StateRegistry::read(app, "solution-explorer.tree")).unwrap_or_default();

    // Assert
    let buttons: Vec<serde_json::Value> = state
        .get("toolbar")
        .and_then(serde_json::Value::as_array)
        .map_or_else(Vec::new, |entries| entries.iter().filter(|entry| entry.get("command").is_some()).cloned().collect());
    let commands: Vec<&str> = buttons.iter().filter_map(|button| button.get("command").and_then(serde_json::Value::as_str)).collect();
    assert_eq!(
        commands,
        [
            "solution-explorer.switch-views",
            "solution-explorer.pending-changes-filter",
            "solution-explorer.sync-with-active-document",
            "solution-explorer.collapse-all",
            "solution-explorer.show-all-files",
            "solution-explorer.file-nesting",
            "solution-explorer.properties",
            "solution-explorer.preview-selected-items",
        ],
        "the buttons in the order they are drawn: {state}"
    );
    let button_for = |command: &str| buttons.iter().find(|button| button.get("command") == Some(&serde_json::json!(command))).cloned().unwrap_or_default();
    let collapse_all = button_for("solution-explorer.collapse-all");
    assert_eq!(collapse_all.get("tooltip"), Some(&serde_json::json!("Collapse All")), "button: {collapse_all}");
    assert_eq!(collapse_all.get("isImplemented"), Some(&serde_json::json!(true)), "button: {collapse_all}");
    let properties = button_for("solution-explorer.properties");
    assert_eq!(properties.get("tooltip"), Some(&serde_json::json!("Properties (Alt+Enter)")), "button: {properties}");
    assert_eq!(properties.get("isImplemented"), Some(&serde_json::json!(false)), "button: {properties}");
    let not_implemented = buttons.iter().filter(|button| button.get("isImplemented") == Some(&serde_json::json!(false))).count();
    assert_eq!(not_implemented, buttons.len().saturating_sub(1), "every button but Collapse All runs a command that does nothing yet: {state}");
}

/// A document view for any file, with nothing in it.
struct BlankDocumentView {
    /// The document's file.
    path: PathBuf,
    /// Its focus handle.
    focus_handle: gpui::FocusHandle,
}

impl gpui::Focusable for BlankDocumentView {
    fn focus_handle(&self, _app: &gpui::App) -> gpui::FocusHandle {
        self.focus_handle.clone()
    }
}

impl gpui::Render for BlankDocumentView {
    fn render(&mut self, _window: &mut gpui::Window, _context: &mut gpui::Context<'_, Self>) -> impl gpui::IntoElement {
        gpui::div()
    }
}

impl DocumentView for BlankDocumentView {
    fn title(&self) -> gpui::SharedString {
        self.path.file_name().map_or_else(String::new, |name| name.to_string_lossy().into_owned()).into()
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn is_dirty(&self) -> bool {
        false
    }

    fn save(&mut self, _context: &mut gpui::Context<'_, Self>) -> gpui::Task<Result<(), String>> {
        gpui::Task::ready(Ok(()))
    }

    fn state(&self, _app: &gpui::App) -> serde_json::Value {
        serde_json::Value::Null
    }
}

/// Covers NAVHIST-024: opening a file from the Solution Explorer records the explorer, with the file's node
/// selected, and then the file.
#[test]
fn open_when_a_file_is_opened_from_the_explorer_should_record_the_explorer_with_its_selected_node_then_the_file() {
    // Arrange
    let mut context = TestAppContext::single();
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("Sample.slnx");
    fs::write(&path, "<Solution><Folder Name=\"/docs/\"><File Path=\"readme.md\" /></Folder></Solution>").expect("the solution file can be written");
    let service = loaded_service(&mut context, path);
    let explorer = context
        .update(|app| {
            app.set_global(StatusMessage::default());
            let documents = app.new(|_| DocumentWell::new());
            let docking = app.new(|_| DockingService::new(0.25));
            register_shell_commands(app, &service, &documents)?;
            register_docking_commands(app, &docking)?;
            register_document_editor(
                app,
                DocumentEditorFactory {
                    id: "blank",
                    can_open: |_| true,
                    open: Rc::new(|file, open_app| {
                        let view = open_app.new(|view_context| BlankDocumentView { path: file, focus_handle: view_context.focus_handle() });
                        DocumentEntry::new(&view, open_app)
                    }),
                },
            );
            let explorer = SolutionExplorer::create(&service, app)?;
            SolutionExplorer::register_tool_window(&explorer, &docking, app)?;
            Ok::<_, rustide_commands::CommandError>(explorer)
        })
        .expect("the shell and the explorer register their commands once");
    let (_root, window) = context.add_window_view(|_, _| ExplorerHost(explorer.clone()));
    window.run_until_parked();
    window.simulate_click(point(px(28.0), row_middle(1)), Modifiers::none());
    window.run_until_parked();
    window.simulate_click(point(px(80.0), row_middle(2)), Modifiers::none());
    window.run_until_parked();
    let readme_key = window.update(|_, app| StateRegistry::read(app, "solution-explorer.tree")).and_then(|state| row_key(&state, "readme.md"));

    // Act
    let outcome = window.update(|_, app| CommandDispatcher::run(CommandId::new("solution-explorer.open"), &CommandArguments::default(), app));
    window.run_until_parked();

    // Assert
    assert!(matches!(outcome, CommandOutcome::Completed), "{outcome:?}");
    let history = window.update(|_, app| StateRegistry::read(app, "shell.navigation-history")).unwrap_or_default();
    let rows = history.get("rows").and_then(serde_json::Value::as_array).cloned().unwrap_or_default();
    let kinds: Vec<Option<&str>> = rows.iter().map(|row| row.get("kind").and_then(serde_json::Value::as_str)).collect();
    assert_eq!(kinds, [Some("document"), Some("toolWindow")], "history: {history}");
    assert_eq!(rows.get(1).and_then(|row| row.get("selectedItem")).and_then(serde_json::Value::as_str), readme_key.as_deref(), "history: {history}");
    assert_eq!(rows.get(1).and_then(|row| row.get("text")), Some(&serde_json::json!("Solution Explorer")));
}
