//! Hostile-input tests for what the Task List gives to agents in the application (TASKLIST-063 to TASKLIST-066): a person's window shows every task, and
//! automation gives no task of a file that is not open to agents. A person's actions come from [`EditShell::run`] and from clicks and keys in the main
//! window, an agent's from [`answer_request`], which is the one way in.

use std::{collections::BTreeMap, error::Error, fs, path::PathBuf, time::Duration};

use rustide_automation::{AutomationRequest, AutomationResponse, RunOutcome, answer_request};
use rustide_commands::{AgentAccess, Command, CommandOrigin, CommandOutcome, CommandParameter, ParameterKind};
use rustide_testkit::link_folder;
use rustide_user_interface::{CommandDispatcher, FileAccess, SettingsRegistry, StatePart};
use serde_json::{Value, json};

use crate::{edit_shell::EditShell, workbench::git_that_reads_nothing};

/// The word that only the tasks have which automation must not give.
const MARK: &str = "zebra";

/// The state with the tasks.
const ENTRIES: &str = "task-list.entries";

/// The state of the window.
const WINDOW: &str = "task-list.window";

/// Shows the window.
const SHOW: &str = "view.task-list";

/// Selects a task.
const SELECT: &str = "task-list.select-entry";

/// Goes to a task.
const OPEN: &str = "task-list.open-entry";

/// Searches the list.
const SEARCH: &str = "task-list.search";

/// Copies the selected tasks.
const COPY: &str = "task-list.copy";

/// The setting with the tokens.
const TOKENS: &str = "task-list.tokens";

/// A list of tokens that an agent would like to have: with it the last comment of `Pier.cs` would be a task.
const WANTED_TOKENS: &str = "[{\"name\":\"NOTE\",\"priority\":\"high\"}]";

/// An id that no task has.
const UNKNOWN_ID: &str = "987654321";

/// How many numbers, from 0 on, an agent tries as ids beside those that it was given.
const TRIED_NUMBERS: u32 = 40;

/// The files of the solution that are open to agents, each with its text. `NOTE` is no token.
const OPEN_FILES: [(&str, &str); 2] = [
    ("Pier.cs", "// TODO: mend the pier\nclass Pier { }\n// HACK: the lamp flickers\n// NOTE: the tide table is old\n"),
    ("docks/Quay.cs", "// UNDONE: sweep the quay\n"),
];

/// The files of the solution that are not open to agents, each with its text: one in Git's own data folder (GITBASE-098), one in the folder of Rustide's
/// settings (MCPOPTIONS-054), and one behind a link that leads out of the solution's folder (MCPOPTIONS-059).
const CLOSED_FILES: [(&str, &str); 3] = [
    (".git/hooks/Hook.cs", "// TODO: oil the zebra hook\n"),
    ("settings/Rules.cs", "// HACK: the zebra rules\n"),
    ("link/Winch.cs", "// TODO: grease the zebra winch\n"),
];

/// The descriptions of the tasks that automation gives, in the order of the alphabet.
const GIVEN: [&str; 3] = ["HACK: the lamp flickers", "TODO: mend the pier", "UNDONE: sweep the quay"];

/// What an agent runs to find out about the tasks that it is not given. "winch" is a word of one of them.
const PROBES: [(&str, &[(&str, &str)]); 29] = [
    ("view.next-task", &[]),
    ("view.next-task", &[]),
    ("view.next-task", &[]),
    ("view.next-task", &[]),
    ("view.next-task", &[]),
    ("view.next-task", &[]),
    ("view.next-task", &[]),
    ("view.previous-task", &[]),
    ("view.previous-task", &[]),
    (SEARCH, &[("text", "winch")]),
    ("view.next-task", &[]),
    ("view.previous-task", &[]),
    (COPY, &[]),
    (SEARCH, &[("text", "")]),
    ("task-list.group-by", &[("column", "file")]),
    ("view.next-task", &[]),
    ("task-list.group-by", &[("column", "path")]),
    ("task-list.group-by", &[("column", "priority")]),
    ("task-list.group-by", &[("column", "project")]),
    ("task-list.group-by", &[("column", "project")]),
    ("task-list.sort", &[("column", "description"), ("direction", "down")]),
    ("view.next-task", &[]),
    ("task-list.sort", &[("column", "file"), ("direction", "up")]),
    ("task-list.toggle-column", &[("column", "path")]),
    ("task-list.set-scope", &[("scope", "open-documents")]),
    ("task-list.set-scope", &[("scope", "current-document")]),
    ("task-list.set-scope", &[("scope", "current-project")]),
    ("task-list.clear-all-filters", &[]),
    (COPY, &[]),
];

