//! [`ComparedCommitsShell`]: the workbench with a repository of two branches, whose files lie partly in the solution's folder and partly outside, for the tests
//! of what an AI agent may see and do when commits or branches are compared.

use std::{
    error::Error,
    fs, io,
    path::PathBuf,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

use gpui::App;
use rustide_automation::AutomationResponse;
use rustide_commands::{AgentConnectionId, CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_git::{GitProgram, GitServiceOptions, fixtures::TestRepository};
use rustide_platform::FolderWatch;
use rustide_user_interface::{CommandDispatcher, StateRegistry};
use serde_json::{Value, json};

use crate::{
    comparison_for_agents::{ComparisonShell, Place},
    edit_shell::EditShell,
    editor_context_menu::read_state,
};

/// The state with the files of the comparison in the active tab (COMPARE-102).
pub(crate) const FILES: &str = "comparison.files";

/// The command that chooses a file of the comparison.
pub(crate) const CHOOSE: &str = "git.choose-compared-file";

/// The command that compares two branches.
pub(crate) const COMPARE_BRANCHES: &str = "git.compare-branches";

/// The state with the operations of agents.
pub(crate) const OPERATIONS: &str = "editor.agent-commands";

/// The branch at the left.
pub(crate) const BASE: &str = "main";

/// The branch at the right. It is checked out.
pub(crate) const COMPARED: &str = "feature";

/// How long a test waits for Git before it fails in place of hanging.
const WAIT_LIMIT: Duration = Duration::from_secs(100);

/// The pause between two looks at whether Git has answered.
const LOOK_INTERVAL: Duration = Duration::from_millis(5);

/// A file that differs between the two branches. Its names and its texts hold words that nothing else holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct DifferingFile {
    /// Its path in [`BASE`], below the top folder.
    pub(crate) old_path: &'static str,
    /// Its path in [`COMPARED`], below the top folder.
    pub(crate) path: &'static str,
    /// The word in every line of its texts.
    pub(crate) word: &'static str,
    /// What nobody may be told to whom it is closed, in lowercase. Of a file with an open path at the right that is only what the left side says.
    pub(crate) closed_words: &'static [&'static str],
}

/// In the solution's folder, which is `App`.
pub(crate) const HERON: DifferingFile = DifferingFile { old_path: "App/Heron.cs", path: "App/Heron.cs", word: "heron", closed_words: &["heron"] };

/// In the solution's folder as well.
pub(crate) const IBIS: DifferingFile = DifferingFile { old_path: "App/Ibis.cs", path: "App/Ibis.cs", word: "ibis", closed_words: &["ibis"] };

/// In a folder of the solution's folder, which [`ComparedCommitsShell::lead_lane_outside`] makes lead elsewhere.
pub(crate) const TAPIR: DifferingFile = DifferingFile { old_path: "App/Lane/Tapir.cs", path: "App/Lane/Tapir.cs", word: "tapir", closed_words: &["tapir"] };

/// In the folder in which Rustide remembers things, in the solution's folder.
pub(crate) const QUOKKA: DifferingFile = DifferingFile { old_path: "App/.rt/Quokka.cs", path: "App/.rt/Quokka.cs", word: "quokka", closed_words: &["quokka"] };

/// Renamed from outside into the solution's folder.
pub(crate) const WOMBAT: DifferingFile =
    DifferingFile { old_path: "Side/Numbat.cs", path: "App/Wombat.cs", word: "wombat", closed_words: &["numbat", "before wombat"] };

/// Renamed out of the solution's folder.
pub(crate) const JERBOA: DifferingFile =
    DifferingFile { old_path: "App/Pangolin.cs", path: "Side/Jerboa.cs", word: "jerboa", closed_words: &["pangolin", "jerboa"] };

/// Outside the solution's folder.
pub(crate) const OKAPI: DifferingFile = DifferingFile { old_path: "Side/Okapi.cs", path: "Side/Okapi.cs", word: "okapi", closed_words: &["okapi"] };

