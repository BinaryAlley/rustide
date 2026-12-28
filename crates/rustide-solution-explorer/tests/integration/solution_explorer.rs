//! Integration tests for [`SolutionExplorer`], drawn in a headless window with a loaded solution.

use std::{
    cell::{Cell, RefCell},
    fs, io,
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui::{AppContext as _, Entity, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, TestAppContext, point, px};
use rustide_commands::{Command, CommandArguments, CommandAvailability, CommandId, CommandOutcome, CommandParameter, ParameterKind};
use rustide_solution_explorer::{SOLUTION_EXPLORER_WINDOW, SolutionExplorer};
use rustide_testkit::Override;
use rustide_user_interface::{
    CommandDispatcher, CommandHandler, DockingService, DocumentEditorFactory, DocumentEntry, DocumentView, DocumentWell, OPEN_FILE, SelectedItems, Setting,
    SettingsRegistry, SolutionService, StatePart, StateRegistry, StatusMessage, register_docking_commands, register_document_editor, register_shell_commands,
};
use rustide_workspace::{
    HostLaunchOptions,
    fixtures::{FakeHostProgram, FakeSolutionLoad, SolutionFileFixture, SolutionFileOverrides},
};

/// Returns a service that has loaded the solution at `path` with a language host that cannot start.
fn loaded_service(context: &mut TestAppContext, path: PathBuf) -> Entity<SolutionService> {
    service_loaded_with(context, path, HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll")))
}

/// Returns a service that has loaded the solution at `path` with the language host `options` start.
fn service_loaded_with(context: &mut TestAppContext, path: PathBuf, options: HostLaunchOptions) -> Entity<SolutionService> {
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
            ("solution-explorer.pending-changes-filter", Some("Pending Changes Filter (Ctrl+[, P)"), Some(true)),
            ("solution-explorer.sync-with-active-document", Some("Sync with Active Document (Ctrl+[, S)"), Some(false)),
            ("solution-explorer.collapse-all", Some("Collapse All"), Some(true)),
            ("solution-explorer.show-all-files", Some("Show All Files"), Some(false)),
            ("solution-explorer.file-nesting", Some("File nesting: on. Settings: Default"), Some(false)),
            ("solution-explorer.properties", Some("Properties (Alt+Enter)"), Some(false)),
            ("solution-explorer.preview-selected-items", Some("Preview Selected Items"), Some(true)),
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

/// Covers NOTDONE-006 until FILEOP-078 and FILEOP-125 are built: nothing in the Solution Explorer renames or moves a file yet, and each command says so, so
/// an open document cannot be left with a path that its file does not have any more. Whoever builds them makes the open document go along.
#[test]
fn rename_and_move_when_chosen_should_say_that_they_are_not_implemented_and_leave_the_file() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut solution_fixture = SolutionFileFixture::default();
    let solution_file = solution_fixture.create();
    let service = loaded_service(&mut context, solution_file.path().to_path_buf());
    let _explorer = context.update(|app| SolutionExplorer::create(&service, app)).expect("the commands are registered once");

    for command in ["solution-explorer.rename", "solution-explorer.cut", "solution-explorer.paste"] {
        // Act
        let outcome = context.update(|app| CommandDispatcher::run(CommandId::new(command), &CommandArguments::default(), app));

        // Assert
        assert!(matches!(outcome, CommandOutcome::NotImplemented { .. }), "{command}: {outcome:?}");
        assert!(solution_file.path().is_file(), "{command}");
    }
}

/// Covers NOTDONE-001, NOTDONE-002 and NOTDONE-006, and SECTX-006 and BUILD-005 while no feature builds: the row of Build Solution is there with its shortcut.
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
    let build_solution = menu.iter().find(|row| row.get("command") == Some(&serde_json::json!("build.build-solution"))).cloned().unwrap_or_default();
    let shown = ["label", "shortcut", "isImplemented"].map(|key| build_solution.get(key).cloned().unwrap_or_default());
    assert_eq!(shown, [serde_json::json!("Build Solution"), serde_json::json!("F6"), serde_json::json!(false)], "nothing builds here: {state}");
    assert_eq!(mark("command", "packages.restore"), Some(serde_json::json!(false)), "nothing restores packages here: {state}");
    assert_eq!(mark("command", "solution-explorer.rebuild-solution"), Some(serde_json::json!(false)), "menu: {state}");
    assert_eq!(mark("command", "solution-explorer.batch-build"), Some(serde_json::json!(false)), "menu: {state}");
    assert_eq!(mark("command", "solution-explorer.copy-full-path"), Some(serde_json::json!(true)), "menu: {state}");
    assert_eq!(mark("command", "solution-explorer.collapse-all-descendants"), Some(serde_json::json!(true)), "implemented, even when dimmed: {state}");
    assert_eq!(mark("label", "Analyze and Code Cleanup"), Some(serde_json::json!(false)), "a submenu with no command rows offers nothing that works: {state}");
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
    assert_eq!(
        not_implemented,
        buttons.len().saturating_sub(3),
        "every button but Pending Changes Filter, Collapse All and Preview Selected Items runs a command that does nothing yet: {state}"
    );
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

/// Covers SETOOL-014 and DOCWELL-053: from the start a selected file shows in the preview tab, the next one takes its place and the focus stays in the tree.
/// Switched off, selecting shows nothing more; switched on again, the selected file shows. Opening it gives it an ordinary tab. Without previews at all,
/// selecting shows nothing.
#[test]
fn preview_selected_items_when_nobody_switched_it_off_should_show_each_selected_file() {
    for are_previews_allowed in [true, false] {
        // Arrange
        let mut context = TestAppContext::single();
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        let path = folder.path().join("Sample.slnx");
        fs::write(&path, "<Solution><Folder Name=\"/docs/\"><File Path=\"a.md\" /><File Path=\"b.md\" /></Folder></Solution>")
            .expect("the solution file can be written");
        let service = loaded_service(&mut context, path);
        let (explorer, documents) = context
            .update(|app| {
                app.set_global(StatusMessage::default());
                let documents = app.new(|_| DocumentWell::new());
                register_shell_commands(app, &service, &documents)?;
                let open = Rc::new(|file, open_app: &mut gpui::App| {
                    let view = open_app.new(|view_context| BlankDocumentView { path: file, focus_handle: view_context.focus_handle() });
                    DocumentEntry::new(&view, open_app)
                });
                register_document_editor(app, DocumentEditorFactory { id: "blank", can_open: |_| true, open });
                Ok::<_, rustide_commands::CommandError>((SolutionExplorer::create(&service, app)?, documents))
            })
            .expect("the shell and the explorer register their commands once");
        let allowed = Setting { name: "document-well.open-new-files-as-preview", default: true, description: "Whether previews open." };
        context.update(|app| SettingsRegistry::set(app, &allowed, are_previews_allowed));
        let (_root, window) = context.add_window_view(|_, _| ExplorerHost(explorer.clone()));
        window.run_until_parked();
        let shown = |shown_window: &mut gpui::VisualTestContext| {
            shown_window.run_until_parked();
            shown_window.update(|_, app| {
                let well = documents.read(app);
                let name = |entry: &&DocumentEntry| entry.path().file_name().map_or_default(|name| name.to_string_lossy().into_owned());
                well.documents().iter().map(|entry| (name(entry), well.is_preview(entry.path()))).collect::<Vec<_>>()
            })
        };
        let switch = |switched_window: &mut gpui::VisualTestContext| {
            switched_window
                .update(|_, app| CommandDispatcher::run(CommandId::new("solution-explorer.preview-selected-items"), &CommandArguments::default(), app))
        };
        window.simulate_click(point(px(28.0), row_middle(1)), Modifiers::none());

        // Act
        window.simulate_click(point(px(80.0), row_middle(2)), Modifiers::none());
        let from_the_start = shown(window);
        let switched_off = switch(window);
        window.simulate_keystrokes("down");
        let while_off = shown(window);
        let switched_on = switch(window);
        let at_once = shown(window);
        window.simulate_keystrokes("up");
        let after_up = shown(window);
        window.simulate_keystrokes("enter");
        let after_enter = shown(window);

        // Assert
        let tab = |name: &str, is_preview: bool| if are_previews_allowed { vec![(name.to_owned(), is_preview)] } else { Vec::new() };
        assert_eq!((switched_off, switched_on), (CommandOutcome::Completed, CommandOutcome::Completed));
        assert_eq!(from_the_start, tab("a.md", true), "allowed: {are_previews_allowed}");
        assert_eq!(while_off, tab("a.md", true), "allowed: {are_previews_allowed}");
        assert_eq!(at_once, tab("b.md", true), "allowed: {are_previews_allowed}");
        assert_eq!(after_up, tab("a.md", true), "allowed: {are_previews_allowed}");
        assert_eq!(after_enter, [("a.md".to_owned(), false)], "allowed: {are_previews_allowed}");
        let state = window.update(|_, app| StateRegistry::read(app, "solution-explorer.tree")).unwrap_or_default();
        let toolbar = state["toolbar"].as_array().cloned().unwrap_or_default();
        let button = toolbar.iter().find(|button| button["command"] == "solution-explorer.preview-selected-items").cloned().unwrap_or_default();
        assert_eq!(button["isChecked"], serde_json::json!(true), "{button}");
    }
}

/// Files of a solution on disk, by the names the test gives them: a solution folder with a file and a project in it, two
/// projects that share a linked file, and a file outside the solution.
struct SavedFiles {
    /// The folder that holds them; removed when the value is dropped.
    folder: tempfile::TempDir,
    /// The language host that says which files the projects hold.
    host: FakeHostProgram,
}

/// The files of [`SavedFiles`], relative to its folder. Only the last one does not belong to the solution.
const SAVED_FILES: [&str; 9] =
    ["Sample.slnx", "readme.md", "App/App.csproj", "App/notes.txt", "App/Models/order.txt", "Lib/Lib.csproj", "Lib/tool.txt", "shared.txt", "outside.txt"];

/// Writes the solution file of a [`SavedFiles`] and the language host that loads it. The other files need not exist.
fn saved_files() -> io::Result<SavedFiles> {
    let folder = tempfile::tempdir()?;
    let text = "<Solution><Folder Name=\"/docs/\"><File Path=\"readme.md\" /><Project Path=\"Lib/Lib.csproj\" /></Folder><Project Path=\"App/App.csproj\" /></Solution>";
    fs::write(folder.path().join("Sample.slnx"), text)?;
    let path = |relative: &str| relative.split('/').fold(folder.path().to_path_buf(), |joined, part| joined.join(part));
    let (app, lib, shared) = (path("App/App.csproj"), path("Lib/Lib.csproj"), path("shared.txt"));
    let host = FakeHostProgram::reporting(&[
        (&app, vec![&path("App/notes.txt"), &path("App/Models/order.txt"), &shared]),
        (&lib, vec![&path("Lib/tool.txt"), &shared]),
    ])?;
    Ok(SavedFiles { folder, host })
}

/// Covers FILECMD-022 and FILECMD-025: the selected node tells the shell its name and which files saving it saves: a file
/// itself, a project its own file and its files, the solution everything in it, and any other node nothing.
#[test]
fn register_tool_window_when_a_node_is_selected_should_say_which_files_saving_it_saves() {
    // Arrange
    let mut context = TestAppContext::single();
    let files = saved_files().expect("the solution and its host can be written");
    let service = service_loaded_with(&mut context, files.folder.path().join("Sample.slnx"), files.host.launch_options());
    let docking = context.update(|app| app.new(|_| DockingService::new(0.25)));
    context
        .update(|app| {
            let explorer = SolutionExplorer::create(&service, app)?;
            SolutionExplorer::register_tool_window(&explorer, &docking, app)
        })
        .expect("the explorer registers its commands once");
    let saving = context.read(|app| docking.read(app).tool_window(SOLUTION_EXPLORER_WINDOW).and_then(|window| window.saving.clone()));
    let saving = saving.expect("the Solution Explorer says what saving its selection saves");
    let saved = |test_context: &TestAppContext| -> Vec<&str> {
        let is_saved = |relative: &&str| {
            let path = relative.split('/').fold(files.folder.path().to_path_buf(), |joined, part| joined.join(part));
            test_context.read(|app| (saving.saves_file)(&path, app))
        };
        SAVED_FILES.into_iter().filter(is_saved).collect()
    };
    let nothing_selected = (context.read(|app| (saving.selected_items)(app)), saved(&context));
    let cases = [
        ("a file of a project", vec!["App", "notes.txt"], vec!["App/notes.txt"]),
        ("a file of a solution folder", vec!["docs", "readme.md"], vec!["readme.md"]),
        ("a file linked into two projects", vec!["App", "shared.txt"], vec!["shared.txt"]),
        ("a project", vec!["App"], vec!["App/App.csproj", "App/notes.txt", "App/Models/order.txt", "shared.txt"]),
        ("a project in a solution folder", vec!["docs", "Lib"], vec!["Lib/Lib.csproj", "Lib/tool.txt", "shared.txt"]),
        ("the solution", vec!["Solution "], SAVED_FILES.into_iter().filter(|file| *file != "outside.txt").collect()),
        ("a solution folder", vec!["docs"], Vec::new()),
        ("a folder of a project", vec!["App", "Models"], Vec::new()),
        ("the dependencies of a project", vec!["App", "Dependencies"], Vec::new()),
    ];

    for (case, rows, expected) in cases {
        // Act
        let selected_text = select_row(&context, &rows);

        // Assert
        let name = match context.read(|app| (saving.selected_items)(app)) {
            SelectedItems::One { name } => Some(name.to_string()),
            SelectedItems::Nothing | SelectedItems::Several => None,
        };
        assert!(name.is_some(), "case: {case}: one node is selected: {selected_text:?}");
        if case.starts_with("a file") {
            assert_eq!(name, selected_text, "case: {case}: the name the File menu shows");
        }
        assert_eq!(saved(&context), expected, "case: {case}");
    }
    assert_eq!(nothing_selected, (SelectedItems::Nothing, Vec::new()));
}

/// Selects the last of `rows`, the starts of the texts of a row of the tree, a row in it, and so on, collapsing every
/// other row first. Returns the text of the row selected, or `None` when there is no such row.
fn select_row(context: &TestAppContext, rows: &[&str]) -> Option<String> {
    let run = |id: &'static str, arguments: &CommandArguments| context.update(|app| CommandDispatcher::run(CommandId::new(id), arguments, app));
    run("solution-explorer.collapse-all", &CommandArguments::default());
    let mut selected = None;
    for start in rows {
        let tree = context.read(|app| StateRegistry::read(app, "solution-explorer.tree")).unwrap_or_default();
        let shown =
            tree.get("rows")?.as_array()?.iter().find(|row| row.get("text").and_then(serde_json::Value::as_str).is_some_and(|text| text.starts_with(start)))?;
        let key = shown.get("key")?.as_str()?.to_owned();
        let node = CommandArguments::default().with("node", key);
        run("solution-explorer.expand-node", &node);
        if run("solution-explorer.select-node", &node) != CommandOutcome::Completed {
            return None;
        }
        selected = shown.get("text")?.as_str().map(str::to_owned);
    }
    selected
}

/// Covers FILECMD-025: the command is named after a file, changed or not, and after the file of a project or the solution, but
/// not after a node that is never saved, such as a folder.
#[test]
fn register_tool_window_when_a_node_is_selected_should_name_save_after_what_gets_written() {
    // Arrange
    let mut context = TestAppContext::single();
    let files = saved_files().expect("the solution and its host can be written");
    let service = service_loaded_with(&mut context, files.folder.path().join("Sample.slnx"), files.host.launch_options());
    context
        .update(|app| {
            let documents = app.new(|_| DocumentWell::new());
            let docking = app.new(|_| DockingService::new(0.25));
            register_shell_commands(app, &service, &documents)?;
            register_docking_commands(app, &docking)?;
            let explorer = SolutionExplorer::create(&service, app)?;
            SolutionExplorer::register_tool_window(&explorer, &docking, app)
        })
        .expect("the shell and the explorer register their commands once");
    context.update(|app| CommandDispatcher::run(CommandId::new("view.solution-explorer"), &CommandArguments::default(), app));
    let cases = [
        ("a closed file", vec!["App", "notes.txt"], "Save notes.txt"),
        ("a project", vec!["App"], "Save App.csproj"),
        ("the solution", vec!["Solution "], "Save Sample.slnx"),
        ("a solution folder", vec!["docs"], "Save Selected Items"),
        ("a folder of a project", vec!["App", "Models"], "Save Selected Items"),
        ("the dependencies of a project", vec!["App", "Dependencies"], "Save Selected Items"),
    ];

    for (case, rows, expected) in cases {
        select_row(&context, &rows);

        // Act
        let label = context.read(|app| CommandDispatcher::label(app, CommandId::new("file.save")));

        // Assert
        assert_eq!(label.as_ref(), expected, "case: {case}");
        assert!(!context.read(|app| CommandDispatcher::is_enabled(app, CommandId::new("file.save"))), "case: {case}: nothing is changed");
    }
}

/// Returns a service that follows `load`, whose solution file was read, and the tree of that is finished.
fn service_following(context: &mut TestAppContext, load: &FakeSolutionLoad) -> Entity<SolutionService> {
    let options = HostLaunchOptions::new(PathBuf::from("dotnet"), PathBuf::from("Rustide.Host.dll"));
    let service = context.update(|app| app.new(|_| SolutionService::new(options)));
    service.update(context, |service, service_context| service.open_load(load.load(), service_context));
    load.read_solution();
    context.run_until_parked();
    service
}

/// Runs the UI thread until it has handed work to the background, or has nothing left to do, and returns whether it has. The
/// background work does not run.
fn run_ui_thread(context: &TestAppContext) -> bool {
    let is_background_waiting = || context.dispatcher.scheduler().pending_task_counts().1 > 0;
    while !is_background_waiting() && context.executor().tick() {}
    is_background_waiting()
}

/// Returns the Solution Explorer's state, with as many rows as one answer may hold.
fn tree_state(context: &TestAppContext) -> serde_json::Value {
    let part = StatePart::new(None, Some(StatePart::MAXIMUM_COUNT));
    context.read(|app| StateRegistry::read_part(app, "solution-explorer.tree", part)).unwrap_or_default()
}

/// Returns the value of `field` for the row whose text is `text` in the Solution Explorer's state `state`, or `None` when there
/// is no such row.
fn row_field<'state>(state: &'state serde_json::Value, text: &str, field: &str) -> Option<&'state serde_json::Value> {
    state.get("rows")?.as_array()?.iter().find(|row| row.get("text").and_then(serde_json::Value::as_str) == Some(text))?.get(field)
}