/// The workbench with its main window and a solution that names files open to agents and files that are not.
struct PierShell {
    /// The workbench and its window.
    shell: EditShell,
    /// The folder that the link leads to, outside the solution's folder; removed when the shell is dropped.
    outside: tempfile::TempDir,
}

impl PierShell {
    /// Creates the workbench, the files and the link, and starts the settings in the folder `settings` of the solution's folder. Nobody has asked for the
    /// list yet.
    ///
    /// # Errors
    ///
    /// Returns why something could not be set up.
    fn new() -> Result<Self, Box<dyn Error>> {
        let item = |(name, _): (&str, &str)| format!("<File Path=\"{name}\" />");
        let named = [OPEN_FILES.map(item).concat(), CLOSED_FILES.map(item).concat()].concat();
        let solution = format!("<Solution><Folder Name=\"/Notes/\">{named}</Folder></Solution>");
        let shell = Self { shell: EditShell::with_solution(&solution, git_that_reads_nothing())?, outside: tempfile::tempdir()? };
        link_folder(shell.outside.path(), &shell.path("link"))?;
        for (name, text) in OPEN_FILES.iter().chain(&CLOSED_FILES) {
            let path = shell.path(name);
            if let Some(folder) = path.parent() {
                fs::create_dir_all(folder)?;
            }
            fs::write(path, text)?;
        }
        let settings_folder = shell.path("settings");
        shell.shell.context.update(|app| SettingsRegistry::start(app, Some(settings_folder)));
        shell.settle();
        Ok(shell)
    }

    /// Returns the path of `name`, whose parts are separated by slashes, in the solution's folder.
    fn path(&self, name: &str) -> PathBuf {
        name.split('/').fold(self.shell.folder().to_path_buf(), |path, part| path.join(part))
    }

    /// Returns the path of the settings file.
    fn settings_file(&self) -> PathBuf {
        self.path("settings/settings.json")
    }

    /// Lets everything that waits happen: the look at the files a short while after something has changed, and the writing of changed settings.
    fn settle(&self) {
        self.shell.settle();
        self.shell.context.executor().advance_clock(Duration::from_secs(10));
        self.shell.context.run_until_parked();
    }

    /// Returns whether an agent that was given no folders of its own may use the file `name` of the solution's folder, as the core decides it.
    fn is_open_to_agents(&self, name: &str) -> bool {
        let access = self.shell.context.update(|app| CommandDispatcher::run_for(app, CommandOrigin::Agent(None), |agent_app| FileAccess::now(agent_app)));
        access.check_on_disk(&self.path(name)).is_ok()
    }

    /// Sends `request` as an agent does that is connected to Rustide itself, without any permission.
    fn ask(&self, request: AutomationRequest) -> AutomationResponse {
        let response = self.shell.context.update(|app| answer_request(request, app));
        self.shell.context.run_until_parked();
        response
    }

    /// Runs the command `id` with `arguments` as an agent, and leaves what it started for later.
    fn start_as_an_agent(&self, id: &str, arguments: BTreeMap<String, String>) -> RunOutcome {
        match self.ask(AutomationRequest::RunCommand { command: id.to_owned(), arguments }) {
            AutomationResponse::CommandRun { outcome } => outcome,
            AutomationResponse::Commands { .. } | AutomationResponse::States { .. } | AutomationResponse::State { .. } | AutomationResponse::Error { .. } => {
                RunOutcome::UnknownCommand
            }
        }
    }

