//! Integration tests for the commands that unload projects and load them again (specs/solution-explorer/context-menus.md, SECTX-010 and SECTX-050 to
//! SECTX-060). There is no language host, so a project that is loaded again fails at once, which shows which ones were to be loaded.

use std::path::{Path, PathBuf};

use gpui::{App, AppContext as _, Context, FocusHandle, Focusable, IntoElement, Render, SharedString, Task, Window, div};
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_host_protocol::ProjectItem;
use rustide_user_interface::{CommandDispatcher, DocumentEntry, DocumentView, OPEN_SOLUTIONS, StateRegistry, main_document_well};
use rustide_workspace::{ProjectState, fixtures::SampleSolutionLoad};
use serde_json::{Value, json};

use crate::{
    context_menus::lines_of,
    search_shell::{SOLUTION_ROW, SearchShell},
    selecting_several::select_rows,
};

/// The command that unloads projects.
const UNLOAD: &str = "solution-explorer.unload-project";

/// The command that loads projects.
const RELOAD: &str = "solution-explorer.reload-project";

/// The command that opens the project file.
const EDIT_PROJECT_FILE: &str = "solution-explorer.edit-project-file";

/// The row of the library once it is unloaded.
const UNLOADED_LIBRARY: &str = "Sample.Library (unloaded)";

/// The solution's row once two of its three projects are unloaded (SETREE-012).
const SOLUTION_ROW_WITHOUT_TWO: &str = "Solution 'SampleSolution' (1 of 3 projects)";

/// The question about unsaved edits.
const QUESTION: &str = "shell.question";

/// A file of the library.
const LIBRARY_FILE: &str = "Lamp.cs";

/// Returns the shell with a library that has [`LIBRARY_FILE`], which is open, as is a file of the application.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn shell_with_documents() -> Result<SearchShell, String> {
    let shell = SearchShell::with_solution()?;
    shell.load.evaluate_project_with("Sample.Library", &[LIBRARY_FILE]);
    shell.load.evaluate_project_with("Sample.App", &["Start.cs"]);
    shell.context.run_until_parked();
    for (project, file) in [("Sample.Library", LIBRARY_FILE), ("Sample.App", "Start.cs")] {
        shell.run("file.open-file", &[("path", &path_of(&shell, project, file))]);
    }
    Ok(shell)
}

/// Returns the path of `file` of `project` as text.
fn path_of(shell: &SearchShell, project: &str, file: &str) -> String {
    shell.load.project_file(project, file).to_string_lossy().into_owned()
}

/// Returns the state `id` of the application.
fn state(shell: &SearchShell, id: &str) -> Value {
    shell.context.read(|app| StateRegistry::read(app, id)).unwrap_or_default()
}

/// Returns the names of the open documents.
fn documents(shell: &SearchShell) -> Vec<String> {
    let tabs = shell.context.read(|app| {
        let well = main_document_well(app)?;
        Some(well.read(app).documents().into_iter().filter_map(|entry| entry.path().file_name().map(|name| name.to_string_lossy().into_owned())).collect())
    });
    tabs.unwrap_or_default()
}

/// Gives `answer` to the open question.
fn answer(shell: &SearchShell, answer: &str) -> CommandOutcome {
    let number = state(shell, QUESTION).get("id").map_or_default(Value::to_string);
    shell.run("window.answer-question", &[("question", &number), ("answer", answer)])
}

/// Returns what is known of the sample's projects, in the order of [`SampleSolutionLoad::PROJECTS`].
fn known(shell: &SearchShell) -> Vec<&'static str> {
    shell.context.read(|app| {
        let session = shell.solution.read(app).session();
        let states = SampleSolutionLoad::PROJECTS.map(|name| session.and_then(|open| open.project_state(&shell.load.project_path(name))));
        let named = states.map(|known| match known {
            Some(ProjectState::Loaded(_)) => "loaded",
            Some(ProjectState::Loading) => "loading",
            Some(ProjectState::Failed { .. } | ProjectState::Outdated { .. }) => "failed",
            Some(ProjectState::Unloaded) => "unloaded",
            None => "unknown",
        });
        named.to_vec()
    })
}

