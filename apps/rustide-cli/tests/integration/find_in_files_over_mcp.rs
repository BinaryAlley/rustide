//! Behavior tests of AGENTS.md rules 62 and 63 for Find in Files: an agent searches, reads what was found in parts, goes to it and stops a search, through MCP
//! alone, and stays within the folders it may use (FINDFILES-061 to FINDFILES-063).

use std::{
    fs,
    path::PathBuf,
    thread,
    time::{Duration, Instant},
};

use gpui::{App, TestAppContext};
use rustide::{Workbench, main_window_bounds, open_main_window};
use rustide_automation::{ChannelAutomationClient, start_automation};
use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_user_interface::{
    CommandDispatcher, StateRegistry,
    fixtures::{expect_other_threads, with_mcp_on},
};
use rustide_workspace::{HostLaunchOptions, fixtures::SolutionOnDisk};
use serde_json::{Value, json};

use crate::workbench_over_mcp::{git_that_reads_nothing, mcp_session, tool_call, tool_result};

/// The tool that starts a search.
pub(crate) const FIND_ALL: &str = "command_find-in-files_find-all";

/// The tool that reads the results.
const RESULTS: &str = "state_find-in-files_results";

/// How long a test waits for something that has to happen: longer than the slowest computer needs.
const WAIT_LIMIT: Duration = Duration::from_secs(120);

/// A workbench in which a person works, with an agent connected to it.
pub(crate) struct SharedWorkbench {
    /// The application.
    pub(crate) context: TestAppContext,
    /// The agent's connection.
    client: ChannelAutomationClient,
    /// What is in the application.
    workbench: Workbench,
    /// The folders the agent's server was given, besides the folder of the open solution.
    allowed_folders: Vec<PathBuf>,
}

impl SharedWorkbench {
    /// Creates the workbench, opens the solution `files` as a person does, and connects an agent that may use `allowed_folders`.
    ///
    /// # Errors
    ///
    /// Returns why the workbench could not be made.
    pub(crate) fn new(files: &SolutionOnDisk, allowed_folders: Vec<PathBuf>) -> Result<Self, String> {
        let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
        Self::with_host(files, allowed_folders, options)
    }

    /// Creates the workbench as [`Self::new`] does, with the host that `options` start.
    ///
    /// # Errors
    ///
    /// Returns why the workbench could not be made.
    pub(crate) fn with_host(files: &SolutionOnDisk, allowed_folders: Vec<PathBuf>, options: HostLaunchOptions) -> Result<Self, String> {
        let context = TestAppContext::single();
        expect_other_threads(&context);
        let workbench = context.update(|app| Workbench::create_with_git(app, options, git_that_reads_nothing())).map_err(|error| error.to_string())?;
        let (client, answering) = context.update(with_mcp_on(start_automation));
        answering.detach();
        let load = files.load();
        context.update(|app| workbench.solution.update(app, |service, update_context| service.open_load(load, update_context)));
        let shared = Self { context, client, workbench, allowed_folders };
        shared.settle();
        Ok(shared)
    }

    /// Opens the main window, for what a state says of what is on the screen.
    pub(crate) fn open_window(&self) {
        self.context.update(|app| {
            let bounds = main_window_bounds(app, false);
            open_main_window(app, &self.workbench, bounds);
        });
        self.settle();
    }

    /// Does `work` in the application, and lets everything that follows from it happen.
    pub(crate) fn update<T>(&self, work: impl FnOnce(&mut App) -> T) -> T {
        let result = self.context.update(work);
        self.settle();
        result
    }

    /// Lets everything that waits happen.
    fn settle(&self) {
        self.context.run_until_parked();
        self.context.executor().advance_clock(Duration::from_secs(2));
        self.context.run_until_parked();
    }