/// Runs the Solution Explorer command `id` on the visible row whose text is `text`.
fn run_on_row(context: &TestAppContext, id: &'static str, text: &str) -> CommandOutcome {
    let key = row_key(&tree_state(context), text).unwrap_or_default();
    context.update(|app| CommandDispatcher::run(CommandId::new(id), &CommandArguments::default().with("node", key), app))
}

#[test]
fn show_tree_when_projects_load_one_after_another_should_keep_the_expanded_nodes_and_the_selection() {
    // Arrange
    let mut context = TestAppContext::single();
    let load = FakeSolutionLoad::new("Sample", 5);
    let service = service_following(&mut context, &load);
    let _explorer = context.update(|app| SolutionExplorer::create(&service, app)).expect("the commands are registered once");
    let expanded = run_on_row(&context, "solution-explorer.expand-node", "docs");
    let selected = run_on_row(&context, "solution-explorer.select-node", "Project003");
    let project_key = tree_state(&context).get("selectedNode").cloned();
    let mut states = Vec::new();

    // Act
    for index in 0..4 {
        load.evaluate_project(index);
        run_ui_thread(&context);
        states.push((format!("while the tree with project {index} is built"), tree_state(&context)));
        context.run_until_parked();
        states.push((format!("once project {index} is loaded"), tree_state(&context)));
    }

    // Assert
    assert_eq!((expanded, selected), (CommandOutcome::Completed, CommandOutcome::Completed));
    assert!(project_key.as_ref().is_some_and(serde_json::Value::is_string), "a project still loading can be selected: {project_key:?}");
    for (case, state) in &states {
        assert_eq!(state.get("selectedNode"), project_key.as_ref(), "{case}: {state}");
        assert_eq!(row_field(state, "Project003", "isSelected"), Some(&serde_json::json!(true)), "{case}: {state}");
        assert_eq!(row_field(state, "docs", "expansion"), Some(&serde_json::json!("expanded")), "{case}: {state}");
        assert!(row_field(state, "readme.md", "key").is_some(), "{case}: {state}");
    }
    let last = states.last().map_or_default(|(_, state)| state.clone());
    assert_eq!(row_field(&last, "Project003", "expansion"), Some(&serde_json::json!("collapsed")), "the selected project has contents now: {last}");
}

