//! Unit tests for [`TaskListService`]: the tasks that it keeps for a person's window and those that it keeps for automation, and on which of them its
//! functions act for a person and for an agent.

use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::Duration,
};

use gpui::{App, AppContext as _, Context, Entity, TestAppContext};
use rustide_commands::CommandOrigin;
use rustide_editor::fixtures::FakeStructureProvider;
use rustide_editor_view::{LanguageSupport, StructureProviders, register_language};
use rustide_text::{EncodingDetection, TextSnapshot, TextVersion};
use rustide_user_interface::{
    CommandDispatcher, DocumentWell, FileAccess, ListRows as _, ListScope, SelectionChange, SettingsRegistry, SolutionService, StatePart,
};
use rustide_workspace::{HostLaunchOptions, fixtures::SolutionOnDisk};
use serde_json::{Value, json};

use crate::{
    task_column::{COLUMNS_SETTING, TaskColumn},
    task_grouping::{GROUPING_SETTING, TaskGrouping},
    task_list_service::{RoundResult, TaskListService},
    task_rows::{TaskRow, TaskRowKey, TaskRows},
    task_scan::{FileRecords, OpenDocument, ScannedFiles, TaskScan},
    task_token::{TOKENS_SETTING, TaskPriority, TaskTokens},
    task_view::{ChosenView, GroupColumn},
    token_finder::TokenFinder,
};

/// An agent that was given no folders of its own.
const AGENT: CommandOrigin = CommandOrigin::Agent(None);

/// A person.
const PERSON: CommandOrigin = CommandOrigin::User;

/// Returns the language of the files whose names end in `.cs`, in which what follows two slashes in a line is a comment.
fn commented_language() -> LanguageSupport {
    LanguageSupport {
        can_handle: |path| path.extension().is_some_and(|extension| extension == "cs"),
        structure_provider: Some(Arc::new(FakeStructureProvider)),
        line_comment: Some("//"),
        classifier: None,
        language_service: None,
        indentation_provider: None,
        bracket_pairs: None,
        opening_brace_style: None,
        new_file_contents: None,
    }
}

/// The service with a solution open whose second project has its file outside the solution's folder, so that this file is not open to agents.
struct Tasks {
    /// The application.
    context: TestAppContext,
    /// The open solution.
    solution: Entity<SolutionService>,
    /// The service.
    service: Entity<TaskListService>,
    /// The files of the solution, which go with this.
    _files: SolutionOnDisk,
}

impl Tasks {
    /// Sets up the service with the sample solution open. Nobody has asked for the list yet.
    ///
    /// ```text
    /// Shop/Alpha/First.cs    TODO: first      in the project Alpha
    /// Outside/Hidden.cs      TODO: hidden     in the project Beta, outside the solution's folder
    /// Shop/Gamma/Last.cs     TODO: last       in the project Gamma
    /// ```
    fn new() -> Result<Self, String> {
        let mut files = SolutionOnDisk::new();
        files.write("Shop/Alpha/First.cs", "// TODO: first\n");
        files.write("Outside/Hidden.cs", "// TODO: hidden\n");
        files.write("Shop/Gamma/Last.cs", "// TODO: last\n");
        files.add_project("Alpha", &["Shop/Alpha/First.cs"]);
        files.add_project("Beta", &["Outside/Hidden.cs"]);
        files.add_project("Gamma", &["Shop/Gamma/Last.cs"]);
        Self::of(files)
    }

    /// Sets up the service with a solution open whose only file lies in the solution's folder, so that every file is open to agents. Nobody has asked for
    /// the list yet.
    fn within_the_folder() -> Result<Self, String> {
        let mut files = SolutionOnDisk::new();
        files.write("Shop/Alpha/First.cs", "// TODO: first\n");
        files.add_project("Alpha", &["Shop/Alpha/First.cs"]);
        Self::of(files)
    }