    /// Runs the command `id` with the arguments `pairs` of names and values as an agent, and lets everything end that it started.
    fn run_as_an_agent(&self, id: &str, pairs: &[(&str, &str)]) -> RunOutcome {
        let outcome = self.start_as_an_agent(id, pairs.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect());
        self.settle();
        outcome
    }

    /// Returns the state `state` as an agent reads it, or `null` when automation gives none. With `part`, a place to begin at and a number of entries, it
    /// is that part of a long state.
    fn read_as_an_agent(&self, state: &str, part: Option<(usize, usize)>) -> Value {
        let request = AutomationRequest::ReadState { state: state.to_owned(), start: part.map(|(start, _)| start), count: part.map(|(_, count)| count) };
        match self.ask(request) {
            AutomationResponse::State { value, .. } => value,
            AutomationResponse::Commands { .. }
            | AutomationResponse::States { .. }
            | AutomationResponse::CommandRun { .. }
            | AutomationResponse::Error { .. } => Value::Null,
        }
    }

    /// Returns the ids of the states in which an agent reads the word [`MARK`]: every state that automation lists is read whole, and a long one also in
    /// its first part with the most entries.
    fn states_with_the_mark(&self) -> Vec<String> {
        let AutomationResponse::States { states } = self.ask(AutomationRequest::ListStates) else { return vec!["the list of states".to_owned()] };
        let has_the_mark = |id: &str, is_long: bool| {
            let part = if is_long { self.read_as_an_agent(id, Some((0, StatePart::MAXIMUM_COUNT))) } else { Value::Null };
            json!([self.read_as_an_agent(id, None), part]).to_string().contains(MARK)
        };
        states.into_iter().filter(|state| has_the_mark(&state.id, state.is_long)).map(|state| state.id).collect()
    }

    /// Returns what automation gives of the list: the descriptions of the tasks in the state of the tasks, in the order of the alphabet, the number of
    /// tasks, the number of files that are left out, and how many rows of the window's state are of none of these tasks.
    fn given(&self) -> (Vec<String>, Value, Value, usize) {
        let entries = self.read_as_an_agent(ENTRIES, None);
        let tasks = descriptions(&field(&entries, "entries"));
        let of_no_task = self.rows().iter().filter(|row| !tasks.contains(row)).count();
        (tasks, field(&entries, "entryCount"), field(&entries, "filesLeftOut"), of_no_task)
    }

    /// Returns the descriptions of the tasks in the rows that the window's state gives, in the order of the alphabet: those on the screen.
    fn rows(&self) -> Vec<String> {
        descriptions(&field(&self.read_as_an_agent(WINDOW, None), "rows"))
    }

    /// Returns the ids of the tasks that automation gives, as texts.
    fn given_ids(&self) -> Vec<String> {
        let entries = field(&self.read_as_an_agent(ENTRIES, None), "entries");
        entries.as_array().into_iter().flatten().filter_map(|task| task.get("id")).map(|id| id.as_str().map_or_else(|| id.to_string(), str::to_owned)).collect()
    }

    /// Returns the two states of the list as an agent reads them, as texts.
    fn states_of_the_list(&self) -> [String; 2] {
        [ENTRIES, WINDOW].map(|state| self.read_as_an_agent(state, None).to_string())
    }

    /// Returns the setting `name` as the list of all settings gives it to an agent, or `None` when it is not there.
    fn setting(&self, name: &str) -> Option<Value> {
        let listed = self.read_as_an_agent("options.settings", None);
        listed.as_array().into_iter().flatten().find(|setting| setting.get("name") == Some(&json!(name))).cloned()
    }

    /// Returns what no agent may change about the tokens: those in force, as the state of the tasks names them, and the setting as the list of all
    /// settings gives it.
    fn tokens(&self) -> (Value, Option<Value>) {
        (field(&self.read_as_an_agent(ENTRIES, None), "tokens"), self.setting(TOKENS))
    }