#[test]
fn show_tree_when_later_projects_load_should_keep_a_file_selected_in_an_expanded_project() {
    // Arrange
    let mut context = TestAppContext::single();
    let load = FakeSolutionLoad::new("Sample", 5);
    let service = service_following(&mut context, &load);
    let _explorer = context.update(|app| SolutionExplorer::create(&service, app)).expect("the commands are registered once");
    load.evaluate_project(2);
    context.run_until_parked();
    let expanded = run_on_row(&context, "solution-explorer.expand-node", "Project002");
    load.evaluate_project(0);
    run_ui_thread(&context);
    let selected = run_on_row(&context, "solution-explorer.select-node", "Program.cs");
    let file_key = tree_state(&context).get("selectedNode").cloned();

    // Act
    context.run_until_parked();
    let after_one = tree_state(&context);
    for index in [4, 1, 3] {
        load.evaluate_project(index);
    }
    load.finish();
    context.run_until_parked();
    let after_all = tree_state(&context);

    // Assert
    assert_eq!((expanded, selected), (CommandOutcome::Completed, CommandOutcome::Completed), "commands work on the tree shown while the next one is built");
    assert!(file_key.as_ref().and_then(serde_json::Value::as_str).is_some_and(|key| key.contains("Project002")), "selected: {file_key:?}");
    for state in [&after_one, &after_all] {
        assert_eq!(state.get("selectedNode"), file_key.as_ref(), "state: {state}");
        assert_eq!(row_field(state, "Program.cs", "isSelected"), Some(&serde_json::json!(true)), "state: {state}");
        assert_eq!(row_field(state, "Project002", "expansion"), Some(&serde_json::json!("expanded")), "state: {state}");
    }
}

