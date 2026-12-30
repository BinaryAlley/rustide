//! Integration tests for the rows of the File, Edit and View menus that come and go with what is open and what is selected in the window with the focus
//! (MENUBAR-021, MENUBAR-024, MENUBAR-030 and MENUBAR-052). What the rows do is tested where their commands are.

use std::{error::Error, path::PathBuf};

use gpui::TestAppContext;
use rustide::Workbench;
use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_user_interface::CommandDispatcher;
use rustide_workspace::HostLaunchOptions;
use serde_json::{Value, json};

use crate::workbench::{SavingSolution, click_explorer_row, git_that_reads_nothing, open_saving_solution, read_state, run_command};

/// The groups of the File menu while a solution is open (MENUBAR-020): the command of a row, or the label of a submenu and ` >`, with `|` between them.
const FILE_GROUPS: [&str; 9] = [
    "New >|Open >|file.clone-repository|file.start-window",
    ADD_GROUP,
    "file.close|file.close-solution",
    "file.save|file.save-as|file.save-all",
    "file.page-setup|file.print",
    "file.account-settings",
    "Recent Files >|Recent Projects and Solutions >",
    "Move into >",
    "file.exit",
];

/// The group of the File menu that is there only while a solution is open.
const ADD_GROUP: &str = "Add >";

/// The groups of the Edit menu while a document is active (MENUBAR-028).
const EDIT_GROUPS: [&str; 6] = [
    "Go To >|Find and Replace >|edit.go-to-base",
    UNDO_GROUP,
    "edit.cut|edit.copy|edit.paste|edit.show-clipboard-history|edit.duplicate|edit.delete",
    "edit.select-all",
    "edit.insert-file-as-text|Advanced >|Bookmarks >|Outlining >|Completion List >|Multiple Carets >|Refactor >|Repeated Edit Suggestions >",
    "edit.next-method|edit.previous-method",
];

/// The groups of the Edit menu while no document is active (MENUBAR-030).
const EDIT_GROUPS_WITHOUT_DOCUMENT: [&str; 5] =
    ["Go To >|Find and Replace >", UNDO_GROUP, "edit.cut|edit.copy|edit.paste|edit.delete", "edit.select-all", "Advanced >|Bookmarks >"];

/// The group of the Edit menu that is always there as a whole.
const UNDO_GROUP: &str = "edit.undo|edit.redo|edit.undo-last-global-action|edit.redo-last-global-action";

/// The groups of the View menu while a document is active and nothing was searched (MENUBAR-024).
const VIEW_GROUPS: [&str; 7] = [
    OPEN_GROUP,
    "view.solution-explorer|view.git-changes|view.git-repository|view.server-explorer|view.test-explorer",
    "view.bookmark-window|view.call-hierarchy|view.class-view|view.code-definition-window|view.object-browser",
    "view.error-list|view.output|view.task-list|view.toolbox|view.notifications|view.terminal|Other Windows >",
    "Toolbars >|view.full-screen|view.all-windows",
    "view.navigate-backward|view.navigate-forward|view.next-task|view.previous-task",
    "view.properties-window|view.property-pages",
];

/// The group of the View menu that is about a file.
const OPEN_GROUP: &str = "view.open|view.open-with";

/// The rows of the Edit menu that nothing can be done with while no document is active and nothing in the focused window offers them.
const DISABLED_WITHOUT_DOCUMENT: [&str; 4] = ["edit.undo", "edit.redo", "edit.undo-last-global-action", "edit.redo-last-global-action"];

/// What is open, and what is selected in the window with the focus, when a menu is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Situation {
    /// A document is active and has the focus.
    Document,
    /// No document is open. The Solution Explorer has the focus and a project is selected in it.
    Project,
    /// No document is open. The Solution Explorer has the focus and a file is selected in it.
    File,
    /// A document is active, but the Solution Explorer has the focus and a project is selected in it.
    ProjectBesideDocument,
    /// Neither a solution nor a document is open.
    NoSolution,
}

impl Situation {
    /// Every situation.
    const ALL: [Self; 5] = [Self::Document, Self::Project, Self::File, Self::ProjectBesideDocument, Self::NoSolution];

    /// Returns whether a document is active.
    const fn has_document(self) -> bool {
        matches!(self, Self::Document | Self::ProjectBesideDocument)
    }