/// All files that differ, in the order in which Git names them.
pub(crate) const ALL: [DifferingFile; 7] = [QUOKKA, HERON, IBIS, TAPIR, WOMBAT, JERBOA, OKAPI];

/// Those that are closed to an agent that may use only the solution's folder.
pub(crate) const CLOSED: [DifferingFile; 4] = [QUOKKA, WOMBAT, JERBOA, OKAPI];

/// Those that are open to it.
pub(crate) const OPEN: [DifferingFile; 3] = [HERON, IBIS, TAPIR];

impl DifferingFile {
    /// Returns its text in [`BASE`]. Only the fourth line differs from [`DifferingFile::text`], so that Git knows a renamed file again.
    pub(crate) fn old_text(&self) -> String {
        let word = self.word;
        format!("one {word}\ntwo {word}\nthree {word}\nbefore {word}\nfive {word}\nsix {word}\n")
    }

    /// Returns its text in [`COMPARED`].
    pub(crate) fn text(&self) -> String {
        self.old_text().replace("before", "after")
    }

    /// Returns how an agent reads it in [`FILES`] that may use it.
    pub(crate) fn listed(&self) -> Value {
        let is_renamed = self.old_path != self.path;
        json!({ "path": self.path, "oldPath": is_renamed.then_some(self.old_path), "letter": if is_renamed { "R" } else { "M" } })
    }
}

/// Returns the field `name` of `state`, or null when it has none.
pub(crate) fn field(state: &Value, name: &str) -> Value {
    state.get(name).cloned().unwrap_or_default()
}

/// Returns how an agent reads something that is closed to it.
pub(crate) fn withheld() -> Value {
    json!({ "withheld": true })
}

/// Returns the names of those in `told` that hold what is closed of one of `files`, in any letter case.
pub(crate) fn telling(told: &[(String, String)], files: &[DifferingFile]) -> Vec<String> {
    let holds = |value: &str, file: &DifferingFile| file.closed_words.iter().any(|word| value.to_lowercase().contains(word));
    told.iter().filter(|(_, value)| files.iter().any(|file| holds(value, file))).map(|(name, _)| name.clone()).collect()
}

/// Returns the names of those in `told` that hold the changed line of one of `files`, before or after the change. After it, the
/// line of [`WOMBAT`] is no secret, because its new path is open.
pub(crate) fn telling_text(told: &[(String, String)], files: &[DifferingFile]) -> Vec<String> {
    let holds = |value: &str, file: &DifferingFile| {
        let is_right_open = *file == WOMBAT;
        value.contains(&format!("before {}", file.word)) || (!is_right_open && value.contains(&format!("after {}", file.word)))
    };
    told.iter().filter(|(_, value)| files.iter().any(|file| holds(value, file))).map(|(name, _)| name.clone()).collect()
}

/// The workbench with the repository. Its solution lies in `App`, unless a test says otherwise.
pub(crate) struct ComparedCommitsShell {
    /// The workbench, and a folder outside the repository.
    pub(crate) comparison: ComparisonShell,
    /// The repository; removed when the shell is dropped.
    pub(crate) repository: TestRepository,
}

impl ComparedCommitsShell {
    /// Creates the repository and opens a solution in `App`.
    ///
    /// # Errors
    ///
    /// Returns what could not be made.
    pub(crate) fn new() -> Result<Self, Box<dyn Error>> {
        Self::with_solution_in("App")
    }