    /// Sets up the service with the solution `files` open. Nobody has asked for the list yet.
    fn of(files: SolutionOnDisk) -> Result<Self, String> {
        let context = TestAppContext::single();
        let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
        let (solution, service) = context.update(|app| {
            for registered in [
                SettingsRegistry::register(app, &TOKENS_SETTING),
                SettingsRegistry::register(app, &COLUMNS_SETTING),
                SettingsRegistry::register(app, &GROUPING_SETTING),
            ] {
                registered.map_err(str::to_owned)?;
            }
            register_language(app, commented_language());
            let solution = app.new(|_| SolutionService::new(options));
            let documents = app.new(|_| DocumentWell::new());
            let service = app.new(|service_context| TaskListService::new(&solution, &documents, service_context));
            Ok::<_, String>((solution, service))
        })?;
        let load = files.load();
        context.update(|app| solution.update(app, |opened, solution_context| opened.open_load(load, solution_context)));
        let tasks = Self { context, solution, service, _files: files };
        tasks.settle();
        Ok(tasks)
    }

    /// Lets everything that waits happen, and the pauses of the list pass.
    fn settle(&self) {
        self.context.run_until_parked();
        self.context.executor().advance_clock(Duration::from_secs(2));
        self.context.run_until_parked();
    }

    /// Asks for the list on behalf of `origin`, and waits until the files are looked through.
    fn ask(&self, origin: CommandOrigin) {
        self.context.update(|app| self.service.update(app, |service, context| service.ask(origin, context)));
        self.settle();
    }

    /// Returns what `read` reads of the service.
    fn read<T>(&self, read: impl FnOnce(&TaskListService) -> T) -> T {
        self.context.read(|app| read(self.service.read(app)))
    }

    /// Returns what `read` reads of the service each time it tells of a change from now on.
    fn watch<T: 'static>(&self, read: impl Fn(&TaskListService) -> T + 'static) -> Rc<RefCell<Vec<T>>> {
        let seen = Rc::<RefCell<Vec<T>>>::default();
        let noted = Rc::clone(&seen);
        self.context.update(|app| app.observe(&self.service, move |service, observer| noted.borrow_mut().push(read(service.read(observer)))).detach());
        seen
    }

    /// Does `change` with the service, and waits until the rows are worked out again.
    fn change<T>(&self, change: impl FnOnce(&mut TaskListService, &mut Context<'_, TaskListService>) -> T) -> T {
        let done = self.context.update(|app| self.service.update(app, change));
        self.settle();
        done
    }

    /// Returns the id of the task that says `description`, which a person's window has.
    fn id_of(&self, description: &str) -> Option<u64> {
        self.read(|service| service.rows().list().tasks().iter().find(|task| &*task.found.description == description).map(|task| task.id))
    }

    /// Returns the ids of the tasks first, hidden and last.
    fn ids(&self) -> Result<[u64; 3], String> {
        let id = |description: &str| self.id_of(description).ok_or_else(|| format!("the window has no task that says {description}"));
        Ok([id("TODO: first")?, id("TODO: hidden")?, id("TODO: last")?])
    }

    /// Returns the lines on the clipboard.
    fn copied(&self) -> Vec<String> {
        let text = self.context.read_from_clipboard().and_then(|item| item.text()).unwrap_or_default();
        text.lines().map(str::to_owned).collect()
    }
}

/// Returns what the rows `rows` say, top down: the descriptions of the tasks, and the texts of the rows of the groups.
fn texts(rows: &TaskRows) -> Vec<String> {
    (0..rows.row_count())
        .filter_map(|position| match rows.row(position)? {
            TaskRow::Task { task, .. } => Some(task.found.description.to_string()),
            TaskRow::Group(group) => Some(group.text()),
        })
        .collect()
}

/// Returns the field `field` of the state with the tasks.
fn entries_field(tasks: &Tasks, field: &str) -> Value {
    tasks.read(|service| service.entries_state(StatePart::default())).get(field).cloned().unwrap_or_default()
}