    /// Calls the tools `calls` in one session, each with its arguments, and returns the result of each and whether it is an error. What they start goes on
    /// while the session does, and has come to its end when this returns.
    fn agent_calls(&self, calls: &[(&str, Value)]) -> Vec<(Value, bool)> {
        let initialize = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "test", "version": "1" } } });
        let mut messages = vec![initialize, json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })];
        messages.extend((2..).zip(calls).map(|(id, (name, arguments))| tool_call(id, name, arguments)));
        let responses = mcp_session(&self.context, &self.client, self.allowed_folders.clone(), &messages);
        self.settle();
        (1..=calls.len()).map(|index| tool_result(responses.get(index))).collect()
    }

    /// Calls the tool `name` with `arguments` and returns its result and whether it is an error.
    pub(crate) fn agent_call(&self, name: &str, arguments: Value) -> (Value, bool) {
        self.agent_calls(&[(name, arguments)]).pop().unwrap_or((Value::Null, true))
    }

    /// Runs the command `id` with the arguments `pairs`, as a person does, to its end.
    pub(crate) fn person_runs(&self, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let arguments = pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value));
        let outcome = self.context.update(|app| CommandDispatcher::run(CommandId::new(id), &arguments, app));
        self.settle();
        outcome
    }

    /// Lets everything go on until `is_met` holds, which depends on other threads.
    ///
    /// # Panics
    ///
    /// Panics when that takes too long, which makes the test fail.
    pub(crate) fn wait_until(&self, what: &str, is_met: impl Fn() -> bool) {
        let deadline = Instant::now() + WAIT_LIMIT;
        while !is_met() {
            assert!(Instant::now() < deadline, "not in time: {what}");
            thread::park_timeout(Duration::from_millis(5));
            self.settle();
        }
    }

    /// Returns the state `id` as a person sees it.
    pub(crate) fn state(&self, id: &str) -> Value {
        self.context.read(|app| StateRegistry::read(app, id)).unwrap_or_default()
    }

    /// Returns the results as they are now, as a person sees them.
    pub(crate) fn results(&self) -> Value {
        self.context.read(|app| StateRegistry::read(app, "find-in-files.results")).unwrap_or_default()
    }

    /// Returns what the next search of a person does: the text, the earlier texts and the options.
    fn choices(&self) -> Value {
        let state = self.context.read(|app| StateRegistry::read(app, "find-in-files.search")).unwrap_or_default();
        ["text", "earlierTexts", "matchCase", "matchWholeWord", "useRegularExpressions", "lookIn"].into_iter().map(|name| state.get(name).cloned()).collect()
    }

    /// Returns the paths of the open documents.
    pub(crate) fn open_documents(&self) -> Vec<String> {
        let state = self.context.read(|app| StateRegistry::read(app, "shell.documents")).unwrap_or_default();
        let path = |document: &Value| document.get("path").and_then(Value::as_str).unwrap_or_default().to_owned();
        state.get("documents").and_then(Value::as_array).map_or_else(Vec::new, |all| all.iter().map(path).collect())
    }

    /// Returns the names of the files with results, sorted.
    pub(crate) fn found_files(&self) -> Vec<String> {
        let results = self.results();
        let name = |item: &Value| item.get("path").and_then(Value::as_str).and_then(|path| path.rsplit(['/', '\\']).next()).unwrap_or_default().to_owned();
        let mut names: Vec<String> = results.get("results").and_then(Value::as_array).map_or_else(Vec::new, |all| all.iter().map(name).collect());
        names.sort();
        names
    }
}

/// Returns a solution whose project has the file `Cart.cs`, and the linked files `Shared.cs`, outside the solution's folder, and `Linked.cs`, which is in it by
/// name only, since its folder is a link that leads outside. Each holds the word `Total`, and so does `Neighbor.cs` beside `Shared.cs`.
pub(crate) fn solution_that_leads_outside() -> SolutionOnDisk {
    let mut files = SolutionOnDisk::new();
    for file in ["Shop/App/Cart.cs", "Outside/Shared.cs", "Outside/Neighbor.cs", "Elsewhere/Linked.cs"] {
        files.write(file, "Total\n");
    }
    files.link_folder("Shop/App/Link", "Elsewhere");
    files.add_project("App", &["Shop/App/Cart.cs", "Outside/Shared.cs", "Shop/App/Link/Linked.cs"]);
    files
}

/// Covers FINDFILES-061, FINDFILES-062 and LONGSTATE-010.
#[test]
fn serve_mcp_when_an_agent_searches_should_let_it_read_the_results_in_parts_and_go_to_one() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    let path = files.write("Shop/App/Cart.cs", "class Cart\n{\n    int Total;\n    int total;\n    int TOTAL;\n}\n");
    files.add_project("App", &["Shop/App/Cart.cs"]);
    let shared = SharedWorkbench::new(&files, Vec::new()).expect("the workbench can be made");

    // Act
    let (started, start_failed) = shared.agent_call(FIND_ALL, json!({ "text": "TOTAL", "lookIn": "entire-solution", "matchCase": "false" }));
    let (part, read_failed) = shared.agent_call(RESULTS, json!({ "start": 1, "count": 1 }));
    let id = part["results"][0]["id"].to_string();
    let (_, go_failed) = shared.agent_call("command_find-in-files_go-to-result", json!({ "result": id }));
    let (documents, _) = shared.agent_call("state_shell_documents", json!({}));
    let (_, refresh_failed) = shared.agent_call("command_find-in-files_refresh", json!({}));
    let (_, stop_failed) = shared.agent_call("command_find-in-files_stop", json!({}));
    let (_, wrong_failed) = shared.agent_call(FIND_ALL, json!({ "text": "(", "useRegularExpressions": "true" }));

    // Assert
    assert!(!start_failed && !read_failed && !go_failed && !refresh_failed, "{started}, {part}");
    assert!(stop_failed, "nothing runs that could be stopped");
    assert!(wrong_failed, "the expression is not valid");
    assert_eq!((&part["firstResult"], &part["resultCount"], &part["search"]["status"]), (&json!(1), &json!(3), &json!("finished")), "{part}");
    let item = &part["results"][0];
    assert_eq!((&item["path"], &item["line"], &item["column"]), (&json!(path.display().to_string()), &json!(4), &json!(9)), "{part}");
    assert_eq!((&item["text"], &item["highlights"]), (&json!("int total;"), &json!([{ "start": 4, "end": 9 }])), "{part}");
    assert_eq!(documents["documents"][0]["state"]["caret"], json!({ "line": 4, "character": 9 }), "{documents}");
}