    /// Creates the repository and opens a solution in its folder `solution_folder`, which is empty for the top folder.
    ///
    /// # Errors
    ///
    /// Returns what could not be made.
    pub(crate) fn with_solution_in(solution_folder: &str) -> Result<Self, Box<dyn Error>> {
        let repository = TestRepository::new()?;
        for file in ALL {
            repository.write(file.old_path, &file.old_text())?;
        }
        repository.git(["add", "--all", "--force"])?;
        repository.git(["commit", "--quiet", "--message", "Start"])?;
        repository.git(["checkout", "--quiet", "-b", COMPARED])?;
        for file in ALL {
            fs::remove_file(repository.path(file.old_path))?;
            repository.write(file.path, &file.text())?;
        }
        repository.git(["add", "--all", "--force"])?;
        repository.git(["commit", "--quiet", "--message", "Go on"])?;
        let folder = if solution_folder.is_empty() { repository.folder() } else { repository.path(solution_folder) };
        fs::create_dir_all(&folder)?;
        let program = Arc::new(repository.program().with_variable("GIT_TRACE", repository.root().join("trace.txt")));
        let (watch, events, _) = FolderWatch::with_reporter();
        let options = GitServiceOptions::new(Arc::<GitProgram>::clone(&program)).with_operation_runner(program).with_folder_watch(watch, events);
        let shell = EditShell::in_folder(folder, "<Solution />", options)?;
        let opened = Self { comparison: ComparisonShell::around(shell)?, repository };
        opened.wait_until("the repository has been read", |waiting| {
            let state = waiting.shell().state("git.repository");
            state.get("isReading") == Some(&json!(false)) && state.to_string().contains(COMPARED)
        });
        Ok(opened)
    }

    /// Returns the workbench.
    pub(crate) const fn shell(&self) -> &EditShell {
        &self.comparison.shell
    }

    /// Returns the ids of the commits of [`BASE`] and [`COMPARED`], the older one first.
    pub(crate) fn commits(&self) -> [String; 2] {
        [BASE, COMPARED].map(|name| self.repository.git(["rev-parse", name]).unwrap_or_default())
    }

    /// Lets the application work until `is_met` holds, for as long as Git takes. `what` says what is waited for.
    ///
    /// # Panics
    ///
    /// Panics when it does not hold after [`WAIT_LIMIT`].
    pub(crate) fn wait_until(&self, what: &str, is_met: impl Fn(&Self) -> bool) {
        let context = &self.shell().context;
        context.executor().allow_parking();
        let deadline = Instant::now() + WAIT_LIMIT;
        loop {
            context.run_until_parked();
            if is_met(self) {
                return;
            }
            assert!(Instant::now() < deadline, "not in time: {what}: {}", self.shell().state(FILES));
            let before = Instant::now();
            thread::park_timeout(LOOK_INTERVAL);
            context.executor().advance_clock(before.elapsed());
        }
    }

    /// Waits until the active tab has read what it compares and the chosen file, and has found the differences. Returns [`FILES`] as a person sees it.
    pub(crate) fn finish(&self) -> Value {
        self.wait_until("the tab has read what it compares", |waiting| waiting.shell().state(FILES).get("isReading") == Some(&json!(false)));
        self.shell().settle();
        self.shell().state(FILES)
    }

    /// Compares [`BASE`] with [`COMPARED`] as a person, and waits for it.
    ///
    /// # Errors
    ///
    /// Returns what the command answered when it did not complete.
    pub(crate) fn compare_as_a_person(&self) -> Result<(), String> {
        let outcome = self.shell().run(COMPARE_BRANCHES, &[("branch", BASE), ("with", COMPARED)]);
        self.finish();
        if outcome == CommandOutcome::Completed { Ok(()) } else { Err(format!("{outcome:?}")) }
    }

    /// Chooses `file` as a person, and waits for it.
    ///
    /// # Errors
    ///
    /// Returns what the command answered when it did not complete.
    pub(crate) fn choose_as_a_person(&self, file: DifferingFile) -> Result<(), String> {
        let outcome = self.shell().run(CHOOSE, &[("path", file.path)]);
        self.finish();
        if outcome == CommandOutcome::Completed { Ok(()) } else { Err(format!("{outcome:?}")) }
    }

    /// Runs the command `id` as an agent, and waits for what it reads when a comparison is in the active tab.
    pub(crate) fn run_as_an_agent(&self, id: &str, pairs: &[(&str, &str)]) -> AutomationResponse {
        let answer = self.comparison.run_as_an_agent(id, pairs);
        if !self.shell().state(FILES).is_null() {
            self.finish();
        }
        answer
    }