/// Covers TASKLIST-064: while only agents have asked, a file that is not open to agents is not read. Once a person has asked it is, and then the window
/// has its tasks and automation has not.
#[test]
fn ask_when_a_person_asks_after_an_agent_should_read_the_other_files_for_the_window_only() {
    // Arrange
    let tasks = Tasks::new().expect("the service can be set up");

    // Act
    tasks.ask(AGENT);
    let for_agents = tasks.read(|service| (texts(service.rows()), texts(service.given_rows()), service.reads_everything()));
    let left_out_for_agents = entries_field(&tasks, "filesLeftOut");
    tasks.ask(PERSON);
    tasks.ask(AGENT);

    // Assert
    let both = ["TODO: first".to_owned(), "TODO: last".to_owned()];
    assert_eq!(for_agents, (both.to_vec(), both.to_vec(), false));
    assert_eq!(tasks.read(|service| texts(service.rows())), ["TODO: first", "TODO: hidden", "TODO: last"]);
    assert_eq!(tasks.read(|service| (texts(service.given_rows()), service.reads_everything())), (both.to_vec(), true), "an agent's asking takes nothing back");
    assert_eq!((left_out_for_agents, entries_field(&tasks, "filesLeftOut"), entries_field(&tasks, "entryCount")), (json!(1), json!(1), json!(2)));
    assert_eq!(tasks.read(|service| (texts(service.rows_of(AGENT)).len(), texts(service.rows_of(PERSON)).len())), (2, 3));
}

/// Leaves work for the end of the update that leaves such work again, `steps` times, and notes in `origins` who is behind each of them.
fn note_later_origins(app: &mut App, steps: usize, origins: &Rc<RefCell<Vec<CommandOrigin>>>) {
    let Some(steps_left) = steps.checked_sub(1) else { return };
    let origins = Rc::clone(origins);
    app.defer(move |later_app| {
        origins.borrow_mut().push(CommandDispatcher::origin(later_app));
        note_later_origins(later_app, steps_left, &origins);
    });
}

/// Covers MCPOPTIONS-055 from the other side: a look through the files asks what agents may use, but no agent is behind it. So what a person's work leaves in
/// the same update never counts as an agent's, however often it leaves work again.
#[test]
fn ask_when_a_person_asks_should_put_no_agent_behind_the_rest_of_the_update() {
    // Arrange
    let tasks = Tasks::new().expect("the service can be set up");
    let origins: Rc<RefCell<Vec<CommandOrigin>>> = Rc::default();
    let steps = CommandDispatcher::LATER_STEPS_KEPT_APART * 2;

    // Act
    tasks.context.update(|app| {
        tasks.service.update(app, |service, context| service.ask(PERSON, context));
        note_later_origins(app, steps, &origins);
    });

    // Assert
    assert_eq!(*origins.borrow(), vec![CommandOrigin::Rustide; steps]);
}

/// Covers TASKLIST-065: for an agent a task that automation does not give is not there, and a range that it selects holds only the tasks given.
#[test]
fn select_task_when_an_agent_selects_should_act_on_the_tasks_that_automation_gives() {
    // Arrange
    let tasks = Tasks::new().expect("the service can be set up");
    tasks.ask(PERSON);
    let [first, hidden, last] = tasks.ids().expect("the window has the three tasks");
    let selected = || tasks.read(|service| [first, hidden, last].map(|id| service.is_selected(TaskRowKey::Task(id))));

    // Act
    let refused = tasks.change(|service, context| service.select_task(hidden, (SelectionChange::Only, AGENT), context));
    let place = tasks.read(|service| (service.place_of(hidden, AGENT).is_err(), service.place_of(hidden, PERSON).is_ok()));
    tasks.change(|service, context| service.select_task(first, (SelectionChange::Only, AGENT), context)).expect("automation gives the first task");
    tasks.change(|service, context| service.select_task(last, (SelectionChange::Range, AGENT), context)).expect("automation gives the last task");
    let by_the_agent = selected();
    tasks.change(|service, context| service.select_task(first, (SelectionChange::Only, PERSON), context)).expect("the window has the first task");
    tasks.change(|service, context| service.select_task(last, (SelectionChange::Range, PERSON), context)).expect("the window has the last task");

    // Assert
    assert_eq!(refused, Err(format!("The Task List has no task with the id {hidden}.")));
    assert_eq!(place, (true, true));
    assert_eq!((by_the_agent, selected()), ([true, false, true], [true, true, true]));
}

