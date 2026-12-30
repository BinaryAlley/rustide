//! Integration tests for which documents come back when an AI agent opened the solution (SOLSTATE-027 of specs/shell/solution-folder-state.md, MCPOPTIONS-059
//! of specs/options/mcp-page.md): only those in the folders that the agent may use, and nothing tells it about the others.

use std::{
    collections::BTreeSet,
    env,
    error::Error,
    fs::{self, OpenOptions},
    io::Write as _,
    path::{Path, PathBuf},
    process::{self, Child, Stdio},
    thread,
    time::{Duration, Instant},
};

use gpui::TestAppContext;
use rustide::Workbench;
use rustide_automation::{AutomationRequest, AutomationResponse, RunOutcome, answer_request};
use rustide_commands::{AgentConnectionId, CommandOrigin, CommandOutcome};
use rustide_user_interface::{AgentFolders, CommandDispatcher, FolderPlace, SolutionService, SolutionState, exit_rustide};
use rustide_workspace::{HostLaunchOptions, RememberedDocument, RememberedDocuments, fixtures::SolutionOnDisk};
use serde_json::{Value, json};

use crate::{
    mcp_shell::{Agent, McpShell, settings_with, text},
    workbench::{git_that_reads_nothing, open_solution_as_a_person, read_state, run_command},
};

/// What an agent is told about a file outside its folders (MCPOPTIONS-059).
const OUTSIDE_REFUSAL: &str = "The file is outside the folders AI agents may use.";

/// Where the documents are remembered, for [`SolutionOnDisk`].
const REMEMBERED: &str = "Shop/.rt/Shop.slnx/documents.json";

/// The folder that an agent of these tests was given besides the one of the solution, which it needs to open the solution at all.
const GRANTED: &str = "Granted";

/// The files that an agent with [`GRANTED`] may use, in tab order: in the solution's folder, in its own folder, and behind a link from the one to the other.
const ALLOWED: [&str; 4] = ["Shop/inside.txt", "Shop/Sub/deeper.txt", "Granted/given.txt", "Shop/shortcut/by-link.txt"];

/// The files that no agent of these tests may open: in no folder of its own, with a name that only begins like its folder, behind a link that leads out, behind
/// `..`, and in the folders that are closed to agents wherever they are (SOLSTATE-006, GITBASE-098).
const FORBIDDEN: [&str; 6] = [
    "Outside/foreign.txt",
    "GrantedNot/lookalike.txt",
    "Shop/leads-out/behind-link.txt",
    "Granted/../Outside/behind-parent.txt",
    "Shop/.rt/saves/closed-save.txt",
    "Shop/.git/closed-git.txt",
];

/// A file in the solution's folder that is gone.
const GONE: &str = "Shop/gone.txt";

/// The program of [`WatchedPlace`]. Whoever only asks whether the place exists connects too, and says nothing.
const WATCHING: &str = "
$pipe = New-Object System.IO.Pipes.NamedPipeServerStream($env:RUSTIDE_TEST_PIPE, [System.IO.Pipes.PipeDirection]::InOut, 1)
[System.IO.File]::AppendAllText($env:RUSTIDE_TEST_LOG, 'ready' + [char]10)
$isOver = $false
while (-not $isOver) {
    $said = ''
    try {
        $pipe.WaitForConnection()
        while (($next = $pipe.ReadByte()) -gt 10) { $said += [char]$next }
    } catch { $said = 'broken off' }
    if ($said -eq '') { $said = 'asked' }
    [System.IO.File]::AppendAllText($env:RUSTIDE_TEST_LOG, $said + [char]10)
    $isOver = $said -eq 'control'
    try { $pipe.Disconnect() } catch { }
}
";

/// What is true of the files in [`FORBIDDEN`], which an agent must not find out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Forbidden {
    /// They were open, and exist.
    Existing,
    /// They were open, and are gone.
    Missing,
    /// They were never open. They exist.
    NeverOpen,
}

/// Returns the last part of the path `name`, whose parts are separated by slashes.
fn file_name(name: &str) -> &str {
    name.rsplit('/').next().unwrap_or(name)
}

/// Returns the names of the tabs of the files `names`.
fn tab_names(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| file_name(name).to_owned()).collect()
}

/// Returns the text that the file `name` has, which no other one has.
fn text_of(name: &str) -> String {
    format!("text in {}\n", file_name(name))
}

/// Writes the solution `Shop` and all files of [`ALLOWED`] and [`FORBIDDEN`] with their links.
fn solution() -> SolutionOnDisk {
    let files = SolutionOnDisk::new();
    drop(files.load());
    for name in ["Granted/Linked/by-link.txt", "Outside/Linked/behind-link.txt"] {
        files.write(name, text_of(name));
    }
    // The folder counts as a repository only while something is in it, whatever becomes of the forbidden file there.
    files.write("Shop/.git/HEAD", "ref: refs/heads/main\n");
    files.link_folder("Shop/shortcut", "Granted/Linked");
    files.link_folder("Shop/leads-out", "Outside/Linked");
    for name in ALLOWED.into_iter().chain(FORBIDDEN) {
        files.write(name, text_of(name));
    }
    files
}