#[test]
fn show_tree_when_many_projects_load_at_once_should_refresh_far_fewer_times_than_projects() {
    // Arrange
    const PROJECT_COUNT: usize = 200;
    let mut context = TestAppContext::single();
    let load = FakeSolutionLoad::new("Sample", PROJECT_COUNT);
    let service = service_following(&mut context, &load);
    let explorer = context.update(|app| SolutionExplorer::create(&service, app)).expect("the commands are registered once");
    let refreshes = Rc::new(Cell::new(0));
    let counted = Rc::clone(&refreshes);
    let _subscription = context.update(|app| app.observe(&explorer, move |_, _| counted.set(counted.get() + 1)));
    (0..PROJECT_COUNT).for_each(|index| load.evaluate_project(index));
    load.finish();

    // Act
    context.run_until_parked();

    // Assert
    let state = tree_state(&context);
    let rows = state.get("rows").and_then(serde_json::Value::as_array).cloned().unwrap_or_default();
    let loaded = rows.iter().filter(|row| row.get("expansion") == Some(&serde_json::json!("collapsed"))).count();
    assert_eq!(loaded, PROJECT_COUNT + 1, "every project and the solution folder has contents");
    assert!(refreshes.get() > 0, "the explorer shows the loaded projects");
    assert!(refreshes.get() * 10 < PROJECT_COUNT, "{} refreshes for {PROJECT_COUNT} projects", refreshes.get());
}