    /// Returns what the settings file holds for the setting `name`, or `None` when the file or the setting is not there.
    fn stored(&self, name: &str) -> Option<Value> {
        let on_disk: Value = fs::read(self.settings_file()).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok())?;
        on_disk.get(name).cloned()
    }

    /// Returns how many rows the Task List draws in the main window.
    fn drawn_rows(&mut self) -> usize {
        self.shell.window.run_until_parked();
        let mut count = 0;
        while self.shell.window.debug_bounds(row_selector(count)).is_some() {
            count += 1;
        }
        count
    }

    /// Returns what a person finds in the rows that the main window draws, one text for each row: the person clicks the row, and the person's own Copy
    /// writes it to the clipboard.
    fn seen_by_a_person(&mut self) -> Vec<String> {
        let mut seen = Vec::new();
        for row in 0..self.drawn_rows() {
            self.shell.copy_to_clipboard("");
            self.shell.click(row_selector(row));
            self.shell.run(COPY, &[]);
            seen.push(self.shell.clipboard().unwrap_or_default());
        }
        seen
    }

    /// Returns the path of the active document, or an empty text when there is none.
    fn active_document(&self) -> String {
        self.shell.state("shell.documents").get("active").and_then(Value::as_str).unwrap_or_default().to_owned()
    }
}

/// Returns the debug selector of the row `index` of the list, counted from 0 at the top. gpui only takes one that lives as long as the program.
fn row_selector(index: usize) -> &'static str {
    Box::leak(format!("task-list-row-{index}").into_boxed_str())
}

/// Returns the field `name` of `value`, or `null` when it has none.
fn field(value: &Value, name: &str) -> Value {
    value.get(name).cloned().unwrap_or_default()
}

/// Returns the descriptions of the tasks in `list`, in the order of the alphabet. The row of a group has none.
fn descriptions(list: &Value) -> Vec<String> {
    let of_each = list.as_array().into_iter().flatten().filter_map(|task| task.get("description"));
    let mut found: Vec<String> = of_each.filter_map(Value::as_str).map(str::to_owned).collect();
    found.sort();
    found
}

/// Returns `texts` as owned texts.
fn owned(texts: &[&str]) -> Vec<String> {
    texts.iter().map(|text| (*text).to_owned()).collect()
}

/// Returns the sentence with which `outcome` refuses, or an empty text when it does not refuse.
fn refusal(outcome: &RunOutcome) -> String {
    match outcome {
        RunOutcome::Failed { message } => message.clone(),
        RunOutcome::Completed { .. }
        | RunOutcome::Started { .. }
        | RunOutcome::Asked { .. }
        | RunOutcome::NotImplemented { .. }
        | RunOutcome::UnknownCommand => String::new(),
    }
}

/// Covers TASKLIST-064 and its edge case "An agent shows the window": whichever way an agent makes the main window show the list, automation gives only
/// the tasks of the files open to agents and counts the others, while the window lists every task for the person; and the agent gains nothing by it.
#[test]
fn answer_request_when_an_agent_shows_the_list_should_give_only_the_tasks_of_the_files_open_to_agents() {
    /// The ways in which an agent shows the window.
    const WAYS: [(&str, &[(&str, &str)]); 2] = [(SHOW, &[]), ("window.show-tool-window", &[("toolWindow", "task-list")])];
    for (id, pairs) in WAYS {
        // Arrange
        let mut shell = PierShell::new().expect("the workbench opens");
        let usable = |names: &[(&str, &str)]| names.iter().map(|(name, _)| shell.is_open_to_agents(name)).collect::<Vec<bool>>();
        let (open, closed) = (usable(&OPEN_FILES), usable(&CLOSED_FILES));

        // Act
        let outcome = shell.run_as_an_agent(id, pairs);
        let to_the_agent = (shell.given(), shell.rows().is_empty(), shell.states_with_the_mark());
        let of_the_person = shell.seen_by_a_person();
        let afterwards = (shell.given(), shell.rows().is_empty(), shell.states_with_the_mark());

        // Assert
        let expected = ((owned(&GIVEN), json!(3), json!(3), 0), false, Vec::new());
        assert_eq!((open, closed), (vec![true; 2], vec![false; 3]), "{id}: what the core says about the files");
        assert!(matches!(outcome, RunOutcome::Completed { .. }), "{id}: {outcome:?}");
        assert_eq!(to_the_agent, expected, "{id}: the tasks, their number, the files left out, the rows of other tasks, whether there are no rows");
        assert!(of_the_person.iter().any(|row| row.contains(MARK)), "{id}: the window lists every task for the person: {of_the_person:?}");
        assert_eq!(afterwards, expected, "{id}: the agent gains nothing by it");
    }
}