/// Remembers the documents `names` of `files`, in this tab order. The first one was used last, so it was the active one.
///
/// # Errors
///
/// Returns why they could not be written.
fn remember(files: &SolutionOnDisk, names: &[&str]) -> Result<(), Box<dyn Error>> {
    let document = |(recency, name): (usize, &&str)| RememberedDocument { path: files.path(name), is_pinned: false, recency, place: None, floating: None };
    let remembered = RememberedDocuments { documents: names.iter().enumerate().map(document).collect() };
    Ok(remembered.write(&files.state_folder())?)
}

/// Returns the names of the documents that Rustide remembers for `files`.
fn remembered(files: &SolutionOnDisk) -> Vec<String> {
    let documents = RememberedDocuments::read(&files.state_folder()).unwrap_or_default().documents;
    documents.iter().map(|document| document.path.file_name().unwrap_or_default().to_string_lossy().into_owned()).collect()
}

/// Returns the files of [`FORBIDDEN`], one of [`ALLOWED`] after each while there are any, with [`GONE`] at the end: the document that was active is forbidden.
fn mixed() -> Vec<&'static str> {
    let pairs = FORBIDDEN.iter().enumerate().flat_map(|(index, name)| [Some(*name), ALLOWED.get(index).copied()]);
    pairs.flatten().chain([GONE]).collect()
}

/// Returns a new solution whose documents were open as `forbidden` says.
///
/// # Errors
///
/// Returns why the files could not be prepared.
fn solution_where(forbidden: Forbidden) -> Result<SolutionOnDisk, Box<dyn Error>> {
    let files = solution();
    let names: Vec<&str> = mixed().into_iter().filter(|name| forbidden != Forbidden::NeverOpen || !FORBIDDEN.contains(name)).collect();
    remember(&files, &names)?;
    if forbidden == Forbidden::Missing {
        for name in FORBIDDEN {
            fs::remove_file(files.path(name))?;
        }
    }
    Ok(files)
}

/// Starts the desktop app, which remembers things with the key of `files` and lets agents open solutions.
///
/// # Errors
///
/// Returns why the app could not be started.
fn start(files: &SolutionOnDisk) -> Result<McpShell, String> {
    McpShell::remembering(&settings_with(&["Open Solutions"]), files.key_folder())
}

/// Returns the arguments of a command that name the file at `path`.
fn at(path: &str) -> [(&'static str, &str); 1] {
    [("path", path)]
}

/// Returns the path of the file `name` of `files` as text.
fn path_text(files: &SolutionOnDisk, name: &str) -> String {
    files.path(name).to_string_lossy().into_owned()
}

/// Waits until the solution of `workbench` has loaded.
///
/// # Errors
///
/// Returns that it has not after two minutes, such as because it was never opened.
fn wait_for_the_solution(context: &TestAppContext, workbench: &Workbench) -> Result<(), &'static str> {
    let deadline = Instant::now() + Duration::from_secs(120);
    while Instant::now() < deadline {
        context.run_until_parked();
        let is_loaded = context.read(|app| {
            let service = workbench.solution.read(app);
            service.tree().is_some() && !service.is_loading()
        });
        if is_loaded {
            return Ok(());
        }
        thread::park_timeout(Duration::from_millis(20));
    }
    Err("no solution has loaded")
}
/// Attaches an agent to `shell` that was given `folders`, opens the solution `files` as this agent, and lets it load.
///
/// # Errors
///
/// Returns why the agent could not be attached or the solution not be opened.
fn open_as_an_agent(shell: &McpShell, files: &SolutionOnDisk, folders: &[&str]) -> Result<Agent, Box<dyn Error>> {
    let agent = shell.attach_with(folders.iter().map(|folder| files.path(folder)).collect())?;
    let outcome = shell.run_as(&agent, "file.open-project-solution", &at(&files.solution_path().to_string_lossy()));
    if !matches!(outcome, Some(RunOutcome::Completed { .. })) {
        return Err(format!("the solution did not open: {outcome:?}").into());
    }
    wait_for_the_solution(&shell.context, &shell.workbench)?;
    shell.settle();
    Ok(agent)
}

/// Returns the names of the tabs in `documents`, a value of the state `shell.documents`, in their order.
fn tabs_in(documents: &Value) -> Vec<String> {
    let all = documents.get("documents").and_then(Value::as_array).cloned().unwrap_or_default();
    all.iter().map(|document| Path::new(text(document, "path")).file_name().unwrap_or_default().to_string_lossy().into_owned()).collect()
}