/// Save Selected Items saves the files of the selected project, so it must learn them when that project loads and keep
/// them when others do.
#[test]
fn register_tool_window_when_projects_load_one_after_another_should_save_the_files_the_selected_project_has_by_then() {
    // Arrange
    let mut context = TestAppContext::single();
    let load = FakeSolutionLoad::new("Sample", 4);
    let service = service_following(&mut context, &load);
    let docking = context.update(|app| app.new(|_| DockingService::new(0.25)));
    context
        .update(|app| {
            let explorer = SolutionExplorer::create(&service, app)?;
            SolutionExplorer::register_tool_window(&explorer, &docking, app)
        })
        .expect("the explorer registers its commands once");
    let saving = context.read(|app| docking.read(app).tool_window(SOLUTION_EXPLORER_WINDOW).and_then(|window| window.saving.clone()));
    let saving = saving.expect("the Solution Explorer says what saving its selection saves");
    let selected = run_on_row(&context, "solution-explorer.select-node", "Project002");
    let saves = |path: &Path| context.read(|app| (saving.saves_file)(path, app));
    let mut answers = Vec::new();

    // Act
    for index in [0, 3, 2, 1] {
        load.evaluate_project(index);
        context.run_until_parked();
        answers.push((index, saves(&load.project_path(2)), saves(&load.project_file(2)), saves(&load.project_file(0))));
    }

    // Assert
    assert_eq!(selected, CommandOutcome::Completed);
    assert_eq!(
        answers,
        [(0, true, false, false), (3, true, false, false), (2, true, true, false), (1, true, true, false)],
        "after each project: the project file, the project's own file, and a file of another project"
    );
}