/// Covers TASKLIST-064 and TASKLIST-065: what an agent copies holds only tasks that automation gives, and Next Task goes on from a row that it has.
#[test]
fn copy_selected_when_an_agent_copies_should_write_only_the_tasks_that_automation_gives() {
    // Arrange
    let tasks = Tasks::new().expect("the service can be set up");
    tasks.ask(PERSON);
    let [first, hidden, last] = tasks.ids().expect("the window has the three tasks");
    tasks.change(|service, context| service.select_task(first, (SelectionChange::Only, PERSON), context)).expect("the window has the first task");
    tasks.change(|service, context| service.select_task(last, (SelectionChange::Range, PERSON), context)).expect("the window has the last task");

    // Act
    tasks.context.update(|app| tasks.service.read(app).copy_selected(PERSON, app)).expect("a person has selected three tasks");
    let by_a_person = tasks.copied();
    tasks.context.update(|app| tasks.service.read(app).copy_selected(AGENT, app)).expect("two of the selected tasks are given");
    let by_an_agent = tasks.copied();
    tasks.change(|service, context| service.select_task(hidden, (SelectionChange::Only, PERSON), context)).expect("the window has the hidden task");
    let of_the_hidden_one = tasks.context.update(|app| tasks.service.read(app).copy_selected(AGENT, app));
    let has_selected = tasks.read(|service| (service.has_selected_task(AGENT), service.has_selected_task(PERSON)));
    let goes_on_from = tasks.read(|service| (service.current_position(AGENT), service.current_position(PERSON)));

    // Assert
    let said = |lines: &[String]| lines.iter().filter_map(|line| line.split('\t').nth(1).map(str::to_owned)).collect::<Vec<_>>();
    assert_eq!(said(&by_a_person), ["TODO: first", "TODO: hidden", "TODO: last"]);
    assert_eq!(said(&by_an_agent), ["TODO: first", "TODO: last"]);
    assert_eq!((of_the_hidden_one, has_selected), (Err("No task is selected.".to_owned()), (false, true)));
    assert_eq!(goes_on_from, (None, Some(1)));
}

/// Covers TASKLIST-064 and TASKLIST-065: automation gives each group with the number of its tasks that it gives, and no group without one. For an agent
/// such a group is not there.
#[test]
fn toggle_group_when_automation_gives_no_task_of_the_group_should_be_refused_for_an_agent() {
    // Arrange
    let tasks = Tasks::new().expect("the service can be set up");
    tasks.ask(PERSON);
    tasks.context.update(|app| SettingsRegistry::set(app, &GROUPING_SETTING, TaskGrouping::NONE.with_toggled(GroupColumn::Project)));
    tasks.settle();

    // Act
    let grouped = tasks.read(|service| (texts(service.rows()), texts(service.given_rows())));
    let by_an_agent = tasks.change(|service, context| service.toggle_group("Beta", AGENT, context));
    let selected_by_an_agent = tasks.change(|service, context| service.select_group("Beta", (SelectionChange::Only, AGENT), context));
    let by_a_person = tasks.change(|service, context| service.toggle_group("Beta", PERSON, context));
    tasks.change(|service, context| service.toggle_group("Alpha", AGENT, context)).expect("automation gives a task of the group");

    // Assert
    assert_eq!(grouped.0, ["Alpha (1)", "TODO: first", "Beta (1)", "TODO: hidden", "Gamma (1)", "TODO: last"]);
    assert_eq!(grouped.1, ["Alpha (1)", "TODO: first", "Gamma (1)", "TODO: last"]);
    let no_group = Err("The Task List has no group called \"Beta\".".to_owned());
    assert_eq!((by_an_agent, selected_by_an_agent, by_a_person), (no_group.clone(), no_group, Ok(())));
    assert_eq!(tasks.read(|service| texts(service.rows())), ["Alpha (1)", "Beta (1)", "Gamma (1)", "TODO: last"]);
    assert_eq!(tasks.read(|service| texts(service.given_rows())), ["Alpha (1)", "Gamma (1)", "TODO: last"]);
}

/// Covers TASKLIST-005 and TASKLIST-064: the text of an empty list goes by the tasks that each of the two has.
#[test]
fn given_message_when_the_search_leaves_only_a_task_that_automation_does_not_give_should_say_that_no_task_matches() {
    // Arrange
    let tasks = Tasks::new().expect("the service can be set up");
    tasks.ask(PERSON);

    // Act
    tasks.change(|service, context| service.set_search("hidden", context));

    // Assert
    let messages = tasks.context.read(|app| (tasks.service.read(app).message(app), tasks.service.read(app).given_message(app)));
    assert_eq!(messages, (None, Some("No task matches the filters.")));
    assert_eq!(tasks.read(|service| (texts(service.rows()), texts(service.given_rows()))), (vec!["TODO: hidden".to_owned()], Vec::new()));
}