/// Returns the names of the tabs of `shell`, in their order.
fn tabs(shell: &McpShell) -> Vec<String> {
    tabs_in(&shell.state("shell.documents"))
}

/// Waits until `shell` has the tabs `expected`, whatever their order, and everything that was started has ended. Returns whether that ever happens, however
/// busy the computer is.
fn wait_for_tabs(shell: &McpShell, expected: &[String]) -> bool {
    let sorted: BTreeSet<&String> = expected.iter().collect();
    let has_them = (0..3).any(|_| {
        shell.wait_until(|waiting| {
            let shown = tabs(waiting);
            shown.len() == expected.len() && shown.iter().collect::<BTreeSet<_>>() == sorted
        })
    });
    shell.settle();
    has_them
}

/// Reads every state there is as `agent`, and returns each with its value.
///
/// # Errors
///
/// Returns that the agent is not answered.
fn everything_read_by(shell: &McpShell, agent: &Agent) -> Result<Vec<(String, String)>, Box<dyn Error>> {
    let listed = shell.ask(agent, AutomationRequest::ListStates)?;
    let AutomationResponse::States { states } = listed else { return Err(format!("unexpected answer: {listed:?}").into()) };
    let read = states
        .into_iter()
        .map(|state| {
            let answer = shell.ask(agent, AutomationRequest::ReadState { state: state.id.clone(), start: None, count: None });
            (state.id, format!("{answer:?}"))
        })
        .collect();
    Ok(read)
}

/// Returns `told` without what differs between two Rustides for reasons that have nothing to do with documents: the folder of the tests' files and the one of
/// Rustide's settings, in every spelling.
fn without_folders(told: &[(String, String)], shell: &McpShell, files: &SolutionOnDisk) -> Vec<(String, String)> {
    let settings = shell.home.settings_file();
    let folders = [files.path(""), settings.parent().and_then(Path::parent).map_or_default(PathBuf::from)];
    let mut spellings: Vec<String> = Vec::new();
    for folder in folders {
        let plain = folder.to_string_lossy().trim_end_matches(['/', '\\']).to_owned();
        let escaped = plain.replace('\\', "\\\\");
        spellings.extend([escaped.replace('\\', "\\\\"), escaped, plain.replace('\\', "/"), plain]);
    }
    let shorten = |value: &String| spellings.iter().fold(value.clone(), |shortened, spelling| shortened.replace(spelling, "<folder>"));
    told.iter().map(|(name, value)| (name.clone(), shorten(value))).collect()
}

/// Returns what of the files in [`FORBIDDEN`] is in `told`: each place with a name or a text of one of them, or the name of their folder.
fn leaks_in(told: &[(String, String)]) -> Vec<(&str, &str)> {
    let stems = FORBIDDEN.map(|name| file_name(name).trim_end_matches(".txt"));
    let private: Vec<&str> = stems.into_iter().chain(["Outside", "GrantedNot", "leads-out"]).collect();
    told.iter().flat_map(|(name, value)| private.iter().filter(|word| value.contains(**word)).map(|word| (name.as_str(), *word))).collect()
}

/// Opens the solution as an agent where the forbidden files are as `forbidden` says, does what an agent can do with the documents, and returns everything that
/// the agent was told, in order.
///
/// # Errors
///
/// Returns why the app could not be started or the agent is not answered.
fn told_to_an_agent(forbidden: Forbidden) -> Result<Vec<(String, String)>, Box<dyn Error>> {
    let files = solution_where(forbidden)?;
    let shell = start(&files)?;
    let agent = open_as_an_agent(&shell, &files, &["Shop", GRANTED])?;
    let mut told = Vec::new();
    let mut run = |id: &str, pairs: &[(&str, &str)]| {
        let outcome = shell.run_as(&agent, id, pairs);
        told.push((format!("{id} {}", told.len()), format!("{outcome:?}")));
    };
    let are_back = wait_for_tabs(&shell, &tab_names(&ALLOWED));
    let after_opening = everything_read_by(&shell, &agent)?;
    // Closing and opening again tells more than the first time: Rustide knows the documents by now.
    run("file.close-solution", &[]);
    run("file.open-project-solution", &at(&files.solution_path().to_string_lossy()));
    wait_for_the_solution(&shell.context, &shell.workbench)?;
    if are_back {
        wait_for_tabs(&shell, &tab_names(&ALLOWED));
    }
    for id in ["view.navigate-backward", "view.navigate-forward", "window.close-document", "window.close-document", "file.save-all"] {
        run(id, &[]);
    }
    run("file.open-file", &at(&path_text(&files, "Shop/inside.txt")));
    let after_working = everything_read_by(&shell, &agent)?;
    run("file.close-solution", &[]);
    shell.settle();
    told.extend(after_opening);
    told.extend(after_working);
    told.extend(everything_read_by(&shell, &agent)?);
    Ok(without_folders(&told, &shell, &files))
}