    /// Returns whether a project is selected in the focused Solution Explorer.
    const fn has_project(self) -> bool {
        matches!(self, Self::Project | Self::ProjectBesideDocument)
    }

    /// Returns the beginning of the Solution Explorer's row that is selected, if one is.
    const fn selected_row(self) -> Option<&'static str> {
        match self {
            Self::Project | Self::ProjectBesideDocument => Some("App"),
            Self::File => Some("readme.md"),
            Self::Document | Self::NoSolution => None,
        }
    }
}

/// The workbench in a [`Situation`].
struct Opened {
    /// The application.
    context: TestAppContext,
    /// What the windows of the application show.
    _workbench: Workbench,
    /// The open solution, if there is one, with the folder that holds its files.
    _files: Option<SavingSolution>,
}

impl Opened {
    /// Creates the workbench and brings it into `situation`.
    ///
    /// # Errors
    ///
    /// Returns why the workbench or the solution could not be made, or that the row to select is not there.
    fn new(situation: Situation) -> Result<Self, Box<dyn Error>> {
        let context = TestAppContext::single();
        if situation == Situation::NoSolution {
            let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
            let workbench = context.update(|app| Workbench::create_with_git(app, options, git_that_reads_nothing()))?;
            return Ok(Self { context, _workbench: workbench, _files: None });
        }
        let (workbench, files) = open_saving_solution(&context)?;
        if situation.has_document() {
            run_command(&context, "file.open-file", &[("path", &files.notes.to_string_lossy())]);
        }
        // A file that is selected would show, and there would be a document.
        run_command(&context, "solution-explorer.preview-selected-items", &[]);
        if situation.selected_row().is_some_and(|row| click_explorer_row(&context, row).is_empty()) {
            return Err("the Solution Explorer has no such row".into());
        }
        Ok(Self { context, _workbench: workbench, _files: Some(files) })
    }

    /// Returns the rows of the menu `label`, as the state `shell.menus` lists them.
    fn menu(&self, label: &str) -> Vec<Value> {
        let menus = read_state(&self.context, "shell.menus");
        let menu = menus.as_array().into_iter().flatten().find(|menu| menu.get("label") == Some(&json!(label)));
        menu.and_then(|found| found.get("rows")).and_then(Value::as_array).cloned().unwrap_or_default()
    }

    /// Runs the command `id` without arguments, as its shortcut does.
    fn run(&self, id: &'static str) -> CommandOutcome {
        self.context.update(|app| CommandDispatcher::run(CommandId::new(id), &CommandArguments::default(), app))
    }
}

/// Returns `rows` as the constants above write a menu, with `|-|` for a separator.
fn outline(rows: &[Value]) -> String {
    let text = |row: &Value, name: &str| row.get(name).and_then(Value::as_str).unwrap_or_default().to_owned();
    let names: Vec<String> = rows
        .iter()
        .map(|row| match text(row, "kind").as_str() {
            "separator" => "-".to_owned(),
            "submenu" => format!("{} >", text(row, "label")),
            _ => text(row, "command"),
        })
        .collect();
    names.join("|")
}

/// Returns the field `name` of the row of `rows` that runs `command`, or null when there is no such row.
fn field(rows: &[Value], command: &str, name: &str) -> Value {
    rows.iter().find(|row| row.get("command") == Some(&json!(command))).and_then(|row| row.get(name)).cloned().unwrap_or_default()
}

/// Covers MENUBAR-020, MENUBAR-021, MENUBAR-052 and FILECMD-031: Add comes with a solution, the rows about the active document are disabled without one, and
/// Save All is always enabled.
#[test]
fn menus_state_when_the_situation_changes_should_list_and_disable_the_rows_of_the_file_menu() {
    for situation in Situation::ALL {
        // Arrange
        let opened = Opened::new(situation).expect("the situation can be set up");
        let has_solution = situation != Situation::NoSolution;
        let groups: Vec<&str> = FILE_GROUPS.into_iter().filter(|group| has_solution || *group != ADD_GROUP).collect();

        // Act
        let rows = opened.menu("File");

        // Assert
        assert_eq!(outline(&rows), groups.join("|-|"), "case: {situation:?}");
        for command in ["file.close", "file.save-as", "file.page-setup", "file.print"] {
            assert_eq!(field(&rows, command, "isEnabled"), json!(situation.has_document()), "case: {situation:?}: {command}");
        }
        assert_eq!(field(&rows, "file.close-solution", "isEnabled"), json!(has_solution), "case: {situation:?}");
        assert_eq!(field(&rows, "file.save-all", "isEnabled"), json!(true), "case: {situation:?}");
    }
}