/// Covers FINDFILES-021 and FINDFILES-061: an agent stops a search that it or a person started, and what was found can still be read.
#[test]
fn serve_mcp_when_an_agent_stops_a_search_should_leave_no_search_running() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    let names: Vec<String> = (0..300).map(|index| format!("Shop/App/File{index}.cs")).collect();
    for name in &names {
        files.write(name, "Total\n");
    }
    files.add_project("App", &names.iter().map(String::as_str).collect::<Vec<_>>());
    let shared = SharedWorkbench::new(&files, Vec::new()).expect("the workbench can be made");
    let find = CommandArguments::default().with("text", "Total").with("lookIn", "entire-solution");
    let started = shared.context.update(|app| CommandDispatcher::run(CommandId::new("find-in-files.find-all"), &find, app));

    // Act
    // The call goes on only as far as the agent's messages need, so the search may or may not have ended before the agent is heard.
    let calls = shared.agent_calls(&[("command_find-in-files_stop", json!({})), (RESULTS, json!({}))]);

    // Assert
    assert!(matches!(started, CommandOutcome::Started { .. }), "{started:?}");
    let (_, stop_failed) = &calls[0];
    let (results, _) = &calls[1];
    assert_eq!(results["search"]["status"], if *stop_failed { "finished" } else { "stopped" }, "{}", results["search"]);
    assert_eq!(shared.results()["counts"], results["counts"], "the search went on");
}

/// Covers FINDFILES-063, FINDFILES-064 and AGENTS.md rule 63: the files a project links from outside, or that only a link leads to, are not read for an agent,
/// and it is told how many were left out. A person finds them, before and after.
#[test]
fn serve_mcp_when_a_project_leads_outside_should_search_only_the_folders_the_agent_may_use() {
    // Arrange
    let files = solution_that_leads_outside();
    let shared = SharedWorkbench::new(&files, Vec::new()).expect("the workbench can be made");
    let everything = [("text", "Total"), ("lookIn", "entire-solution")];
    shared.person_runs("find-in-files.find-all", &everything);
    let person_before = shared.found_files();

    // Act
    let (searched, search_failed) = shared.agent_call(FIND_ALL, json!({ "text": "Total", "lookIn": "entire-solution" }));

    // Assert
    let agent_found = shared.found_files();
    let counts = shared.results()["counts"].clone();
    assert!(!search_failed, "{searched}");
    assert_eq!(person_before, ["Cart.cs", "Linked.cs", "Shared.cs"]);
    assert_eq!(agent_found, ["Cart.cs"]);
    assert_eq!((&counts["searchedFiles"], &counts["unreadFiles"]), (&json!(1), &json!(2)), "{counts}");
    shared.person_runs("find-in-files.refresh", &[]);
    assert_eq!(shared.found_files(), person_before, "what limits the agent limits the person too");
    let (_, refresh_failed) = shared.agent_call("command_find-in-files_refresh", json!({}));
    assert!(!refresh_failed);
    assert_eq!(shared.found_files(), ["Cart.cs"], "searching a person's search again read files outside");
}

/// Covers FINDFILES-064 and AGENTS.md rule 63: what limits the agent is not its own to choose, so no input beyond the search and its options is offered or
/// taken.
#[test]
fn serve_mcp_when_an_agent_lists_the_tools_should_offer_only_the_options_of_the_search() {
    // Arrange
    let files = solution_that_leads_outside();
    let shared = SharedWorkbench::new(&files, Vec::new()).expect("the workbench can be made");
    let list = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" });

    // Act
    let responses = mcp_session(&shared.context, &shared.client, Vec::new(), &[list]);

    // Assert
    let tools = responses[0]["result"]["tools"].as_array().expect("there are tools");
    let steps = [
        "documentPart",
        "fileTypes",
        "includeMiscellaneousFiles",
        "includeSubfolders",
        "lookIn",
        "matchCase",
        "matchWholeWord",
        "text",
        "useRegularExpressions",
    ];
    let find_all = [&["appendResults", "appendWindow"][..], &steps].concat();
    for (command, expected) in [("find-all", &find_all[..]), ("find-next", &steps), ("find-previous", &steps), ("skip-file", &steps), ("refresh", &[])] {
        let name = format!("command_find-in-files_{command}");
        let tool = tools.iter().find(|tool| tool["name"] == name.as_str()).unwrap_or(&Value::Null);
        let mut offered: Vec<&String> = tool["inputSchema"]["properties"].as_object().map_or_else(Vec::new, |all| all.keys().collect());
        offered.sort();
        assert_eq!(offered, expected, "{command}: {tool}");
        assert!(tool["description"].is_string(), "{command} is no tool");
    }
}