/// Covers SOLSTATE-027 and MCPOPTIONS-059: for an agent, the documents in the folders that it may use come back in their order, also through a link that stays
/// in them, and no others. The one that was used last of them is active, because the active one does not come back (SOLSTATE-028).
#[test]
fn open_project_solution_when_an_agent_opens_it_should_bring_back_only_documents_in_its_folders() {
    for (folders, expected) in [(vec!["Shop", GRANTED], ALLOWED.to_vec()), (vec!["Shop"], ALLOWED[..2].to_vec())] {
        // Arrange
        let files = solution_where(Forbidden::Existing).expect("the files can be prepared");
        let shell = start(&files).expect("the app starts");

        // Act
        let agent = open_as_an_agent(&shell, &files, &folders).expect("the agent opens the solution");
        wait_for_tabs(&shell, &tab_names(&expected));

        // Assert
        let documents = shell.state("shell.documents");
        assert_eq!(tabs_in(&documents), tab_names(&expected), "the agent has {folders:?}");
        assert_eq!(documents.get("active"), Some(&json!(path_text(&files, expected[0]))), "the agent has {folders:?}");
        let told = everything_read_by(&shell, &agent).expect("the agent is answered");
        assert_eq!(leaks_in(&told), Vec::new(), "the agent has {folders:?}");
    }
}

/// Covers MCPOPTIONS-059: the folders are those of the agent that opens the solution, not of another one that is connected too.
#[test]
fn open_project_solution_when_another_agent_has_more_folders_should_use_those_of_the_one_that_opens_it() {
    // Arrange
    let files = solution_where(Forbidden::Existing).expect("the files can be prepared");
    let shell = start(&files).expect("the app starts");
    let other = shell.attach_with(vec![files.path(GRANTED), files.path("Outside")]).expect("the agent can attach");

    // Act
    open_as_an_agent(&shell, &files, &["Shop"]).expect("the agent opens the solution");
    wait_for_tabs(&shell, &tab_names(&ALLOWED[..2]));

    // Assert
    assert_eq!(tabs(&shell), tab_names(&ALLOWED[..2]));
    assert!(shell.ask(&other, AutomationRequest::ListStates).is_ok(), "the other agent is still connected");
}

/// Returns the name of what an agent was told, with a short part of `one` and of `other` from a little before the place where they part.
fn parting<'told>(one: &'told (String, String), other: &(String, String)) -> (&'told str, String, String) {
    let same = one.1.chars().zip(other.1.chars()).take_while(|(first, second)| first == second).count();
    let part = |told: &str| told.chars().skip(same.saturating_sub(120)).take(400).collect();
    (one.0.as_str(), part(&one.1), part(&other.1))
}
/// Checks that `told`, what an agent was told, holds no trace of the files in [`FORBIDDEN`] and is what an agent is told when they were never open, and that
/// the documents of the agent came back, without which that would mean little.
fn assert_nothing_is_told(told: &[(String, String)], when_never_open: &[(String, String)]) {
    assert_eq!(leaks_in(told), Vec::new());
    assert_eq!(told.len(), when_never_open.len());
    let differences: Vec<_> = told.iter().zip(when_never_open).filter(|(one, other)| one != other).map(|(one, other)| parting(one, other)).collect();
    assert!(differences.is_empty(), "told, and told when the files were never open: {differences:#?}");
    let documents = told.iter().find(|(name, _)| name == "shell.documents").map_or("", |(_, value)| value.as_str());
    assert!(documents.contains("given.txt"), "the documents that the agent may use came back: {documents}");
}

/// Covers SOLSTATE-027, "because it could read the others": in no state and no answer does an agent find a trace of documents outside its folders. Everything
/// it is told is the same as if they had never been open.
#[test]
fn open_project_solution_when_other_documents_exist_should_tell_an_agent_nothing_about_them() {
    // Arrange
    let when_never_open = told_to_an_agent(Forbidden::NeverOpen).expect("the agent is answered");

    // Act
    let told = told_to_an_agent(Forbidden::Existing).expect("the agent is answered");

    // Assert
    assert_nothing_is_told(&told, &when_never_open);
}