/// Covers MENUBAR-028, MENUBAR-030 and MENUBAR-052: the rows about text come with a document, and a selected project has no Copy and is removed, not deleted.
#[test]
fn menus_state_when_the_situation_changes_should_list_and_disable_the_rows_of_the_edit_menu() {
    for situation in Situation::ALL {
        // Arrange
        let opened = Opened::new(situation).expect("the situation can be set up");
        let all = if situation.has_document() { EDIT_GROUPS.join("|-|") } else { EDIT_GROUPS_WITHOUT_DOCUMENT.join("|-|") };
        let expected = if situation.has_project() { all.replace("edit.copy|", "") } else { all };

        // Act
        let rows = opened.menu("Edit");

        // Assert
        assert_eq!(outline(&rows), expected, "case: {situation:?}");
        if situation.has_project() || situation.has_document() {
            let label = if situation.has_project() { "Remove" } else { "Delete" };
            assert_eq!(field(&rows, "edit.delete", "label"), json!(label), "case: {situation:?}");
        }
        for command in DISABLED_WITHOUT_DOCUMENT.into_iter().filter(|_| !situation.has_document()) {
            assert_eq!(field(&rows, command, "isEnabled"), json!(false), "case: {situation:?}: {command}");
        }
        // The tree of the Solution Explorer can select all of its rows (FILEOP-144).
        assert_eq!(field(&rows, "edit.select-all", "isEnabled"), json!(situation != Situation::NoSolution), "case: {situation:?}");
        for command in ["edit.cut", "edit.copy", "edit.paste", "edit.delete"].into_iter().filter(|_| situation == Situation::NoSolution) {
            assert_eq!(field(&rows, command, "isEnabled"), json!(false), "case: {situation:?}: {command}");
        }
    }
}

/// Covers MENUBAR-024 and MENUBAR-052: Open and Open With come with a file, Property Pages is enabled for a selected project, and Find Results is not there
/// before the first search.
#[test]
fn menus_state_when_the_situation_changes_should_list_and_disable_the_rows_of_the_view_menu() {
    for situation in Situation::ALL {
        // Arrange
        let opened = Opened::new(situation).expect("the situation can be set up");
        let has_file = matches!(situation, Situation::Document | Situation::File);
        let groups: Vec<&str> = VIEW_GROUPS.into_iter().filter(|group| has_file || *group != OPEN_GROUP).collect();

        // Act
        let rows = opened.menu("View");

        // Assert
        assert_eq!(outline(&rows), groups.join("|-|"), "case: {situation:?}");
        assert_eq!(field(&rows, "view.property-pages", "isEnabled"), json!(situation.has_project()), "case: {situation:?}");
        assert_eq!(field(&rows, "view.all-windows", "isEnabled"), json!(false), "case: {situation:?}");
        if situation == Situation::NoSolution {
            assert_eq!(field(&rows, "view.navigate-backward", "isEnabled"), json!(false), "case: {situation:?}");
        }
    }
}

/// Covers MENUBAR-052 and AGENTS.md rules 22 and 30: the command of a row that is left out is still there and says why it does nothing.
#[test]
fn run_when_the_row_of_the_command_is_left_out_should_say_why_it_does_nothing() {
    // Arrange
    let opened = Opened::new(Situation::NoSolution).expect("the situation can be set up");

    // Act
    let working = [
        "edit.duplicate",
        "edit.go-to-base",
        "edit.insert-file-as-text",
        "edit.show-clipboard-history",
        "edit.toggle-all-outlining",
        "find-in-files.show-results",
    ]
    .map(|id| (id, opened.run(id)));
    let unfinished = ["view.open", "view.open-with"].map(|id| (id, opened.run(id)));

    // Assert
    for (id, outcome) in working {
        assert!(matches!(&outcome, CommandOutcome::Failed { message } if !message.is_empty()), "case: {id}: {outcome:?}");
    }
    for (id, outcome) in unfinished {
        assert!(matches!(outcome, CommandOutcome::NotImplemented { .. }), "case: {id}: {outcome:?}");
    }
}