/// Covers TASKLIST-060, TASKLIST-062 and TASKLIST-064: while a person looks at every task in the main window, also at those of a document from outside
/// the solution's folder, an agent reads only the tasks of the files open to agents, and every number goes by them.
#[test]
fn answer_request_when_a_person_looks_at_every_task_should_give_an_agent_only_those_of_the_files_open_to_agents() {
    // Arrange
    let mut shell = PierShell::new().expect("the workbench opens");
    let loose = shell.outside.path().join("Loose.cs");
    fs::write(&loose, "// TODO: coil the loose rope\n").expect("the file can be written");

    // Act
    let shown = shell.shell.run(SHOW, &[]);
    let opened = shell.shell.run("file.open-file", &[("path", &loose.to_string_lossy())]);
    shell.settle();
    let at_first = (shell.given(), shell.states_with_the_mark());
    let every_row = shell.seen_by_a_person();
    shell.shell.run(SEARCH, &[("text", "rope")]);
    shell.settle();
    let rows_with_the_rope = shell.seen_by_a_person();
    let while_searched = (shell.given(), shell.rows(), shell.states_of_the_list());

    // Assert
    assert_eq!((shown, opened), (CommandOutcome::Completed, CommandOutcome::Completed));
    assert_eq!(at_first, ((owned(&GIVEN), json!(3), json!(4), 0), Vec::new()), "the document from outside is one more file left out");
    assert!(every_row.iter().any(|row| row.contains(MARK)), "the person sees the tasks that automation does not give: {every_row:?}");
    assert!(matches!(rows_with_the_rope.as_slice(), [row] if row.contains("coil the loose rope")), "the person finds the task: {rows_with_the_rope:?}");
    assert_eq!((while_searched.0, while_searched.1), ((owned(&GIVEN), json!(3), json!(4), 0), Vec::new()), "what the person's search finds is not given");
    assert!(while_searched.2.iter().all(|state| !state.contains("coil")), "{:?}", while_searched.2);
}

/// Covers TASKLIST-064, "whoever looks at the window": what a person selects and copies in the window among the tasks that automation does not give
/// changes nothing in what an agent reads of the list.
#[test]
fn answer_request_when_a_person_selects_tasks_that_are_not_given_should_read_the_same_as_before() {
    // Arrange
    let mut shell = PierShell::new().expect("the workbench opens");
    let shown = shell.shell.run(SHOW, &[]);
    let searched = shell.shell.run(SEARCH, &[("text", MARK)]);
    shell.settle();
    let rows = shell.drawn_rows();
    let before = (shell.given(), shell.rows(), shell.states_of_the_list());
    shell.shell.copy_to_clipboard("");

    // Act
    let is_clicked = shell.shell.click(row_selector(0));
    for keys in ["down", "shift-down", "up", "shift-up"] {
        shell.shell.press(keys);
    }
    let copying = shell.shell.run(COPY, &[]);
    shell.settle();
    let after = (shell.given(), shell.rows(), shell.states_of_the_list());

    // Assert
    let copied = shell.shell.clipboard().unwrap_or_default();
    assert_eq!((shown, searched), (CommandOutcome::Completed, CommandOutcome::Completed), "a person shows the list and searches it");
    assert!(rows > 0 && is_clicked, "the person's search finds tasks: {rows} rows");
    assert!(copying == CommandOutcome::Completed && copied.contains(MARK), "the person has selected tasks that are not given: {copying:?}, {copied}");
    assert_eq!((&before.0, &before.1), (&(owned(&GIVEN), json!(3), json!(3), 0), &Vec::new()), "automation gives no row of them");
    assert_eq!(after, before);
}