/// Covers SOLSTATE-027 and SOLSTATE-023 for files outside the agent's folders that are gone: the message about files that are gone counts only its own.
#[test]
fn open_project_solution_when_other_documents_are_gone_should_tell_an_agent_nothing_about_them() {
    // Arrange
    let when_never_open = told_to_an_agent(Forbidden::NeverOpen).expect("the agent is answered");

    // Act
    let told = told_to_an_agent(Forbidden::Missing).expect("the agent is answered");

    // Assert
    assert_nothing_is_told(&told, &when_never_open);
}
/// Opens the solution for an agent where the forbidden files are as `forbidden` says, and returns how many requests the agent sends until its documents are
/// back when Rustide does one piece of work between two of them, or `None` when they come back only after some time has passed, or never.
///
/// # Errors
///
/// Returns why the app could not be started.
fn requests_until_back(forbidden: Forbidden) -> Result<Option<usize>, Box<dyn Error>> {
    let files = solution_where(forbidden)?;
    let shell = start(&files)?;
    let connection = AgentConnectionId::new(9_000_000);
    let load = files.load();
    shell.context.update(|app| {
        AgentFolders::give(app, connection, vec![FolderPlace::new(files.path(GRANTED))]);
        CommandDispatcher::run_for(app, CommandOrigin::Agent(Some(connection)), |agent_app| {
            shell.workbench.solution.update(agent_app, |service, solution_context| service.open_load(load, solution_context));
        });
    });
    let expected = tab_names(&ALLOWED);
    for request_count in 1..=100_000 {
        let request = AutomationRequest::ReadState { state: "shell.documents".to_owned(), start: None, count: None };
        let answer = shell.context.update(|app| answer_request(request, app));
        if matches!(&answer, AutomationResponse::State { value, .. } if tabs_in(value) == expected) {
            return Ok(Some(request_count));
        }
        if !shell.context.executor().tick() {
            break;
        }
    }
    Ok(None)
}

/// Covers SOLSTATE-027 for an agent that counts its requests: how long its own documents take does not depend on the others.
#[test]
fn open_load_when_an_agent_counts_its_requests_should_take_as_many_whatever_other_documents_there_were() {
    // Arrange
    let expected = requests_until_back(Forbidden::NeverOpen).expect("the app starts");

    for forbidden in [Forbidden::Existing, Forbidden::Missing] {
        // Act
        let request_count = requests_until_back(forbidden).expect("the app starts");

        // Assert
        assert!(request_count.is_some(), "the documents come back without waiting, the forbidden files: {forbidden:?}");
        assert_eq!(request_count, expected, "the forbidden files: {forbidden:?}");
    }
}

/// Returns the content of a file of remembered documents that holds `documents`.
fn content_with(documents: &[Value]) -> Vec<u8> {
    json!({ "kind": "open-documents", "format": 1, "documents": documents }).to_string().into_bytes()
}

/// Returns a remembered document whose path is `path`.
fn entry(path: &Value) -> Value {
    json!({ "path": path, "isPinned": false, "recency": 0 })
}

/// Returns entries that another program could have written between two that make sense, each group with what it is.
fn hostile_entries(files: &SolutionOnDisk) -> Vec<(&'static str, Vec<Value>)> {
    let outside = path_text(files, "Outside/foreign.txt");
    let long = "a".repeat(1_048_576);
    let mut wrong_types: Vec<Value> = [json!(7), json!(null), json!(true), json!([outside]), json!({ "path": outside })].iter().map(entry).collect();
    wrong_types.extend([json!(null), json!(7), json!([]), json!({}), json!(outside), json!([[[[outside]]]])]);
    wrong_types.push(json!({ "path": outside, "isPinned": "yes", "recency": -1, "place": 7 }));
    let network = [r"\\rustide-test.invalid\share\foreign.txt", "//rustide-test.invalid/share/foreign.txt", r"\\?\UNC\rustide-test.invalid\share\foreign.txt"];
    let devices = ["NUL", "nul.txt", "CON", "COM1", "Sub/AUX", r"\\.\NUL", r"\\?\GLOBALROOT\Device\Null", "/dev/null", "/dev/zero", "inside.txt:stream"];
    let spelled = [format!(r"\\?\{outside}"), outside.to_uppercase(), format!("{outside}."), "../Outside/foreign.txt".to_owned(), "\u{0}".to_owned()];
    vec![
        ("very long paths", vec![entry(&json!(long)), entry(&json!(format!("{outside}/{long}")))]),
        ("wrong types", wrong_types),
        ("network paths", network.iter().map(|path| entry(&json!(path))).collect()),
        ("device names", devices.iter().map(|path| entry(&json!(path))).collect()),
        ("other spellings of a file outside", spelled.iter().map(|path| entry(&json!(path))).collect()),
    ]
}

/// Covers SOLSTATE-027 and SOLSTATE-032 for a file with the right mark that no Rustide would write: the documents that make sense and are in the agent's
/// folders come back, and nothing else.
#[test]
fn open_project_solution_when_what_is_remembered_is_hostile_should_bring_back_only_what_an_agent_may_use() {
    let given = |files: &SolutionOnDisk| entry(&json!(path_text(files, "Granted/given.txt")));
    let names = solution();
    for (case, entries) in hostile_entries(&names) {
        // Arrange
        let documents: Vec<Value> = [entry(&json!("inside.txt"))].into_iter().chain(entries).chain([given(&names)]).collect();
        names.remember("documents.json", &content_with(&documents));
        let shell = start(&names).expect("the app starts");
        let expected = tab_names(&["Shop/inside.txt", "Granted/given.txt"]);

        // Act
        let agent = open_as_an_agent(&shell, &names, &["Shop", GRANTED]).expect("the agent opens the solution");
        wait_for_tabs(&shell, &expected);

        // Assert
        assert_eq!(tabs(&shell), expected, "case: {case}");
        let told = everything_read_by(&shell, &agent).expect("the agent is answered");
        assert_eq!(leaks_in(&told), Vec::new(), "case: {case}");
        assert!(!told.iter().any(|(_, value)| value.contains("rustide-test.invalid")), "case: {case}");
    }
}