/// Covers SECTX-056 and SECTX-057: the project is unloaded without a question, its documents close and no others, and its row is collapsed and selected.
#[test]
fn unload_project_when_nothing_is_unsaved_should_close_its_documents_and_collapse_its_row() {
    // Arrange
    let shell = shell_with_documents().expect("the shell can be set up");
    shell.run_on("solution-explorer.expand-node", "Sample.Library");
    shell.run_on("solution-explorer.select-node", "Sample.Library");

    // Act
    let outcome = shell.run(UNLOAD, &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(documents(&shell), ["Start.cs"]);
    assert_eq!(shell.selected().as_deref(), Some(UNLOADED_LIBRARY));
    assert_eq!(shell.expansion(UNLOADED_LIBRARY).as_deref(), Some("collapsed"));
    assert_eq!(state(&shell, QUESTION).get("id"), Some(&Value::Null), "nobody is asked");
}

/// Covers SECTX-057: the question lists the unsaved documents of the project alone, below its name and that of the solution.
#[test]
fn unload_project_when_a_document_is_unsaved_should_ask_about_it_and_keep_everything_on_cancel() {
    // Arrange
    let shell = shell_with_documents().expect("the shell can be set up");
    shell.edit(&path_of(&shell, "Sample.Library", LIBRARY_FILE), "changed");
    shell.edit(&path_of(&shell, "Sample.App", "Start.cs"), "changed");

    // Act
    shell.run_on(UNLOAD, "Sample.Library");
    let question = state(&shell, QUESTION);
    let cancelled = answer(&shell, "cancel");

    // Assert
    let texts: Vec<&str> =
        question.get("items").and_then(Value::as_array).into_iter().flatten().filter_map(|item| item.get("text").and_then(Value::as_str)).collect();
    assert_eq!(question.get("kind"), Some(&json!("documents.save-changes-before-unloading")));
    assert_eq!(texts.get(1), Some(&"Sample.Library"), "{texts:?}");
    assert!(texts.len() == 3 && texts.get(2).is_some_and(|text| text.starts_with(LIBRARY_FILE)), "{texts:?}");
    assert_eq!(cancelled, CommandOutcome::Completed);
    assert_eq!((documents(&shell).len(), shell.row("Sample.Library").is_some()), (2, true));
}

/// Covers SECTX-057: Don't Save unloads the project and loses the edits, and only those of its documents.
#[test]
fn unload_project_when_the_edits_are_given_up_should_unload_it() {
    // Arrange
    let shell = shell_with_documents().expect("the shell can be set up");
    shell.edit(&path_of(&shell, "Sample.Library", LIBRARY_FILE), "changed");
    shell.run_on(UNLOAD, "Sample.Library");

    // Act
    answer(&shell, "dont-save");

    // Assert
    assert_eq!(documents(&shell), ["Start.cs"]);
    assert!(shell.row(UNLOADED_LIBRARY).is_some());
}

/// A tab that shows an open document beside something else, as a comparison does.
struct Beside {
    /// What the tab is known by.
    path: PathBuf,
    /// The document that it shows.
    shown: DocumentEntry,
    /// Its focus handle.
    focus_handle: FocusHandle,
}

/// Opens a tab that shows the open document at `path` beside something else, and returns whether there is such a document.
pub(crate) fn show_beside(path: &str, app: &mut App) -> bool {
    let Some(well) = main_document_well(app) else { return false };
    let Some(shown) = well.read(app).find(Path::new(path)).cloned() else { return false };
    let beside = app.new(|context| Beside { path: PathBuf::from("beside"), shown, focus_handle: context.focus_handle() });
    let entry = DocumentEntry::new(&beside, app);
    well.update(app, |open, context| open.open(entry, context));
    true
}

impl Focusable for Beside {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for Beside {
    fn render(&mut self, _window: &mut Window, _context: &mut Context<'_, Self>) -> impl IntoElement {
        div()
    }
}

impl DocumentView for Beside {
    fn title(&self) -> SharedString {
        "Beside".into()
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn is_dirty(&self) -> bool {
        false
    }

    fn save(&mut self, _context: &mut Context<'_, Self>) -> Task<Result<(), String>> {
        Task::ready(Ok(()))
    }

    fn shown_document(&self, _app: &App) -> Option<DocumentEntry> {
        Some(self.shown.clone())
    }

    fn state(&self, _app: &App) -> Value {
        Value::Null
    }
}

/// Covers COMPARE-107 with SECTX-057: a document of the project that has no tab, because only a tab of something else shows it, is in the question too. Cancel
/// keeps it, and Don't Save lets it go.
#[test]
fn unload_project_when_an_unsaved_document_has_no_tab_should_ask_about_it() {
    for (given, stays) in [("cancel", true), ("dont-save", false)] {
        // Arrange
        let shell = shell_with_documents().expect("the shell can be set up");
        let path = path_of(&shell, "Sample.Library", LIBRARY_FILE);
        assert!(shell.context.update(|app| show_beside(&path, app)), "the document is not open");
        shell.edit(&path, "changed");
        let closed = shell.run("window.close-document", &[("path", &path)]);
        let has_tab = shell.context.read(|app| main_document_well(app).is_some_and(|well| well.read(app).has_tab(Path::new(&path))));

        // Act
        shell.run_on(UNLOAD, "Sample.Library");
        let question = state(&shell, QUESTION);
        answer(&shell, given);

        // Assert
        assert_eq!((closed, has_tab), (CommandOutcome::Completed, false), "{given}");
        assert_eq!(question.get("kind"), Some(&json!("documents.save-changes-before-unloading")), "{given}");
        assert!(question.to_string().contains(LIBRARY_FILE), "{given}: {question}");
        assert_eq!(documents(&shell).iter().any(|name| name == LIBRARY_FILE), stays, "{given}");
        assert_eq!(shell.row(UNLOADED_LIBRARY).is_none(), stays, "{given}");
    }
}

/// Covers SECTX-057: a document that another loaded project has too stays open.
#[test]
fn unload_project_when_another_project_has_the_file_too_should_keep_its_document() {
    // Arrange
    let shell = shell_with_documents().expect("the shell can be set up");
    let shared = path_of(&shell, "Sample.Library", LIBRARY_FILE);
    shell.load.evaluate_changed_project("Sample.App", &["Start.cs"], |project| {
        let items = project.items.iter().map(|item| ProjectItem { path: shared.clone(), ..item.clone() }).collect::<Vec<_>>();
        project.items.extend(items);
    });
    shell.context.run_until_parked();

    // Act
    shell.run_on(UNLOAD, "Sample.Library");

    // Assert
    assert!(shell.row(UNLOADED_LIBRARY).is_some());
    assert!(documents(&shell).iter().any(|name| name == LIBRARY_FILE), "{:?}", documents(&shell));
}

/// Covers SECTX-060: an agent with Open Solutions is not asked. It is told which documents it has to save, and nothing happens.
#[test]
fn unload_project_when_an_agent_would_lose_edits_should_refuse_and_name_the_document() {
    // Arrange
    let shell = shell_with_documents().expect("the shell can be set up");
    shell.edit(&path_of(&shell, "Sample.Library", LIBRARY_FILE), "changed");
    let arguments = CommandArguments::default().with("node", shell.key("Sample.Library"));

    // Act
    let outcome = shell.context.update(|app| {
        CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), [OPEN_SOLUTIONS.name].into(), |origin_app| {
            CommandDispatcher::run(CommandId::new(UNLOAD), &arguments, origin_app)
        })
    });

    // Assert
    assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains(LIBRARY_FILE)), "{outcome:?}");
    assert_eq!(state(&shell, QUESTION).get("id"), Some(&Value::Null), "nobody is asked");
    assert!(shell.row("Sample.Library").is_some() && documents(&shell).len() == 2);
}