    /// Runs the command `id` as the agent of `connection`, without waiting for what it leaves for later.
    pub(crate) fn run_as(&self, connection: AgentConnectionId, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let arguments = pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value));
        let run = |app: &mut App| CommandDispatcher::run(CommandId::new(id), &arguments, app);
        self.shell().context.update(|app| CommandDispatcher::run_for(app, CommandOrigin::Agent(Some(connection)), run))
    }

    /// Returns the operations as the agent of `connection` reads them.
    pub(crate) fn operations_of(&self, connection: AgentConnectionId) -> Vec<Value> {
        self.read_as(connection, OPERATIONS).get("operations").and_then(Value::as_array).cloned().unwrap_or_default()
    }

    /// Waits until none of the operations of the agent of `connection` runs any more, and what they started has come to its end. Returns them.
    pub(crate) fn ended_operations_of(&self, connection: AgentConnectionId) -> Vec<Value> {
        self.wait_until("the operations are over", |waiting| waiting.operations_of(connection).iter().all(|operation| field(operation, "status") != "running"));
        self.shell().settle();
        self.operations_of(connection)
    }

    /// Returns [`FILES`] as an agent reads it that may use the solution's folder.
    pub(crate) fn files(&self) -> Value {
        read_state(self.shell(), FILES)
    }

    /// Returns the state `state` as the agent of `connection` reads it.
    pub(crate) fn read_as(&self, connection: AgentConnectionId, state: &str) -> Value {
        let origin = CommandOrigin::Agent(Some(connection));
        self.shell().context.update(|app| CommandDispatcher::run_for(app, origin, |agent_app| StateRegistry::read(agent_app, state))).unwrap_or_default()
    }

    /// Returns the state `state` as a connected agent reads it: what it needs is looked up in the background first, anew for each reading (COMPARE-105).
    pub(crate) fn read_prepared(&self, state: &str) -> Value {
        let connection = AgentConnectionId::new(1);
        let origin = CommandOrigin::Agent(Some(connection));
        let looking = self.shell().context.update(|app| CommandDispatcher::run_for(app, origin, |agent_app| StateRegistry::prepare(agent_app, state)));
        looking.detach();
        self.shell().settle();
        self.read_as(connection, state)
    }

    /// Returns everything that a connected agent reads, by the name of its state, each as [`ComparedCommitsShell::read_prepared`] reads it.
    pub(crate) fn told_prepared(&self) -> Vec<(String, String)> {
        let states = self.shell().context.read(StateRegistry::states);
        states.into_iter().map(|(id, _)| (id.to_owned(), self.read_prepared(id).to_string())).collect()
    }

    /// Returns everything that an agent reads, by the name of its state, and `answers` beside it.
    pub(crate) fn told(&self, answers: &[&AutomationResponse]) -> Vec<(String, String)> {
        let mut told = self.comparison.read_everything();
        told.extend(answers.iter().map(|answer| ("the answer".to_owned(), format!("{answer:?}"))));
        told
    }

    /// Returns whether Rustide has asked Git for a version of the file at `path`.
    pub(crate) fn has_read(&self, path: &str) -> bool {
        fs::read_to_string(self.repository.root().join("trace.txt"))
            .is_ok_and(|trace| trace.lines().any(|line| line.contains("cat-file") && line.contains(path)))
    }

    /// Puts a link that leads out of the repository in the place of the folder of [`TAPIR`]. Both branches still have the file.
    ///
    /// # Errors
    ///
    /// Returns why that failed.
    pub(crate) fn lead_lane_outside(&self) -> io::Result<()> {
        let lane = self.repository.path("App/Lane");
        fs::remove_dir_all(&lane)?;
        rustide_testkit::link_folder(&self.outside(), &lane)
    }

    /// Returns the folder outside the repository.
    pub(crate) fn outside(&self) -> PathBuf {
        self.comparison.path(Place::Outside, "")
    }
}