/// Covers FINDFILES-064 and AGENTS.md rule 63: a person has a file outside open, whose folder is the current directory, or one that only a link leads to. No
/// search runs there for an agent, and neither the answer nor the state tells it anything about the files there. What the person found stays.
#[test]
fn serve_mcp_when_the_current_directory_is_outside_should_not_search_its_files_for_an_agent() {
    // Arrange
    let files = solution_that_leads_outside();
    let shared = SharedWorkbench::new(&files, Vec::new()).expect("the workbench can be made");
    let mut answers = Vec::new();

    for (active, for_a_person) in [("Outside/Shared.cs", &["Neighbor.cs", "Shared.cs"][..]), ("Shop/App/Link/Linked.cs", &["Linked.cs"])] {
        shared.person_runs("file.open-file", &[("path", &files.path(active).to_string_lossy())]);
        shared.person_runs("find-in-files.find-all", &[("text", "Total"), ("lookIn", "current-directory")]);
        let (person_found, before, open_before) = (shared.found_files(), shared.results(), shared.open_documents());

        for (command, arguments) in [
            (FIND_ALL, json!({ "text": "Total", "lookIn": "current-directory" })),
            ("command_find-in-files_refresh", json!({})),
            ("command_find-in-files_find-next", json!({ "text": "Total", "lookIn": "current-directory" })),
        ] {
            // Act
            let (answer, has_failed) = shared.agent_call(command, arguments);

            // Assert
            assert!(has_failed, "{active}, {command}: {answer}");
            assert_eq!(shared.results(), before, "{active}, {command}: what the person found is gone");
            assert_eq!(shared.open_documents(), open_before, "{active}, {command}");
            answers.push(answer);
        }
        assert_eq!(person_found, for_a_person, "{active}");
    }
    assert!(answers.iter().all(|answer| *answer == answers[0]), "the answers tell the folders apart: {answers:?}");
    assert!(answers[0].to_string().contains("AI agents cannot search that folder."), "{answers:?}");
}

/// Covers FINDFILES-064: an open document is in memory, and yet its text is that of a file outside, also when only a link leads there.
#[test]
fn serve_mcp_when_open_documents_are_outside_should_count_them_as_unread_for_an_agent() {
    let cases = [
        ("all-open-documents", &["Cart.cs", "Linked.cs", "Shared.cs"][..], &["Cart.cs"][..], 2),
        ("entire-solution", &["Cart.cs", "Linked.cs", "Shared.cs"], &["Cart.cs"], 2),
        ("current-document", &["Shared.cs"], &[], 1),
    ];
    for (look_in, for_a_person, for_an_agent, unread_count) in cases {
        // Arrange
        let files = solution_that_leads_outside();
        let shared = SharedWorkbench::new(&files, Vec::new()).expect("the workbench can be made");
        for file in ["Shop/App/Cart.cs", "Shop/App/Link/Linked.cs", "Outside/Shared.cs"] {
            let path = files.path(file).to_string_lossy().into_owned();
            shared.person_runs("file.open-file", &[("path", &path)]);
            shared.person_runs("editor.insert-text", &[("path", &path), ("text", "fresh ")]);
        }
        shared.person_runs("find-in-files.find-all", &[("text", "fresh"), ("lookIn", look_in)]);
        let person_found = shared.found_files();

        // Act
        let (searched, search_failed) = shared.agent_call(FIND_ALL, json!({ "text": "fresh", "lookIn": look_in }));

        // Assert
        assert!(!search_failed, "{look_in}: {searched}");
        assert_eq!(person_found, for_a_person, "{look_in}");
        assert_eq!(shared.found_files(), for_an_agent, "{look_in}");
        assert_eq!(shared.results()["counts"]["unreadFiles"], unread_count, "{look_in}: {}", shared.results()["counts"]);
    }
}