/// Covers SECTX-050 and SECTX-052: the project file of an unloaded project opens as text and leaves it unloaded; loading the project closes that document.
#[test]
fn reload_project_when_its_project_file_is_open_should_close_that_document_and_load_it() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    shell.run_on(UNLOAD, "Sample.Library");
    let edited = shell.run_on(EDIT_PROJECT_FILE, UNLOADED_LIBRARY);
    let (open, unloaded) = (documents(&shell), known(&shell));

    // Act
    let outcome = shell.run_on(RELOAD, UNLOADED_LIBRARY);

    // Assert
    assert_eq!((edited, open), (CommandOutcome::Completed, vec!["Sample.Library.csproj".to_owned()]));
    assert_eq!(unloaded.iter().filter(|name| **name == "unloaded").count(), 1);
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(documents(&shell), Vec::<String>::new());
    assert!(!known(&shell).contains(&"unloaded"), "{:?}", known(&shell));
}

/// Covers SECTX-050: the row of the project is expanded as it was before, although it was collapsed while the project was unloaded.
#[test]
fn reload_project_when_its_row_was_expanded_should_expand_it_again() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    shell.run_on("solution-explorer.expand-node", "Sample.Library");
    let before = shell.rows();
    shell.run_on(UNLOAD, "Sample.Library");
    let meanwhile = shell.rows();

    // Act
    shell.run_on(RELOAD, UNLOADED_LIBRARY);
    shell.load.evaluate_project("Sample.Library");
    shell.context.run_until_parked();

    // Assert
    assert!(meanwhile.len() < before.len(), "{meanwhile:?}");
    assert_eq!(shell.rows(), before);
}