/// Covers TASKLIST-064: when the folder of the solution is another one, automation gives no task until every file was checked again, and the window keeps
/// its tasks meanwhile.
#[test]
fn follow_folders_when_the_solution_closes_should_take_back_what_automation_gives_at_once() {
    // Arrange
    let tasks = Tasks::new().expect("the service can be set up");
    tasks.ask(PERSON);

    // Act
    tasks.context.update(|app| tasks.solution.update(app, SolutionService::close));
    let at_once = tasks.read(|service| (texts(service.rows()).len(), texts(service.given_rows()).len()));
    let is_looking = entries_field(&tasks, "isLooking");
    tasks.settle();

    // Assert
    assert_eq!((at_once, is_looking), ((3, 0), json!(true)), "nothing is given while the files are checked again");
    assert_eq!(tasks.read(|service| (texts(service.rows()).len(), texts(service.given_rows()).len())), (0, 0), "the tasks of the solution went with it");
}

/// Covers TASKLIST-025: when the solution closes while its files are looked through, what that look found is never shown.
#[test]
fn ask_when_the_solution_closes_while_its_files_are_looked_through_should_never_show_their_tasks() {
    // Arrange
    let tasks = Tasks::new().expect("the service can be set up");
    let seen = tasks.watch(|service| texts(service.rows()));

    // Act
    tasks.context.update(|app| tasks.service.update(app, |service, context| service.ask(PERSON, context)));
    tasks.context.update(|app| tasks.solution.update(app, SolutionService::close));
    tasks.settle();

    // Assert
    assert!(!seen.borrow().is_empty(), "the service tells of its changes");
    assert!(seen.borrow().iter().all(Vec::is_empty), "{seen:?}");
    assert_eq!(entries_field(&tasks, "isLooking"), json!(false));
}

/// Covers TASKLIST-025: when every file is to be looked through anew, here because of other tokens, what the look before it found is never shown.
#[test]
fn look_again_when_every_file_is_looked_through_already_should_never_show_what_that_look_found() {
    // Arrange
    let tasks = Tasks::new().expect("the service can be set up");
    let priorities = |service: &TaskListService| service.rows().list().tasks().iter().map(|task| task.found.priority).collect::<Vec<_>>();
    let seen = tasks.watch(priorities);
    let urgent = serde_json::from_value(json!([{ "name": "TODO", "priority": "high" }])).expect("this is a list of tokens");

    // Act
    tasks.context.update(|app| tasks.service.update(app, |service, context| service.ask(PERSON, context)));
    tasks.context.update(|app| SettingsRegistry::set(app, &TOKENS_SETTING, urgent));
    tasks.settle();

    // Assert
    assert_eq!(tasks.read(priorities), [TaskPriority::High; 3]);
    assert!(seen.borrow().iter().flatten().all(|priority| *priority == TaskPriority::High), "{seen:?}");
}

/// Covers TASKLIST-025: a look that comes to its end leaves nothing behind for the next one, which goes by what the list knows then.
#[test]
fn finish_round_when_every_file_was_looked_through_should_forget_what_stopped_looks_had_finished() {
    // Arrange
    let tasks = Tasks::new().expect("the service can be set up");
    let finished = |service: &TaskListService| Arc::clone(&service.finished);
    let before = tasks.read(finished);

    // Act
    tasks.ask(PERSON);

    // Assert
    assert!(!Arc::ptr_eq(&before, &tasks.read(finished)));
    assert_eq!(tasks.read(|service| texts(service.rows()).len()), 3);
}

/// Covers TASKLIST-075: automation gives every task only while no file is left out and every file was checked since the folders changed last.
#[test]
fn gives_every_task_when_a_file_is_left_out_or_the_folders_have_changed_should_say_no() {
    // Arrange
    let with_a_file_outside = Tasks::new().expect("the service can be set up");
    let within_the_folder = Tasks::within_the_folder().expect("the service can be set up");
    with_a_file_outside.ask(PERSON);
    within_the_folder.ask(PERSON);

    // Act
    let once_looked = (with_a_file_outside.read(TaskListService::gives_every_task), within_the_folder.read(TaskListService::gives_every_task));
    within_the_folder.context.update(|app| within_the_folder.solution.update(app, SolutionService::close));
    let while_checked_again = within_the_folder.read(TaskListService::gives_every_task);
    within_the_folder.settle();

    // Assert
    assert_eq!(once_looked, (false, true), "a file outside the solution's folder is left out");
    assert!(!while_checked_again, "which files are open to agents is not known while their folders have changed");
    assert!(within_the_folder.read(TaskListService::gives_every_task), "every file was checked again");
}