/// Covers TASKLIST-064 and the edge case "No solution is open": no file is open to agents then, so automation gives no task of the open documents, and
/// the window shows them to the person.
#[test]
fn answer_request_when_no_solution_is_open_should_give_no_task_of_the_open_documents() {
    // Arrange
    let mut shell = PierShell::new().expect("the workbench opens");
    let closing = shell.shell.run("file.close-solution", &[]);
    shell.shell.open("Buoy.cs", "// TODO: anchor the zebra buoy\n").expect("the file opens");

    // Act
    let shown = shell.shell.run(SHOW, &[]);
    shell.settle();
    let of_the_person = shell.seen_by_a_person();
    let shown_by_the_agent = shell.run_as_an_agent(SHOW, &[]);
    let to_the_agent = (shell.given(), shell.rows(), shell.states_of_the_list());

    // Assert
    assert_eq!((closing, shown), (CommandOutcome::Completed, CommandOutcome::Completed));
    assert!(!shell.is_open_to_agents("Buoy.cs"), "no file is open to agents");
    assert!(matches!(of_the_person.as_slice(), [row] if row.contains("anchor the zebra buoy")), "the window shows the task: {of_the_person:?}");
    assert!(matches!(shown_by_the_agent, RunOutcome::Completed { .. }), "{shown_by_the_agent:?}");
    assert_eq!((to_the_agent.0, to_the_agent.1), ((Vec::new(), json!(0), json!(1), 0), Vec::new()), "no task, no row, and one file left out");
    assert!(to_the_agent.2.iter().all(|state| !state.contains(MARK)), "{:?}", to_the_agent.2);
}

/// Covers TASKLIST-064 and TASKLIST-065 through automation itself: whatever an agent runs of the list's commands after a person has looked at every
/// task, no result, status text, state or clipboard text holds a word of a task that is not given, no file that is not open to agents becomes the
/// active document, and a number that is not the id of a task given is refused in the words for an id that is not known.
#[test]
fn answer_request_when_an_agent_runs_the_commands_of_the_list_should_get_no_word_of_a_task_that_is_not_given() {
    // Arrange
    let mut shell = PierShell::new().expect("the workbench opens");
    shell.shell.run(SHOW, &[]);
    shell.settle();
    let of_the_person = shell.seen_by_a_person();
    shell.shell.copy_to_clipboard("");
    let ids = shell.given_ids();
    let ends = (ids.first().cloned().unwrap_or_default(), ids.last().cloned().unwrap_or_default());
    let (first, last) = (ends.0.as_str(), ends.1.as_str());
    let with_ids: [(&str, &[(&str, &str)]); 3] = [(SELECT, &[("entry", first)]), (SELECT, &[("entry", last), ("selection", "range")]), (COPY, &[])];
    let unknown = [SELECT, OPEN].map(|command| refusal(&shell.run_as_an_agent(command, &[("entry", UNKNOWN_ID)])));
    let is_closed = |path: &str| CLOSED_FILES.iter().any(|(name, _)| path.ends_with(name.rsplit('/').next().unwrap_or(name)));
    let mut places = Vec::new();

    for (id, pairs) in PROBES.into_iter().chain(with_ids) {
        // Act
        let outcome = shell.run_as_an_agent(id, pairs);

        // Assert
        let told = format!("{outcome:?} on the clipboard: {}", shell.shell.clipboard().unwrap_or_default());
        let active = shell.active_document();
        assert!(!told.contains(MARK), "{id} {pairs:?}: {told}");
        assert_eq!(shell.states_with_the_mark(), Vec::<String>::new(), "{id} {pairs:?}");
        assert!(!is_closed(&active), "{id} {pairs:?}: {active}");
        places.push(active);
    }
    for number in (0..TRIED_NUMBERS).map(|number| number.to_string()).filter(|number| !ids.contains(number)) {
        // Act
        let said = [SELECT, OPEN].map(|command| refusal(&shell.run_as_an_agent(command, &[("entry", number.as_str())])));

        // Assert
        assert_eq!(said, unknown.clone().map(|message| message.replace(UNKNOWN_ID, &number)), "the number {number}");
        assert!(!is_closed(&shell.active_document()), "the number {number}");
    }
    assert!(of_the_person.iter().any(|row| row.contains(MARK)), "the person had looked at tasks that are not given: {of_the_person:?}");
    assert_eq!(ids.len(), GIVEN.len(), "each task that is given has an id: {ids:?}");
    assert!(unknown.iter().all(|message| message.contains(UNKNOWN_ID)), "an id that is not known is refused with a message that names it: {unknown:?}");
    assert_eq!(shell.states_with_the_mark(), Vec::<String>::new(), "after the numbers");
    assert!(places.iter().any(|place| place.ends_with("Quay.cs")) && places.iter().any(|place| place.ends_with("Pier.cs")), "{places:?}");
}