/// Covers SECTX-054: several projects are unloaded at once, and loaded again.
#[test]
fn unload_project_when_several_are_named_should_unload_all_of_them() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    let nodes = [shell.key("Sample.App"), shell.key("Sample.Library")].join(";");

    // Act
    let unloaded = shell.run(UNLOAD, &[("nodes", &nodes)]);
    let after_unloading = known(&shell);
    let again = shell.run(UNLOAD, &[("nodes", &nodes)]);
    let loaded = shell.run(RELOAD, &[("nodes", &nodes)]);

    // Assert
    assert_eq!((unloaded, loaded), (CommandOutcome::Completed, CommandOutcome::Completed));
    assert_eq!(after_unloading.iter().filter(|name| **name == "unloaded").count(), 2);
    assert!(matches!(&again, CommandOutcome::Failed { message } if message.contains("unloaded already")), "{again:?}");
    assert!(!known(&shell).contains(&"unloaded"), "{:?}", known(&shell));
}

/// Covers SECTX-053: the commands of a solution folder act on the projects in it at any depth and on no others.
#[test]
fn unload_projects_in_solution_folder_when_a_project_is_below_it_should_unload_that_one() {
    // Arrange
    let mut shell = SearchShell::new().expect("the shell can be set up");
    shell.load = SampleSolutionLoad::with_project_in_folders();
    shell.open_solution();
    shell.load.finish_everything();
    shell.context.run_until_parked();

    // Act
    let unloaded = shell.run_on("solution-explorer.unload-projects-in-solution-folder", "outer");
    let after_unloading = known(&shell);
    let nothing_left = shell.run_on("solution-explorer.unload-projects-in-solution-folder", "outer");
    let loaded = shell.run_on("solution-explorer.reload-projects-in-solution-folder", "outer");

    // Assert
    assert_eq!((unloaded, loaded), (CommandOutcome::Completed, CommandOutcome::Completed));
    assert_eq!(after_unloading.iter().filter(|name| **name == "unloaded").count(), 1);
    assert!(matches!(&nothing_left, CommandOutcome::Failed { message } if message.contains("outer")), "{nothing_left:?}");
    assert!(!known(&shell).contains(&"unloaded"), "{:?}", known(&shell));
}