/// Covers FINDFILES-064: what a person found is in the list for both, but the agent cannot open a file outside its folders from there.
#[test]
fn serve_mcp_when_an_agent_goes_to_a_result_outside_should_refuse_and_open_nothing() {
    // Arrange
    let files = solution_that_leads_outside();
    let shared = SharedWorkbench::new(&files, Vec::new()).expect("the workbench can be made");
    let cart = files.path("Shop/App/Cart.cs").display().to_string();
    shared.person_runs("find-in-files.find-all", &[("text", "Total"), ("lookIn", "entire-solution")]);
    let before = shared.results();
    let found = before["results"].as_array().cloned().unwrap_or_default();
    let (inside, outside): (Vec<&Value>, Vec<&Value>) = found.iter().partition(|item| item["path"] == cart.as_str());

    for item in &outside {
        // Act
        let (answer, has_failed) = shared.agent_call("command_find-in-files_go-to-result", json!({ "result": item["id"].to_string() }));

        // Assert
        assert!(has_failed, "{}: {answer}", item["path"]);
        assert_eq!(shared.open_documents(), Vec::<String>::new(), "{}", item["path"]);
        assert_eq!(shared.results(), before, "{}: another result is selected", item["path"]);
    }
    assert_eq!((inside.len(), outside.len()), (1, 2), "{before}");
    for command in ["next-result", "previous-result"].repeat(4) {
        let (answer, _) = shared.agent_call(&format!("command_find-in-files_{command}"), json!({}));
        assert!(shared.open_documents().iter().all(|path| *path == cart), "{command} opened {:?}: {answer}", shared.open_documents());
    }
    let (answer, has_failed) = shared.agent_call("command_find-in-files_go-to-result", json!({ "result": inside[0]["id"].to_string() }));
    assert!(!has_failed, "{answer}");
    assert_eq!(shared.open_documents(), [cart]);
    let path = outside[0]["path"].as_str().unwrap_or_default();
    assert_eq!(shared.person_runs("find-in-files.go-to-result", &[("result", &outside[0]["id"].to_string())]), CommandOutcome::Completed);
    assert!(shared.open_documents().iter().any(|open| open == path), "what limits the agent limits the person too");
}

/// Covers FINDFILES-064 and FINDFILES-007: what an agent leaves out is as the user chose last, and what it chooses is for its own search only.
#[test]
fn serve_mcp_when_an_agent_chooses_options_should_leave_those_of_the_user_alone() {
    // Arrange
    let files = solution_that_leads_outside();
    let shared = SharedWorkbench::new(&files, Vec::new()).expect("the workbench can be made");
    shared.person_runs("file.open-file", &[("path", &files.path("Shop/App/Cart.cs").to_string_lossy())]);
    shared.person_runs("find-in-files.find-all", &[("text", "Total"), ("matchCase", "true"), ("matchWholeWord", "true"), ("lookIn", "current-project")]);
    let chosen = shared.choices();
    let other = json!({ "text": "t.tal", "matchCase": "false", "matchWholeWord": "false", "useRegularExpressions": "true", "lookIn": "current-document" });
    let searched = || ["text", "matchCase", "matchWholeWord", "useRegularExpressions", "lookIn"].map(|name| shared.results()["search"][name].clone());

    // Act
    let calls: Vec<(Value, bool)> = [FIND_ALL, "command_find-in-files_find-next", "command_find-in-files_find-previous", "command_find-in-files_skip-file"]
        .into_iter()
        .map(|name| shared.agent_call(name, other.clone()))
        .collect();

    // Assert
    assert!(calls.iter().all(|(_, has_failed)| !has_failed), "{calls:?}");
    assert_eq!(searched(), [json!("t.tal"), json!(false), json!(false), json!(true), json!("current-document")], "the agent's search is its own");
    assert_eq!(shared.choices(), chosen, "the agent changed what the user chose");
    assert_eq!(chosen, json!(["Total", ["Total"], true, true, false, "current-project"]));
    let (answer, has_failed) = shared.agent_call(FIND_ALL, json!({ "matchWholeWord": "false" }));
    assert!(!has_failed, "{answer}");
    assert_eq!(searched(), [json!("Total"), json!(true), json!(false), json!(false), json!("current-project")], "the rest is as the user chose last");
    shared.person_runs("find-in-files.find-all", &[]);
    assert_eq!(searched(), [json!("Total"), json!(true), json!(true), json!(false), json!("current-project")]);
}

/// Covers FINDFILES-023, FINDFILES-063 and AGENTS.md rule 63: going from match to match opens files, so it stays inside as well.
#[test]
fn serve_mcp_when_an_agent_finds_the_next_match_should_not_open_files_outside() {
    // Arrange
    let files = solution_that_leads_outside();
    let shared = SharedWorkbench::new(&files, Vec::new()).expect("the workbench can be made");

    for step in 0..4 {
        // Act
        let (answer, has_failed) = shared.agent_call("command_find-in-files_find-next", json!({ "text": "Total", "lookIn": "entire-solution" }));

        // Assert
        let (documents, _) = shared.agent_call("state_shell_documents", json!({}));
        let opened: Vec<&Value> = documents["documents"].as_array().map_or_else(Vec::new, |all| all.iter().map(|document| &document["path"]).collect());
        assert!(!has_failed, "step {step}: {answer}");
        assert_eq!(opened, [&json!(files.path("Shop/App/Cart.cs").display().to_string())], "step {step}");
    }
}