/// Covers SOLSTATE-032 for very many documents: those in front that the agent may use come back, and the thousands outside leave no trace.
#[test]
fn open_project_solution_when_very_many_documents_are_remembered_should_bring_back_those_an_agent_may_use() {
    // Arrange
    let files = solution();
    let outside = (0..100_000).map(|number| entry(&json!(path_text(&files, &format!("Outside/{number}.txt")))));
    let documents: Vec<Value> = [entry(&json!("inside.txt")), entry(&json!("Sub/deeper.txt"))].into_iter().chain(outside).collect();
    files.remember("documents.json", &content_with(&documents));
    let shell = start(&files).expect("the app starts");
    let expected = tab_names(&ALLOWED[..2]);

    // Act
    let agent = open_as_an_agent(&shell, &files, &["Shop", GRANTED]).expect("the agent opens the solution");
    wait_for_tabs(&shell, &expected);

    // Assert
    assert_eq!(tabs(&shell), expected);
    assert_eq!(leaks_in(&everything_read_by(&shell, &agent).expect("the agent is answered")), Vec::new());
}

/// Covers SOLSTATE-005 and SOLSTATE-032: what has no mark of this computer, or is too long, counts as not there, without a word to an agent or to a person.
#[test]
fn open_project_solution_when_what_is_remembered_is_not_to_be_believed_should_bring_nothing_back() {
    let good = content_with(&[entry(&json!("inside.txt"))]);
    let too_long = [good.clone(), vec![b' '; 16 * 1_048_576]].concat();
    for (case, content, is_marked) in [("no mark", good, false), ("too long", too_long, true), ("no JSON", b"documents".to_vec(), true)] {
        for is_agent in [true, false] {
            // Arrange
            let files = solution();
            if is_marked {
                files.remember("documents.json", &content);
            } else {
                files.write(REMEMBERED, &content);
            }
            let shell = start(&files).expect("the app starts");

            // Act
            if is_agent {
                open_as_an_agent(&shell, &files, &["Shop", GRANTED]).expect("the agent opens the solution");
            } else {
                open_as_a_person(&shell, &files);
            }

            // Assert
            assert_eq!(tabs(&shell), Vec::<String>::new(), "case: {case}, an agent: {is_agent}");
            let status = shell.state("shell.status-bar").to_string();
            assert!(!status.contains("no longer") && !status.contains("inside.txt"), "case: {case}, an agent: {is_agent}: {status}");
        }
    }
}

/// Opens the solution `files` in `shell` as a person and lets it load.
fn open_as_a_person(shell: &McpShell, files: &SolutionOnDisk) {
    assert_eq!(open_solution_as_a_person(&shell.context, &files.solution_path()), CommandOutcome::Completed);
    assert_eq!(wait_for_the_solution(&shell.context, &shell.workbench), Ok(()));
    shell.settle();
}

/// A place in the network of this computer that writes down whoever asks for it, which Windows alone has: a named pipe with a program that waits at it.
struct WatchedPlace {
    /// The program.
    program: Child,
    /// The name of the pipe.
    name: String,
    /// The file with a line for the start of the program and for each time that somebody asked.
    log: PathBuf,
}

impl WatchedPlace {
    /// Starts the program, which writes into the folder `Watch` of `files`, and waits until it is there.
    ///
    /// # Errors
    ///
    /// Returns why the program does not run.
    fn new(files: &SolutionOnDisk) -> Result<Self, Box<dyn Error>> {
        let log = files.write("Watch/log.txt", "");
        let folder = files.path("");
        let name = folder.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let script = files.write("Watch/watch.ps1", WATCHING);
        let program = process::Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File"])
            .arg(script)
            .env("RUSTIDE_TEST_PIPE", &name)
            .env("RUSTIDE_TEST_LOG", &log)
            .current_dir(env::temp_dir())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        let place = Self { program, name, log };
        if place.wait_for("ready") { Ok(place) } else { Err("the program does not start".into()) }
    }

    /// Returns the ways to name the place: as one of this computer, and as one of the network.
    fn paths(&self) -> [String; 2] {
        [format!(r"\\.\pipe\{}", self.name), format!(r"\\localhost\pipe\{}", self.name)]
    }