/// Covers SECTX-010: Load All Projects acts on unloaded and failed projects, Resolve Errors on failed ones alone.
#[test]
fn resolve_errors_when_a_project_is_unloaded_and_another_failed_should_leave_the_unloaded_one() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    let without_errors = shell.run("solution-explorer.resolve-errors", &[]);
    let all_loaded = shell.run("solution-explorer.load-all-projects", &[]);
    shell.run_on(UNLOAD, "Sample.Library");
    shell.load.fail_project("Sample.App");
    shell.context.run_until_parked();

    // Act
    let resolved = shell.run("solution-explorer.resolve-errors", &[]);
    let after_resolving = known(&shell);
    let loaded = shell.run("solution-explorer.load-all-projects", &[]);

    // Assert
    assert!(matches!(without_errors, CommandOutcome::Failed { .. }) && matches!(all_loaded, CommandOutcome::Failed { .. }));
    assert_eq!((resolved, loaded), (CommandOutcome::Completed, CommandOutcome::Completed));
    assert!(after_resolving.contains(&"unloaded"), "{after_resolving:?}");
    assert!(!known(&shell).contains(&"unloaded"), "{:?}", known(&shell));
}

/// Covers SECTX-051: a loaded project has what it references loaded, and says when nothing is missing.
#[test]
fn load_direct_dependencies_when_a_reference_is_unloaded_should_load_it() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    let command = "solution-explorer.load-direct-dependencies";
    let nothing = shell.run_on(command, "Sample.App");
    shell.run_on(UNLOAD, "Sample.Library");

    // Act
    let outcome = shell.run_on(command, "Sample.App");

    // Assert
    assert!(matches!(&nothing, CommandOutcome::Failed { message } if message.contains("loaded already")), "{nothing:?}");
    assert_eq!(outcome, CommandOutcome::Completed);
    assert!(!known(&shell).contains(&"unloaded"), "{:?}", known(&shell));
}

/// Covers SECTX-010, SECTX-032, SECTX-053 and SECTX-054: the menus of an unloaded project, of several, and of the solution offer to load them.
#[test]
fn state_when_projects_are_unloaded_should_offer_to_load_them_in_every_menu() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    for project in ["Sample.App", "Sample.Library"] {
        shell.run_on(UNLOAD, project);
    }
    let of_one = [
        "Reload Project [works]",
        "Reload Project with Dependencies [works]",
        "Copy Full Path [works]",
        "Open Folder in File Explorer [works]",
        "Edit Project File [works]",
    ];
    let of_several =
        ["Build Selection [works] [dimmed]", "Cut (Ctrl+X) [works] [dimmed]", "Reload Project [works]", "Reload Project with Dependencies [works]"];
    let cases: [(&[&str], &[&str], &str); 3] = [
        (&[UNLOADED_LIBRARY], &of_one, "Resolve Errors"),
        (&["Sample.App (unloaded)", UNLOADED_LIBRARY], &of_several, "Unload Project"),
        (&[SOLUTION_ROW_WITHOUT_TWO], &["Load All Projects [works]"], "Resolve Errors"),
    ];

    for (rows, expected, absent) in cases {
        // Act
        let selected = select_rows(&shell, rows);
        let menu = shell.state().get("contextMenu").map_or_default(lines_of);

        // Assert
        assert_eq!(selected, CommandOutcome::Completed, "case: {rows:?}");
        let missing: Vec<&&str> = expected.iter().filter(|row| !menu.iter().any(|line| line == **row)).collect();
        assert!(missing.is_empty(), "case: {rows:?}: {missing:?} in {menu:?}");
        assert!(!menu.iter().any(|line| line.starts_with(absent)), "case: {rows:?}: {menu:?}");
    }
}

/// Covers SECTX-050 and SECTX-056: what is no project is refused.
#[test]
fn unload_project_when_the_node_is_no_project_should_say_so() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");

    for command in [UNLOAD, RELOAD, "solution-explorer.reload-project-with-dependencies", "solution-explorer.unload-projects-in-solution-folder"] {
        // Act
        let outcome = shell.run_on(command, SOLUTION_ROW);

        // Assert
        assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains("is not a")), "case: {command}: {outcome:?}");
    }
}