/// Covers AGENTS.md rules 61 and 62, FINDFILES-001 and FINDFILES-030: an agent opens the window and reads both windows as a person sees them.
#[test]
fn find_in_files_when_an_agent_runs_it_should_open_the_windows_that_the_agent_can_read() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    files.write("Shop/App/Cart.cs", "one Total here\n");
    files.add_project("App", &["Shop/App/Cart.cs"]);
    let shared = SharedWorkbench::new(&files, Vec::new()).expect("the workbench can be made");

    // Act
    let (_, is_open_error) = shared.agent_call("command_edit_find-in-files", json!({}));
    let (_, is_find_error) = shared.agent_call(FIND_ALL, json!({ "text": "Total", "lookIn": "entire-solution" }));

    // Assert
    assert_eq!((is_open_error, is_find_error), (false, false));
    let (window, is_window_error) = shared.agent_call("state_find-in-files_window", json!({}));
    let (results, is_results_error) = shared.agent_call("state_find-in-files_results-window", json!({}));
    assert_eq!((is_window_error, is_results_error), (false, false));
    assert!(window.to_string().contains("Find All"), "{window}");
    assert!(results.to_string().contains("Matching lines: 1  Matching files: 1  Total files searched: 1"), "{results}");
    let (docking, _) = shared.agent_call("state_shell_docking", json!({}));
    assert!(docking.to_string().contains("Find and Replace"), "{docking}");
}

/// Covers FINDFILES-061 and FINDFILES-064: the choices in the window are the user's, and an agent cannot change them.
#[test]
fn set_choice_when_an_agent_runs_it_should_refuse_and_leave_the_users_choices_alone() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    files.write("Shop/App/Cart.cs", "one Total here\n");
    files.add_project("App", &["Shop/App/Cart.cs"]);
    let shared = SharedWorkbench::new(&files, Vec::new()).expect("the workbench can be made");
    let set_by_person = shared.person_runs("find-in-files.set-choice", &[("choice", "matchWholeWord"), ("value", "true")]);
    let before = shared.choices();

    // Act
    let (answer, is_error) = shared.agent_call("command_find-in-files_set-choice", json!({ "choice": "matchCase", "value": "true" }));

    // Assert
    assert_eq!(set_by_person, CommandOutcome::Completed);
    assert!(is_error, "{answer}");
    assert_eq!(shared.choices(), before);
    assert!(!answer.to_string().contains("Unknown"), "the agent is not told why: {answer}");
}

/// Covers FINDFILES-059, FINDFILES-061 and AGENTS.md rule 62: an agent replaces in the open documents, reads what was replaced and takes it back, through MCP
/// alone. Where files can be closed it is refused, told which permission is missing, and nothing changes.
#[test]
fn serve_mcp_when_an_agent_replaces_should_change_only_what_it_may() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    let names = ["Shop/App/Cart.cs", "Shop/App/Item.cs", "Shop/App/Price.cs"];
    let paths = names.map(|name| files.write(name, "one Total here\n"));
    files.add_project("App", &names);
    let shared = SharedWorkbench::new(&files, Vec::new()).expect("the workbench can be made");
    for path in &paths[..2] {
        shared.person_runs("file.open-file", &[("path", &path.to_string_lossy())]);
    }
    let replace_in = |look_in: &str| shared.agent_call("command_find-in-files_replace-all", json!({ "text": "Total", "newText": "Sum", "lookIn": look_in }));
    let texts = || {
        let (state, _) = shared.agent_call("state_shell_documents", json!({}));
        [0, 1].map(|index| state["documents"][index]["state"]["text"].clone())
    };

    // Act
    let (refused, refusal_failed) = replace_in("entire-solution");
    let after_refusal = texts();
    let (replaced, replace_failed) = replace_in("all-open-documents");
    let after_replacing = texts();
    let (results, _) = shared.agent_call(RESULTS, json!({}));
    let (undone, undo_failed) = shared.agent_call("command_edit_undo-last-global-action", json!({}));

    // Assert
    assert!(refusal_failed && refused.to_string().contains("Change Closed Files"), "{refused}");
    assert!(!replace_failed && !undo_failed, "{replaced}, {undone}");
    assert_eq!((after_refusal, after_replacing), ([json!("one Total here\n"), json!("one Total here\n")], [json!("one Sum here\n"), json!("one Sum here\n")]));
    assert_eq!((&results["counts"]["replacements"], &results["search"]["newText"]), (&json!(2), &json!("Sum")), "{results}");
    assert_eq!(texts(), [json!("one Total here\n"), json!("one Total here\n")]);
    for path in &paths {
        assert_eq!(fs::read_to_string(path).expect("the file is there"), "one Total here\n", "{}", path.display());
    }
}