/// Covers TASKLIST-074: a place of the window is recorded with the task given that was selected last, while it is selected, and with none otherwise.
/// Selecting a task that is not given changes nothing of it, unless that unselects the task.
#[test]
fn given_task_selected_last_when_a_person_selects_tasks_that_are_not_given_should_go_by_the_tasks_given_alone() {
    // Arrange
    let tasks = Tasks::new().expect("the service can be set up");
    tasks.ask(PERSON);
    let [first, hidden, last] = tasks.ids().expect("the window has the three tasks");
    let selected_last = || tasks.read(TaskListService::given_task_selected_last);
    let select = |id: u64, change: (SelectionChange, CommandOrigin)| {
        tasks.change(|service, context| service.select_task(id, change, context)).expect("the task is there for the one who selects it");
        selected_last()
    };

    // Act
    let with_nothing_selected = selected_last();
    let with_one_given = select(first, (SelectionChange::Only, PERSON));
    let with_another_added = select(hidden, (SelectionChange::Toggle, PERSON));
    let with_the_first_turned_off = select(first, (SelectionChange::Toggle, PERSON));
    let with_the_last = select(last, (SelectionChange::Only, AGENT));
    let with_only_another = select(hidden, (SelectionChange::Only, PERSON));
    tasks.context.update(|app| SettingsRegistry::set(app, &GROUPING_SETTING, TaskGrouping::NONE.with_toggled(GroupColumn::Project)));
    tasks.settle();
    tasks.change(|service, context| service.select_group("Alpha", (SelectionChange::Only, PERSON), context)).expect("the window has the group");

    // Assert
    assert_eq!((with_nothing_selected, with_one_given), (None, Some(first)));
    assert_eq!(with_another_added, Some(first), "a task that is not given is not recorded, and the one given stays");
    assert_eq!(with_the_first_turned_off, None, "the task given that was selected last is not selected any more");
    assert_eq!((with_the_last, with_only_another), (Some(last), None));
    assert_eq!(selected_last(), None, "the row of a group is no task");
}

/// Covers TASKLIST-065 and TASKLIST-072: for an agent the row to go on from is the row given that was selected or turned around last, while a row
/// given is selected. What a person does with a row that is not given changes it only by unselecting the rows given.
#[test]
fn current_position_when_a_person_turns_a_row_that_is_not_given_should_stay_for_an_agent_where_it_was() {
    // Arrange
    let tasks = Tasks::new().expect("the service can be set up");
    tasks.ask(PERSON);
    let [first, hidden, last] = tasks.ids().expect("the window has the three tasks");
    let positions = || tasks.read(|service| (service.current_position(AGENT), service.current_position(PERSON)));
    let select = |id: u64, change: SelectionChange| {
        tasks.change(|service, context| service.select_task(id, (change, PERSON), context)).expect("the window has the task");
        positions()
    };

    // Act
    let with_nothing_selected = positions();
    let with_the_last = select(last, SelectionChange::Only);
    let with_another_added = select(hidden, SelectionChange::Toggle);
    let with_the_first_added = select(first, SelectionChange::Toggle);
    let with_the_first_turned_off = select(first, SelectionChange::Toggle);
    let with_only_another = select(hidden, SelectionChange::Only);

    // Assert
    assert_eq!((with_nothing_selected, with_the_last), ((None, None), (Some(1), Some(2))));
    assert_eq!(with_another_added, (Some(1), Some(1)), "the agent goes on from the last task, and the person from the one between");
    assert_eq!((with_the_first_added, with_the_first_turned_off), ((Some(0), Some(0)), (Some(0), Some(0))), "a row that was turned around counts");
    assert_eq!(with_only_another, (None, Some(1)), "no row given is selected any more");
}