#[test]
fn show_tree_when_another_solution_is_opened_while_a_tree_is_built_should_show_only_the_new_solution() {
    // Arrange
    let mut context = TestAppContext::single();
    let load = FakeSolutionLoad::new("Sample", 3);
    let next_load = FakeSolutionLoad::new("Other", 1);
    let service = service_following(&mut context, &load);
    let _explorer = context.update(|app| SolutionExplorer::create(&service, app)).expect("the commands are registered once");
    let selected = run_on_row(&context, "solution-explorer.select-node", "Project002");
    load.evaluate_project(0);
    let was_building = run_ui_thread(&context);

    // Act
    service.update(&mut context, |service, service_context| service.open_load(next_load.load(), service_context));
    let while_opening = tree_state(&context);
    next_load.read_solution();
    context.run_until_parked();

    // Assert
    assert_eq!(selected, CommandOutcome::Completed);
    assert!(was_building, "evaluating a project starts a build in the background");
    assert_eq!(while_opening.get("rows"), Some(&serde_json::json!([])), "state: {while_opening}");
    let state = tree_state(&context);
    let rows = state.get("rows").and_then(serde_json::Value::as_array).cloned().unwrap_or_default();
    let texts: Vec<&str> = rows.iter().filter_map(|row| row.get("text").and_then(serde_json::Value::as_str)).collect();
    assert_eq!(texts, ["Solution 'Other' (1 of 1 projects)", "docs", "Project000"]);
    assert_eq!(state.get("selectedNode"), Some(&serde_json::Value::Null), "state: {state}");
}

/// Covers SECTX-001 and CTXMENU-010: Shift+F10 and the menu key open the context menu of the selected node, directly below its row.
#[test]
fn context_menu_when_opened_with_the_keyboard_should_stand_below_the_selected_node() {
    for key in ["shift-f10", "menu"] {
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
        window.simulate_click(point(px(60.0), row_middle(1)), Modifiers::none());
        window.run_until_parked();
        let is_open = |visual: &mut gpui::VisualTestContext| {
            visual.update(|_, app| StateRegistry::read(app, "solution-explorer.tree"))?.get("isContextMenuOpen")?.as_bool()
        };
        let before = is_open(window);

        // Act
        window.simulate_keystrokes(key);
        window.run_until_parked();

        // Assert
        assert_eq!((before, is_open(window)), (Some(false), Some(true)), "case: {key}");
        let menu = window.debug_bounds("menu-0").expect("the menu is drawn");
        let row_bottom = row_middle(1) + px(9.5);
        assert!((menu.top() - row_bottom).abs() < px(2.0), "case: {key}: {menu:?} is not below the row, which ends at {row_bottom:?}");
    }
}