/// Covers FINDFILES-070, FINDFILES-078 and AGENTS.md rule 62: an agent narrows its search to some types of files, and the choice of the user stays.
#[test]
fn find_all_when_an_agent_gives_file_types_should_search_only_those_files() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    let names = ["Shop/App/Cart.cs", "Shop/App/Page.cshtml", "Shop/App/notes.txt"];
    for name in names {
        files.write(name, "one Total here\n");
    }
    files.add_project("App", &names);
    let shared = SharedWorkbench::new(&files, Vec::new()).expect("the workbench can be made");
    let (before, _) = shared.agent_call("state_find-in-files_search", json!({}));

    // Act
    let (answer, has_failed) = shared.agent_call(FIND_ALL, json!({ "text": "Total", "lookIn": "entire-solution", "fileTypes": "*.cs*;!*.txt;!cart.*" }));

    // Assert
    assert!(!has_failed, "{answer}");
    assert_eq!(shared.found_files(), ["Page.cshtml"]);
    let (after, _) = shared.agent_call("state_find-in-files_search", json!({}));
    assert!(before["fileTypes"].is_string(), "{before}");
    assert_eq!(after["fileTypes"], before["fileTypes"]);
}

/// Covers FINDFILES-072, FINDFILES-078 and AGENTS.md rule 62: an agent filters and groups the results, goes on among those that are shown, and reads all of
/// them all the same.
#[test]
fn filter_results_when_an_agent_runs_it_should_show_only_what_fits() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    let names = ["Shop/App/Cart.cs", "Shop/App/Item.cs", "Shop/App/Price.cs"];
    for name in names {
        files.write(name, "one Total here\n");
    }
    files.add_project("App", &names);
    let shared = SharedWorkbench::new(&files, Vec::new()).expect("the workbench can be made");
    shared.agent_call(FIND_ALL, json!({ "text": "Total", "lookIn": "entire-solution" }));
    let look = || {
        let (window, _) = shared.agent_call("state_find-in-files_results-window", json!({}));
        ["filter", "grouping", "searchText"].map(|field| window.get(field).cloned().unwrap_or_default())
    };

    // Act
    let calls = [
        ("command_find-in-files_search-results", json!({ "text": "PRICE.cs" })),
        ("command_find-in-files_group-by", json!({ "grouping": "none" })),
        ("command_find-in-files_next-result", json!({})),
        ("command_find-in-files_filter-results", json!({ "filter": "open-documents" })),
    ];
    let have_failed = calls.map(|(name, arguments)| shared.agent_call(name, arguments).1);
    let filtered = look();
    let (_, is_nonsense_refused) = shared.agent_call("command_find-in-files_filter-results", json!({ "filter": "everything" }));
    let (_, has_clearing_failed) = shared.agent_call("command_find-in-files_clear-all-filters", json!({}));

    // Assert
    assert_eq!(have_failed, [false; 4]);
    assert_eq!(shared.open_documents(), [files.path("Shop/App/Price.cs").display().to_string()]);
    assert_eq!(filtered, [json!("open-documents"), json!("none"), json!("PRICE.cs")]);
    assert_eq!(shared.found_files(), ["Cart.cs", "Item.cs", "Price.cs"], "the results are all still there");
    assert_eq!((is_nonsense_refused, has_clearing_failed), (true, false));
    assert_eq!(look(), [json!("all-files"), json!("none"), json!("")]);
}

/// Covers FINDFILES-073, FINDFILES-078 and AGENTS.md rule 62: an agent keeps results, searches beside them, goes back to them and adds to them.
#[test]
fn keep_results_when_an_agent_runs_it_should_leave_them_for_later() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    files.write("Shop/App/Cart.cs", "int Total;\nint Count;\nclass Cart\n");
    files.add_project("App", &["Shop/App/Cart.cs"]);
    let shared = SharedWorkbench::new(&files, Vec::new()).expect("the workbench can be made");
    let find = |text: &str, append: &str| json!({ "text": text, "lookIn": "entire-solution", "appendResults": append });
    let lines = || -> Vec<Value> { shared.results()["results"].as_array().into_iter().flatten().map(|item| item["line"].clone()).collect() };

    // Act
    let calls = [
        (FIND_ALL, find("Total", "false")),
        ("command_find-in-files_keep-results", json!({})),
        (FIND_ALL, find("class", "false")),
        ("command_find-in-files_show-results", json!({ "window": "1" })),
    ];
    let have_failed = calls.map(|(name, arguments)| shared.agent_call(name, arguments).1);
    let (listed, _) = shared.agent_call("state_find-in-files_results-windows", json!({}));
    let of_the_first = lines();
    let (_, has_appending_failed) = shared.agent_call(FIND_ALL, find("int", "true"));

    // Assert
    assert_eq!((have_failed, has_appending_failed), ([false; 4], false));
    let windows: Vec<Value> =
        listed["windows"].as_array().into_iter().flatten().map(|window| json!([window["window"], window["isKept"], window["isUsedLast"]])).collect();
    assert_eq!(windows, [json!([1, true, true]), json!([2, false, false])], "{listed}");
    assert_eq!((of_the_first, lines()), (vec![json!(1)], vec![json!(1), json!(2)]));
}