/// Returns what a round comes to that looks through the open document `Edited.cs` with `text` again, beside a document that stays as it is, and the rows
/// before it, of which the one that the round is given has the text `// TODO: one`. `is_view_same` says whether the user still sees the same.
fn round_after(text: &str, is_view_same: bool) -> (TaskRows, RoundResult) {
    let context = TestAppContext::single();
    let edited = Path::new("nowhere").join("Edited.cs");
    let document =
        |path: &Path, written: &str, version: u64| OpenDocument { path: path.to_path_buf(), text: Some(TextSnapshot::new(written, TextVersion::new(version))) };
    context.update(|app| register_language(app, commented_language()));
    let scan = |files: ScannedFiles, (written, version): (&str, u64), known: &Arc<FileRecords>| TaskScan {
        files,
        documents: vec![document(&edited, written, version), document(&Path::new("nowhere").join("Other.cs"), "// TODO: other\n", 1)],
        first_edit: 0,
        known: Arc::clone(known),
        finder: Arc::new(TokenFinder::new(&TaskTokens::DEFAULT, 0)),
        detection: EncodingDetection::default(),
        providers: context.read(StructureProviders::now),
        agents: context.read(FileAccess::now),
        reads_everything: true,
        ids: Arc::default(),
        is_stopped: Arc::default(),
        finished: Arc::default(),
    };
    let view = || ChosenView {
        scope: ListScope::EntireSolution,
        documents: Vec::new(),
        tree: None,
        search: String::new(),
        shown_columns: vec![TaskColumn::Description],
        sorting: None,
        grouping: TaskGrouping::NONE,
        collapsed: Arc::default(),
    };
    let nothing = (TaskRows::default(), TaskRows::default());
    let first = RoundResult::of(Some(scan(ScannedFiles::Everything(None), ("// TODO: one\nint a;\n", 1), &Arc::default())), view(), nothing, (false, 0))
        .expect("nothing stops the look");
    let rows = TaskRows::new(first.lists.everything, first.arrangement, Arc::default());
    let known = Arc::new(first.records.unwrap_or_default());
    let again = scan(ScannedFiles::Files(vec![edited.clone()]), (text, 2), &known);
    let done = RoundResult::of(Some(again), view(), (rows.clone(), rows.clone()), (is_view_same, 0)).expect("nothing stops the look");
    (rows, done)
}

/// Covers TASKLIST-024: while the tasks of an edited document stay as they are, the list is not worked out again, and neither are its rows unless the user
/// chose to see something else.
#[test]
fn of_when_the_tasks_of_the_edited_document_stay_should_keep_the_list_and_its_rows() {
    for is_view_same in [true, false] {
        // Act
        let (before, done) = round_after("// TODO: one\nint another;\n", is_view_same);

        // Assert
        assert!(Arc::ptr_eq(before.list(), &done.lists.everything) && Arc::ptr_eq(before.list(), &done.lists.given), "{is_view_same}");
        assert_eq!(Arc::ptr_eq(before.arrangement(), &done.arrangement), is_view_same);
        assert!(done.records.is_some() && done.given_arrangement.is_none(), "{is_view_same}");
    }
}

/// Covers TASKLIST-024 and TASKLIST-021: a task of the edited document that says something else, stands elsewhere, came or went is in the new list.
#[test]
fn of_when_a_task_of_the_edited_document_changes_should_work_out_the_list_again() {
    let cases: [(&str, &[(&str, u32)]); 4] = [
        ("// TODO: two\nint a;\n", &[("TODO: two", 1), ("TODO: other", 1)]),
        ("\n// TODO: one\nint a;\n", &[("TODO: one", 2), ("TODO: other", 1)]),
        ("// TODO: one\n// HACK: new\n", &[("TODO: one", 1), ("HACK: new", 2), ("TODO: other", 1)]),
        ("int a;\n", &[("TODO: other", 1)]),
    ];
    for (text, expected) in cases {
        // Act
        let (_, done) = round_after(text, true);

        // Assert
        let rows = TaskRows::new(done.lists.everything, done.arrangement, Arc::default());
        let found: Vec<(&str, u32)> = rows.tasks_beside(None, true).map(|(task, place)| (&*task.found.description, place.line)).collect();
        assert_eq!(found, expected, "{text:?}");
    }
}