    /// Asks for the place, which ends the program, and returns every line of the log. The program writes down one after the other, so whoever asked before this
    /// has a line before the last one.
    fn finish(self) -> Vec<String> {
        let deadline = Instant::now() + Duration::from_secs(120);
        while Instant::now() < deadline {
            let opened = OpenOptions::new().read(true).write(true).open(&self.paths()[0]);
            if opened.is_ok_and(|mut pipe| pipe.write_all(b"control\n").is_ok()) && self.wait_for("control") {
                break;
            }
            thread::park_timeout(Duration::from_millis(20));
        }
        fs::read_to_string(&self.log).unwrap_or_default().lines().map(str::to_owned).collect()
    }

    /// Waits until the log has the line `line`, and returns whether it ever has.
    fn wait_for(&self, line: &str) -> bool {
        let deadline = Instant::now() + Duration::from_secs(120);
        while Instant::now() < deadline {
            if fs::read_to_string(&self.log).is_ok_and(|log| log.lines().any(|written| written == line)) {
                return true;
            }
            thread::park_timeout(Duration::from_millis(20));
        }
        false
    }
}

impl Drop for WatchedPlace {
    fn drop(&mut self) {
        let _has_ended = self.program.kill().is_ok();
        let _is_gone = self.program.wait().is_ok();
    }
}

/// Covers SOLSTATE-027 with SOLSTATE-033 for network paths and pipes: Rustide does not even ask whether such a file is there when an agent opened the solution.
/// Asking would tell another computer who the user is.
#[test]
fn open_project_solution_when_a_document_is_in_the_network_should_not_ask_for_it_for_an_agent() {
    // Only Windows has places whose name leads into the network.
    if !cfg!(windows) {
        return;
    }
    // Arrange
    let files = solution();
    let place = WatchedPlace::new(&files).expect("the place can be watched");
    let watched = place.paths().map(|path| entry(&json!(path)));
    let documents: Vec<Value> = [entry(&json!("inside.txt"))].into_iter().chain(watched).chain([entry(&json!("Sub/deeper.txt"))]).collect();
    files.remember("documents.json", &content_with(&documents));
    let shell = start(&files).expect("the app starts");
    let expected = tab_names(&ALLOWED[..2]);

    // Act
    open_as_an_agent(&shell, &files, &["Shop", GRANTED]).expect("the agent opens the solution");
    wait_for_tabs(&shell, &expected);

    // Assert
    assert_eq!(tabs(&shell), expected);
    assert_eq!(place.finish(), ["ready", "control"], "only the test itself asked");
}

/// Covers SOLSTATE-027 and SOLSTATE-031: what is remembered stays as it was, to the byte, when an agent opened the solution, whatever it opens and closes then,
/// and however the solution or Rustide is closed.
#[test]
fn open_project_solution_when_an_agent_opens_it_should_leave_what_is_remembered() {
    for is_exiting in [false, true] {
        // Arrange
        let files = solution_where(Forbidden::Existing).expect("the files can be prepared");
        let new = files.write("Shop/new.txt", "new\n").to_string_lossy().into_owned();
        let before = fs::read(files.path(REMEMBERED)).expect("it was remembered");
        let shell = start(&files).expect("the app starts");

        // Act
        let agent = open_as_an_agent(&shell, &files, &["Shop", GRANTED]).expect("the agent opens the solution");
        wait_for_tabs(&shell, &tab_names(&ALLOWED));
        let opened = shell.run_as(&agent, "file.open-file", &at(&new));
        let closed = ["Shop/inside.txt", "Granted/given.txt"].map(|name| shell.run_as(&agent, "window.close-document", &at(&path_text(&files, name))));
        shell.settle();
        let while_open = fs::read(files.path(REMEMBERED)).ok();
        if is_exiting {
            shell.context.update(exit_rustide);
        } else {
            let outcome = shell.run_as(&agent, "file.close-solution", &[]);
            assert!(matches!(outcome, Some(RunOutcome::Completed { .. })), "the agent closes the solution: {outcome:?}");
        }
        shell.settle();

        // Assert
        assert!(while_open.as_ref() == Some(&before), "while the solution is open, exiting: {is_exiting}: {:?}", remembered(&files));
        assert!(fs::read(files.path(REMEMBERED)).ok() == Some(before), "afterwards, exiting: {is_exiting}: {:?}", remembered(&files));
        let outcomes: Vec<_> = [opened].into_iter().chain(closed).collect();
        assert!(outcomes.iter().all(|outcome| matches!(outcome, Some(RunOutcome::Completed { .. }))), "exiting: {is_exiting}: {outcomes:?}");
    }
}