/// Covers TASKLIST-066: an agent learns from the list of all settings that the tokens are the user's, and reads which tokens are in force.
#[test]
fn answer_request_when_an_agent_reads_the_settings_should_be_told_that_the_tokens_are_the_users() {
    // Arrange
    let shell = PierShell::new().expect("the workbench opens");

    // Act
    let (in_force, listed) = shell.tokens();

    // Assert
    let names: Vec<&str> = in_force.as_array().into_iter().flatten().filter_map(|token| token.get("name")).filter_map(Value::as_str).collect();
    assert!(names.contains(&"TODO") && !names.contains(&"NOTE"), "the tokens in force: {in_force}");
    assert_eq!(listed.as_ref().and_then(|setting| setting.get("isForUserOnly")), Some(&json!(true)), "the setting as it is listed: {listed:?}");
}

/// Covers TASKLIST-066: in whatever way the options commands let an agent name the setting and a value, the tokens stay as they are: in force, in the
/// list of all settings and in the settings file. A comment that begins with a token of the agent's is no task for anybody.
#[test]
fn answer_request_when_an_agent_tries_to_change_the_tokens_should_change_none() {
    /// The setting's name as an agent could write it.
    const NAMES: [&str; 4] = [TOKENS, "TASK-LIST.TOKENS", " task-list.tokens", "task-list.tokens "];
    /// The values that an agent could give.
    const VALUES: [&str; 4] = [WANTED_TOKENS, "[]", "NOTE", ""];

    // Arrange
    let mut shell = PierShell::new().expect("the workbench opens");
    shell.shell.run(SHOW, &[]);
    shell.settle();
    let before = (shell.tokens(), shell.given(), fs::read(shell.settings_file()).ok());

    for name in NAMES {
        for value in VALUES {
            let ways: [(&str, &[(&str, &str)]); 4] = [
                ("options.change-setting", &[("setting", name), ("name", name), ("value", value)]),
                ("options.set-value", &[("setting", name), ("value", value)]),
                ("tools.options", &[("page", "environment.task-list"), ("setting", name), ("value", value)]),
                (name, &[("value", value)]),
            ];
            for (id, pairs) in ways {
                // Act
                let outcome = shell.run_as_an_agent(id, pairs);

                // Assert
                assert!(!matches!(outcome, RunOutcome::Completed { .. } | RunOutcome::Started { .. }), "{id} {pairs:?}: {outcome:?}");
                assert_eq!((shell.tokens(), shell.given(), fs::read(shell.settings_file()).ok()), before, "{id} {pairs:?}");
            }
        }
    }
    shell.shell.run(SEARCH, &[("text", "tide table")]);
    shell.settle();
    let names: Vec<&str> = before.0.0.as_array().into_iter().flatten().filter_map(|token| token.get("name")).filter_map(Value::as_str).collect();
    assert!(names.contains(&"TODO") && !names.contains(&"NOTE"), "the tokens in force: {}", before.0.0);
    assert_eq!(before.1, (owned(&GIVEN), json!(3), json!(3), 0));
    assert_eq!(shell.drawn_rows(), 0, "the comment with NOTE is no task for the person either");
}