/// Covers FINDFILES-036, FINDFILES-074 and AGENTS.md rule 62: an agent switches List View on and off and reads that it is on.
#[test]
fn list_view_when_an_agent_runs_it_should_say_that_it_is_on() {
    // Arrange
    let files = solution_that_leads_outside();
    let shared = SharedWorkbench::new(&files, Vec::new()).expect("the workbench can be made");
    let controls = || -> Vec<Value> {
        let (window, _) = shared.agent_call("state_find-in-files_results-window", json!({}));
        let control = |command: &str| window["toolbar"].as_array().and_then(|all| all.iter().find(|control| control["command"] == command)).cloned();
        let [list_view, group_by] = ["find-in-files.list-view", "find-in-files.group-by"].map(|command| control(command).unwrap_or_default());
        vec![list_view["isChecked"].clone(), group_by["isEnabled"].clone()]
    };
    let mut seen = vec![controls()];

    for _ in 0..2 {
        // Act
        let (answer, has_failed) = shared.agent_call("command_find-in-files_list-view", json!({}));

        // Assert
        assert!(!has_failed, "{answer}");
        seen.push(controls());
    }
    assert_eq!(seen, [[false, true], [true, false], [false, true]].map(|pair| pair.map(Value::from).to_vec()));
}

/// Covers FINDFILES-040, FINDFILES-074 and AGENTS.md rule 62: an agent reads the context menu of the results, and hides a column as its row does.
#[test]
fn toggle_column_when_an_agent_runs_it_should_hide_the_column() {
    // Arrange
    let files = solution_that_leads_outside();
    let shared = SharedWorkbench::new(&files, Vec::new()).expect("the workbench can be made");
    let labels = || -> Vec<Value> {
        let (window, _) = shared.agent_call("state_find-in-files_results-window", json!({}));
        window["columns"].as_array().into_iter().flatten().map(|column| column["column"].clone()).collect()
    };
    let before = labels();

    // Act
    let (answer, has_failed) = shared.agent_call("command_find-in-files_toggle-column", json!({ "column": "file" }));

    // Assert
    assert!(!has_failed, "{answer}");
    assert_eq!((before, labels()), (["code", "file", "line", "column"].map(Value::from).to_vec(), ["code", "line", "column"].map(Value::from).to_vec()));
    let (window, _) = shared.agent_call("state_find-in-files_results-window", json!({}));
    assert_eq!(window["contextMenu"][0]["label"], "Show Columns", "{window}");
}

/// Covers FINDFILES-064, FINDFILES-076 and AGENTS.md rules 62 and 63: an agent names folders to search. One outside its own is refused in the words that it
/// gets for the current directory there, and no results are left of it.
#[test]
fn find_all_when_an_agent_names_folders_should_search_only_those_it_may() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    for name in ["Shop/App/Cart.cs", "Shop/Library/Price.cs", "Shop/docs/readme.md", "Outside/Secret.cs"] {
        files.write(name, "one Total here\n");
    }
    files.add_project("App", &["Shop/App/Cart.cs"]);
    let shared = SharedWorkbench::new(&files, Vec::new()).expect("the workbench can be made");
    let folders = |names: &[&str]| names.iter().map(|name| files.path(name).display().to_string()).collect::<Vec<_>>().join(";");
    let (before, _) = shared.agent_call("state_find-in-files_search", json!({}));

    // Act
    let (answer, has_failed) = shared.agent_call(FIND_ALL, json!({ "text": "Total", "lookIn": folders(&["Shop/Library", "Shop/docs"]) }));
    let found = shared.found_files();
    let (refusal, is_refused) = shared.agent_call(FIND_ALL, json!({ "text": "Total", "lookIn": folders(&["Shop/Library", "Outside"]) }));

    // Assert
    assert_eq!((has_failed, found), (false, vec!["Price.cs".to_owned(), "readme.md".to_owned()]), "{answer}");
    assert!(is_refused && refusal.to_string().contains("AI agents cannot search that folder."), "{refusal}");
    assert_eq!(shared.found_files(), ["Price.cs", "readme.md"], "the refused search took away the results");
    let (after, _) = shared.agent_call("state_find-in-files_search", json!({}));
    assert_eq!((&after["lookIn"], &after["lookInChoices"]), (&before["lookIn"], &before["lookInChoices"]));
}