/// Covers SOLSTATE-027, SOLSTATE-031 and MCPOPTIONS-059: after an agent had the solution open, everything comes back for a person who opens it. The agent that
/// is still connected can change none of the documents outside its folders.
#[test]
fn open_project_solution_when_a_person_opens_it_after_an_agent_should_bring_everything_back() {
    // Arrange
    let files = solution_where(Forbidden::Existing).expect("the files can be prepared");
    let mut expected = remembered(&files);
    expected.retain(|name| name != file_name(GONE));
    let shell = start(&files).expect("the app starts");
    let agent = open_as_an_agent(&shell, &files, &["Shop", GRANTED]).expect("the agent opens the solution");
    wait_for_tabs(&shell, &tab_names(&ALLOWED));
    for name in ALLOWED {
        shell.run_as(&agent, "window.close-document", &at(&path_text(&files, name)));
    }
    shell.run_as(&agent, "file.close-solution", &[]);
    shell.settle();
    let between = tabs(&shell);

    // Act
    open_as_a_person(&shell, &files);
    wait_for_tabs(&shell, &expected);

    // Assert
    assert_eq!(between, Vec::<String>::new());
    assert_eq!(tabs(&shell), expected);
    for name in ["Outside/foreign.txt", "GrantedNot/lookalike.txt", "Shop/leads-out/behind-link.txt"] {
        let path = path_text(&files, name);
        shell.run("window.activate-document", &at(&path));
        let outcome = shell.run_as(&agent, "editor.insert-text", &[("path", &path), ("text", "by an agent ")]);
        assert!(matches!(&outcome, Some(RunOutcome::Failed { message }) if message.contains(OUTSIDE_REFUSAL)), "{name}: {outcome:?}");
        let shown = shell.state("shell.documents").to_string();
        assert!(!shown.contains("by an agent"), "{name}");
    }
}

/// Covers SOLSTATE-006 for a document that came back with the solution: the text of a file in `.rt` stays closed to an agent also while the user has it open. A
/// file outside the folders of the agent that the user has open is no secret from it (MCPOPTIONS-059).
#[test]
fn open_project_solution_when_a_person_opens_it_should_keep_the_text_of_a_file_in_the_closed_folder_from_an_agent() {
    // Arrange
    let files = solution();
    let [open, closed] = ["Outside/foreign.txt", "Shop/.rt/saves/closed-save.txt"];
    remember(&files, &[closed, open]).expect("the folder is writable");
    let shell = start(&files).expect("the app starts");
    let agent = shell.attach().expect("the agent can attach");

    // Act
    open_as_a_person(&shell, &files);
    let are_back = wait_for_tabs(&shell, &tab_names(&[closed, open]));
    shell.run("window.activate-document", &at(&path_text(&files, open)));
    shell.run("window.activate-document", &at(&path_text(&files, closed)));

    // Assert
    let told = everything_read_by(&shell, &agent).expect("the agent is answered");
    let places = |name: &str| told.iter().filter(|(_, value)| value.contains(text_of(name).trim_end())).map(|(state, _)| state.as_str()).collect::<Vec<_>>();
    assert!(are_back, "both documents come back for a person: {:?}", tabs(&shell));
    assert!(places(open).contains(&"shell.documents"), "the agent reads what the user has open");
    assert_eq!(places(closed), Vec::<&str>::new(), "the states that show the text of a file in .rt");
}

/// Covers SOLSTATE-027 for a Rustide without a window, set up as the command-line program does: whoever opens the solution, no document comes back, and what is
/// remembered stays as it was, whatever is opened and closed then.
#[test]
fn open_project_solution_when_there_is_no_window_should_open_nothing_and_leave_what_is_remembered() {
    // Arrange
    let files = solution_where(Forbidden::Existing).expect("the files can be prepared");
    let before = fs::read(files.path(REMEMBERED)).expect("it was remembered");
    let context = TestAppContext::single();
    let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
    let workbench = context
        .update(|app| {
            SolutionState::start(app, Some(files.key_folder()));
            Workbench::create_with_git(app, options, git_that_reads_nothing())
        })
        .expect("the workbench can be created");
    let pass = || {
        context.run_until_parked();
        context.executor().advance_clock(Duration::from_secs(20));
        context.run_until_parked();
    };

    // Act
    let opening = open_solution_as_a_person(&context, &files.solution_path());
    let loading = wait_for_the_solution(&context, &workbench);
    pass();
    let after_opening = tabs_in(&read_state(&context, "shell.documents"));
    run_command(&context, "file.open-file", &at(&path_text(&files, "Shop/inside.txt")));
    pass();
    let after_working = tabs_in(&read_state(&context, "shell.documents"));
    context.update(|app| workbench.solution.update(app, SolutionService::close));
    pass();

    // Assert
    assert_eq!((opening, loading), (CommandOutcome::Completed, Ok(())));
    assert_eq!((after_opening, after_working), (Vec::new(), tab_names(&["Shop/inside.txt"])));
    assert!(fs::read(files.path(REMEMBERED)).ok() == Some(before), "what is remembered: {:?}", remembered(&files));
}