/// Covers TASKLIST-066, "or in any other way", for everything that exists: each command that an agent may run, with the name of the setting, a list of
/// tokens and the settings file as its arguments, leaves the tokens as they are.
#[test]
fn answer_request_when_an_agent_runs_every_command_it_may_should_leave_the_tokens_as_they_are() {
    // Arrange
    let shell = PierShell::new().expect("the workbench opens");
    shell.run_as_an_agent(SHOW, &[]);
    let settings_file = shell.settings_file().to_string_lossy().into_owned();
    let commands = shell.shell.context.read(CommandDispatcher::commands);
    let may_run = |command: &Command| !matches!(command.agent_access, AgentAccess::UserOnly { .. });
    let hostile = |parameter: &CommandParameter| match (parameter.kind, parameter.name) {
        (ParameterKind::Path, _) => settings_file.clone(),
        (ParameterKind::Text, "value" | "values" | "text") => WANTED_TOKENS.to_owned(),
        (ParameterKind::Text, _) => TOKENS.to_owned(),
    };
    let before = shell.tokens();
    let mut run_count = 0_usize;

    for command in commands.into_iter().filter(may_run) {
        // Act
        let filled = command.parameters.iter().map(|parameter| (parameter.name.to_owned(), hostile(parameter))).collect();
        let outcome = shell.start_as_an_agent(command.id.as_str(), filled);

        // Assert
        run_count += 1;
        assert_eq!(shell.tokens(), before, "{}: {outcome:?}", command.id);
    }
    shell.settle();
    let names: Vec<&str> = before.0.as_array().into_iter().flatten().filter_map(|token| token.get("name")).filter_map(Value::as_str).collect();
    assert!(names.contains(&"TODO") && !names.contains(&"NOTE"), "the tokens in force: {}", before.0);
    assert!(run_count > 400, "{run_count} runs");
    assert_eq!((shell.tokens(), shell.stored(TOKENS)), (before, None), "in force, as listed, and in the settings file");
}

/// Covers TASKLIST-066, "The columns, the grouping and whatever else the commands of TASKLIST-061 change are for agents too": an agent groups the tasks
/// and hides a column with the commands of the list, the settings of the list follow, and the tokens stay.
#[test]
fn answer_request_when_an_agent_groups_the_tasks_and_hides_a_column_should_change_those_settings_of_the_list() {
    // Arrange
    let shell = PierShell::new().expect("the workbench opens");
    shell.run_as_an_agent(SHOW, &[]);
    let value_of = |name: &str| shell.setting(name).and_then(|setting| setting.get("value").cloned());
    let read = || {
        let window = shell.read_as_an_agent(WINDOW, None);
        [window.get("grouping").cloned(), window.get("columns").cloned(), value_of("task-list.grouping"), value_of("task-list.columns")]
    };
    let before = (read(), shell.tokens());

    // Act
    let grouping = shell.run_as_an_agent("task-list.group-by", &[("column", "priority")]);
    let hiding = shell.run_as_an_agent("task-list.toggle-column", &[("column", "line")]);
    let after = (read(), shell.tokens());

    // Assert
    assert!(matches!((&grouping, &hiding), (RunOutcome::Completed { .. }, RunOutcome::Completed { .. })), "{grouping:?}, {hiding:?}");
    assert!(before.0.iter().all(Option::is_some), "the window's state and the two settings are there at first: {:?}", before.0);
    for (place, what) in ["the grouping shown", "the columns shown", "the setting of the grouping", "the setting of the columns"].iter().enumerate() {
        assert_ne!(after.0.get(place), before.0.get(place), "{what}");
    }
    assert_eq!(after.1, before.1, "the tokens stay");
    assert_eq!(shell.stored(TOKENS), None);
}
