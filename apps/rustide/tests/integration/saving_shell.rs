//! [`SavingShell`]: a workbench with real files that another program changes, for the tests of what Rustide does before it writes over a file (OUTSIDE-040).
//!
//! No folder is really watched here. What another program does stays unnoticed until a test tells Rustide of it, or until Rustide looks by itself. Files are
//! read and written by the work of gpui's executor, which the tests run to its end; only a build and the start of a program wait for other processes.

use std::{
    cell::Cell,
    collections::{BTreeMap, BTreeSet},
    error::Error,
    fmt,
    fs::{self, File},
    path::{Path, PathBuf},
    sync::Arc,
    thread,
    time::{Duration, Instant, SystemTime},
};

use gpui::{TestAppContext, VisualTestContext};
use rustide::Workbench;
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_debug_adapter::fixtures::FakeDebugAdapter;
use rustide_git::{
    ASK_BEFORE_USING_UNSAVED_FILES, ChangeKind, ChangeSection, ChangedFile, GitServiceOptions, RepositoryPath, RepositoryReading,
    fixtures::{FakeOperationRunner, FakeRepositoryReader, RepositorySnapshotFixture, RepositorySnapshotOverrides},
};
use rustide_host_protocol::StartTarget;
use rustide_platform::FolderWatch;
use rustide_testkit::Override;
use rustide_user_interface::{
    CommandDispatcher, ExitProgress, SettingsRegistry, StateRegistry, StatusMessage, exit_progress, fixtures::expect_other_threads, follow_changed_files,
};
use rustide_workspace::{HostLaunchOptions, fixtures::FakeHostProgram};
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::{
    edit_shell::wait_for_the_end_of_the_language_host,
    workbench::{open_solution_as_a_person, open_window, wait_until_loaded},
};

/// How long a test waits for what other processes do. It only keeps a broken test from hanging.
const WAIT_LIMIT: Duration = Duration::from_secs(90);

/// An agent that was given no folders of its own: it may use the solution's folder.
pub(crate) const AGENT: CommandOrigin = CommandOrigin::Agent(None);

/// How the kind of every question begins that is asked before the version of another program is written over (OUTSIDE-103).
pub(crate) const SAVE_OVER_CHANGES: &str = "documents.save-over-changes";

/// The kind of the question that Rustide asks by itself about a file that another program changed (OUTSIDE-103).
pub(crate) const CHANGED_ON_DISK: &str = "documents.changed-on-disk";

/// The text of every file when it is opened.
pub(crate) const OPENED: &str = "first line\nsecond line\n";

/// What the user types at the start of a file.
pub(crate) const TYPED: &str = "typed by the user ";

/// The text that another program writes to a file. Its length is another one than those of [`OPENED`] and [`mine`].
pub(crate) const THEIRS: &str = "first line\nwritten by another program\nsecond line\nthird line\n";

/// The text that another program writes after [`THEIRS`].
pub(crate) const THEIRS_AGAIN: &str = "written by another program once more, and nothing else is left\n";

/// Three files in the solution's folder. They are opened in this order, so the last one is the active document.
pub(crate) const FIRST: &str = "work/First.txt";

/// The second file.
pub(crate) const SECOND: &str = "work/Second.txt";

/// The third file.
pub(crate) const THIRD: &str = "work/Third.txt";

/// A file outside the solution's folder, which no agent may use here. Its name is part of no other text of these tests.
pub(crate) const OUTSIDE: &str = "elsewhere/Zebra.txt";

/// The project whose program can be started.
const PROJECT: &str = "work/Zeta.csproj";

/// The solution file.
const SOLUTION: &str = "work/Harbor.slnx";

/// Returns the text of a file with the user's edits.
pub(crate) fn mine() -> String {
    format!("{TYPED}{OPENED}")
}

/// Something a person does that saves the documents with unsaved changes, alone or before it goes on with something else.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Way {
    /// Save, for the active document.
    Save,
    /// Save All.
    SaveAll,
    /// Closing the active document, with the answer Save.
    CloseDocument,
    /// Exiting, with the answer Save.
    Exit,
    /// Building the solution, which saves without a question (BUILD-020).
    Build,
    /// Starting the program with the debugger, which builds first.
    Start,
    /// Staging all files, with the answer Save (GITBASE-050).
    StageAll,
    /// Staging all files while the question of GITBASE-050 is switched off, so that they are saved at once (GITBASE-053).
    StageAllWithoutAsking,
    /// Committing all changes, with the answer Save.
    CommitAll,
}

impl Way {
    /// Every way.
    pub(crate) const ALL: [Self; 9] =
        [Self::Save, Self::SaveAll, Self::CloseDocument, Self::Exit, Self::Build, Self::Start, Self::StageAll, Self::StageAllWithoutAsking, Self::CommitAll];
    /// The ways that save every document with unsaved changes.
    pub(crate) const ALL_DOCUMENTS: [Self; 4] = [Self::SaveAll, Self::Exit, Self::Build, Self::StageAll];

    /// Returns the command that it runs.
    const fn command(self) -> &'static str {
        match self {
            Self::Save => "file.save",
            Self::SaveAll => "file.save-all",
            Self::CloseDocument => "window.close-document",
            Self::Exit => "file.exit",
            Self::Build => "build.build-solution",
            Self::Start => "debug.start",
            Self::StageAll | Self::StageAllWithoutAsking => "git.stage-all",
            Self::CommitAll => "git.commit-all",
        }
    }

    /// Returns whether it only saves, so that nothing can go on afterwards.
    pub(crate) const fn only_saves(self) -> bool {
        matches!(self, Self::Save | Self::SaveAll)
    }

    /// Returns whether it needs a project that can be built and started.
    const fn needs_a_project(self) -> bool {
        matches!(self, Self::Build | Self::Start)
    }
}

/// How Rustide has learned of the change of another program before a document is saved. The user has not decided in any case.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Noticed {
    /// It has not.
    Never,
    /// It has, and the question about it waits for a quiet moment (QUESTION-040).
    QuestionWaits,
    /// It has asked, and an agent gave the answer "Keep My Edits", which decides nothing (OUTSIDE-023).
    KeptByAnAgent,
}

/// The open question.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AskedQuestion {
    /// Its number.
    pub(crate) number: u64,
    /// Its kind.
    pub(crate) kind: String,
    /// The names of the files that it lists, sorted.
    pub(crate) files: Vec<String>,
}

impl AskedQuestion {
    /// Returns whether it asks before the versions of other programs of exactly the files `names` are written over. The names are paths as
    /// [`SavingShell::path`] takes them.
    pub(crate) fn is_about_saving_over(&self, names: &[&str]) -> bool {
        let mut expected: Vec<String> = names.iter().map(|name| file_name(name)).collect();
        expected.sort();
        self.kind.starts_with(SAVE_OVER_CHANGES) && self.files == expected
    }
}

/// What there is of a document and its file.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Seen {
    /// The text of the document, or `None` when it is not open.
    pub(crate) text: Option<String>,
    /// Whether the document has unsaved changes, or `None` when it is not open.
    pub(crate) is_unsaved: Option<bool>,
    /// The whole content of the file, or `None` when it is not there or cannot be read.
    pub(crate) on_disk: Option<Vec<u8>>,
}

impl Seen {
    /// Returns an open document with the user's edits, whose file holds `on_disk`.
    pub(crate) fn unsaved_over(on_disk: &str) -> Self {
        Self { text: Some(mine()), is_unsaved: Some(true), on_disk: Some(on_disk.as_bytes().to_vec()) }
    }

    /// Returns an open document without unsaved changes, whose text and file are `text`.
    pub(crate) fn saved(text: &str) -> Self {
        Self { text: Some(text.to_owned()), is_unsaved: Some(false), on_disk: Some(text.as_bytes().to_vec()) }
    }
}

impl fmt::Debug for Seen {
    /// Shows the content of the file as text, so that a failed test can be read.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let on_disk = self.on_disk.as_ref().map(|content| String::from_utf8_lossy(content));
        formatter.debug_struct("Seen").field("text", &self.text).field("is_unsaved", &self.is_unsaved).field("on_disk", &on_disk).finish()
    }
}

/// The workbench with a solution in the folder `work` and the folder `elsewhere` beside it, both with files.
pub(crate) struct SavingShell {
    /// The application.
    pub(crate) context: TestAppContext,
    /// The main window, unless Rustide runs without one.
    window: Option<VisualTestContext>,
    /// What the application is made of.
    workbench: Workbench,
    /// Takes the operations of Git, which change nothing.
    operations: FakeOperationRunner,
    /// Whether an operation of Git was started.
    has_operation: Cell<bool>,
    /// The debugger of every session.
    fake_adapter: FakeDebugAdapter,
    /// The program that stands for the language host and for the process of a build, when there is a project.
    _host: Option<FakeHostProgram>,
    /// The folder that holds both folders; removed when the shell is dropped.
    root: TempDir,
}

impl SavingShell {
    /// Creates the workbench with its window, and what `way` needs.
    ///
    /// # Errors
    ///
    /// Returns what could not be set up.
    pub(crate) fn new(way: Way) -> Result<Self, Box<dyn Error>> {
        let mut shell = Self::without_a_window(way)?;
        let mut window = open_window(&shell.context, &shell.workbench).ok_or("the main window did not open")?;
        window.update(|opened, _| opened.activate_window());
        window.run_until_parked();
        shell.window = Some(window);
        // Nobody has pressed anything for a long time, so Rustide may ask by itself (QUESTION-040).
        shell.context.executor().advance_clock(Duration::from_mins(1));
        shell.settle();
        Ok(shell)
    }

    /// Creates the workbench as [`Self::new`] does, but without a window, as an agent's own Rustide runs.
    ///
    /// # Errors
    ///
    /// Returns what could not be set up.
    pub(crate) fn without_a_window(way: Way) -> Result<Self, Box<dyn Error>> {
        let root = tempfile::tempdir()?;
        let project = path_below(root.path(), PROJECT);
        let projects = if way.needs_a_project() { "<Project Path=\"Zeta.csproj\" />" } else { "" };
        for (name, text) in [(SOLUTION, format!("<Solution>{projects}</Solution>")), (PROJECT, "<Project />".to_owned())] {
            write_file(&path_below(root.path(), name), &text)?;
        }
        for name in [FIRST, SECOND, THIRD, OUTSIDE] {
            write_file(&path_below(root.path(), name), OPENED)?;
        }
        let target = StartTarget { command: "Zeta.exe".to_owned(), arguments: Vec::new(), working_directory: "bin".to_owned(), is_console_program: true };
        let host = way
            .needs_a_project()
            .then(|| FakeHostProgram::reporting_programs(&[(&project, Some(target))]).and_then(FakeHostProgram::succeeding_at_builds))
            .transpose()?;
        let shell = Self::open(root, host)?;
        if way.needs_a_project() && !shell.wait_until(|waiting| waiting.state("debug.startup-items").get("itemCount") == Some(&json!(1))) {
            return Err("the solution has no program that can be started".into());
        }
        if way == Way::StageAllWithoutAsking {
            shell.context.update(|app| SettingsRegistry::set(app, &ASK_BEFORE_USING_UNSAVED_FILES, false));
        }
        if way == Way::CommitAll {
            shell.run("git.set-commit-message", &[("text", "Describe the harbor")]);
        }
        Ok(shell)
    }

    /// Opens the solution below `root`, with `host` as the language host or one that cannot be started. Its repository was read and has all files as changed.
    ///
    /// # Errors
    ///
    /// Returns what could not be set up.
    fn open(root: TempDir, host: Option<FakeHostProgram>) -> Result<Self, Box<dyn Error>> {
        let context = TestAppContext::single();
        let options = if let Some(program) = &host {
            expect_other_threads(&context);
            program.launch_options()
        } else {
            HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"))
        };
        let (reader, operations, fake_adapter) = (FakeRepositoryReader::default(), FakeOperationRunner::default(), FakeDebugAdapter::answering());
        let (watch, events, _) = FolderWatch::with_reporter();
        let git = GitServiceOptions::new(Arc::new(reader.clone())).with_operation_runner(Arc::new(operations.clone())).with_folder_watch(watch, events);
        let workbench = context.update(|app| Workbench::create_with_debugger(app, options, git, fake_adapter.connector()))?;
        let opened = open_solution_as_a_person(&context, &path_below(root.path(), SOLUTION));
        if opened != CommandOutcome::Completed {
            return Err(format!("the solution does not open: {opened:?}").into());
        }
        wait_until_loaded(&context, &workbench);
        if host.is_none() {
            wait_for_the_end_of_the_language_host(&context, &root.path().join("work"))?;
        }
        let shell = Self { context, window: None, workbench, operations, has_operation: Cell::new(false), fake_adapter, _host: host, root };
        let changed = |name: &str| ChangedFile {
            path: RepositoryPath::from_bytes(file_name(name).into_bytes()),
            old_path: None,
            section: ChangeSection::Changes,
            kind: ChangeKind::Modified,
        };
        let snapshot = RepositorySnapshotFixture::default().create_with(RepositorySnapshotOverrides {
            top_folder: Override::Fixed(shell.root.path().join("work")),
            files: Override::Fixed([FIRST, SECOND, THIRD].map(changed).to_vec()),
            ..RepositorySnapshotOverrides::default()
        });
        let read = reader.next_read().ok_or("the repository is not read")?;
        if !read.answer(RepositoryReading::Ready(Box::new(snapshot))) {
            return Err("nobody wants to know about the repository".into());
        }
        shell.settle();
        Ok(shell)
    }

    /// Returns the path of `name`, whose parts are separated by slashes, below the folder that holds both folders.
    pub(crate) fn path(&self, name: &str) -> PathBuf {
        path_below(self.root.path(), name)
    }

    /// Returns the path of `name` as the argument of a command.
    fn argument(&self, name: &str) -> String {
        self.path(name).to_string_lossy().into_owned()
    }

    /// Lets everything happen that waits: the work that was started, what waits for a time, and a question that Rustide asks by itself.
    pub(crate) fn settle(&self) {
        for _ in 0..5 {
            self.context.run_until_parked();
            self.context.executor().advance_clock(Duration::from_secs(2));
        }
        self.context.run_until_parked();
    }

    /// Waits until `is_met` holds, which depends on other processes, and returns whether it ever does.
    pub(crate) fn wait_until(&self, is_met: impl Fn(&Self) -> bool) -> bool {
        let deadline = Instant::now() + WAIT_LIMIT;
        loop {
            self.context.run_until_parked();
            if is_met(self) {
                return true;
            }
            if Instant::now() >= deadline {
                return false;
            }
            thread::park_timeout(Duration::from_millis(5));
            self.context.executor().advance_clock(Duration::from_millis(5));
        }
    }

    /// Returns the value of the state `state`, or null when it is not registered.
    pub(crate) fn state(&self, state: &str) -> Value {
        self.context.read(|app| StateRegistry::read(app, state)).unwrap_or_default()
    }

    /// Returns the text in the status bar.
    pub(crate) fn status(&self) -> String {
        self.context.read(|app| StatusMessage::text(app).to_string())
    }

    /// Runs the command `id` with the arguments `pairs` for `origin` while exactly `permissions` are on, and lets what it started settle.
    pub(crate) fn run_for(&self, origin: CommandOrigin, permissions: &[&'static str], id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let arguments = pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value));
        let names_on: BTreeSet<&'static str> = permissions.iter().copied().collect();
        let outcome = self.context.update(|app| {
            CommandDispatcher::run_with_permissions(app, origin, names_on, |origin_app| CommandDispatcher::run(CommandId::new(id), &arguments, origin_app))
        });
        self.settle();
        outcome
    }

    /// Runs the command `id` with the arguments `pairs` as a person does.
    pub(crate) fn run(&self, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        self.run_for(CommandOrigin::User, &[], id, pairs)
    }

    /// Returns the name of every permission there is, without those in `left_out`.
    pub(crate) fn permissions_without(&self, left_out: &[&str]) -> Vec<&'static str> {
        let all = self.context.read(|app| CommandDispatcher::permissions(app).iter().map(|permission| permission.name).collect::<Vec<_>>());
        all.into_iter().filter(|name| !left_out.contains(name)).collect()
    }

    /// Presses `keys` in the main window and lets what they started settle.
    pub(crate) fn press(&mut self, keys: &str) {
        if let Some(window) = &mut self.window {
            window.simulate_keystrokes(keys);
        }
        self.settle();
    }

    /// Opens the file `name` as a person does, without changing it.
    pub(crate) fn open_file(&self, name: &str) {
        self.run("file.open-file", &[("path", &self.argument(name))]);
        assert_eq!(self.seen(name).is_unsaved, Some(false), "{name} was not opened");
    }

    /// Opens the file `name`, or shows its document, and types [`TYPED`] at its start.
    pub(crate) fn open_and_type(&self, name: &str) {
        self.run("file.open-file", &[("path", &self.argument(name))]);
        self.run("editor.set-selection", &[("anchor", "0")]);
        self.run("editor.insert-text", &[("text", TYPED)]);
        let seen = self.seen(name);
        let is_typed = seen.text.as_ref().is_some_and(|text| text.starts_with(TYPED));
        assert!(is_typed && seen.is_unsaved == Some(true), "nothing was typed into {name}: {seen:?}");
    }

    /// Writes `content` to the file `name` as another program does, and tells Rustide nothing.
    pub(crate) fn write(&self, name: &str, content: impl AsRef<[u8]>) {
        let written = fs::write(self.path(name), content);
        assert!(written.is_ok(), "{name} cannot be written: {written:?}");
    }

    /// Writes the bytes that the file `name` holds once more as another program does, and gives the file the time `time`.
    pub(crate) fn write_the_same_again(&self, name: &str, time: SystemTime) {
        let path = self.path(name);
        let written = fs::read(&path)
            .and_then(|content| fs::write(&path, content))
            .and_then(|()| File::options().write(true).open(&path))
            .and_then(|file| file.set_modified(time));
        assert!(written.is_ok(), "{name} cannot be written: {written:?}");
    }

    /// Puts a folder with a file in it in the place of the file `name`, as another program does.
    pub(crate) fn replace_by_a_folder(&self, name: &str) {
        let path = self.path(name);
        let replaced = fs::remove_file(&path).and_then(|()| fs::create_dir_all(&path)).and_then(|()| fs::write(path.join("inner.txt"), THEIRS));
        assert!(replaced.is_ok(), "{name} cannot be replaced: {replaced:?}");
    }

    /// Lets another program hold the file `name` as long as the returned value lives. On Windows nobody else can read or write the file then; elsewhere such a
    /// lock is only a request.
    pub(crate) fn hold(&self, name: &str) -> Option<File> {
        let held = File::options().read(true).write(true).open(self.path(name)).and_then(|file| file.lock().map(|()| file));
        held.ok()
    }

    /// Tells Rustide that the files `names` have changed, as its watcher does, and lets no quiet moment pass, so that no question comes by itself yet.
    fn tell_of_changes(&self, names: &[&str]) {
        let paths: Vec<PathBuf> = names.iter().map(|name| self.path(name)).collect();
        self.context.update(|app| follow_changed_files(&self.workbench.documents, &paths, app));
        for _ in 0..5 {
            self.context.run_until_parked();
            self.context.executor().advance_clock(Duration::from_millis(10));
        }
        self.context.run_until_parked();
    }

    /// Tells Rustide that the files `names` have changed, and returns the question that it then asks by itself.
    pub(crate) fn follow(&self, names: &[&str]) -> Option<AskedQuestion> {
        self.tell_of_changes(names);
        self.settle();
        self.question()
    }

    /// Lets Rustide learn of the changes of the files `names` as `noticed` says.
    pub(crate) fn notice(&self, noticed: Noticed, names: &[&str]) {
        match noticed {
            Noticed::Never => {}
            Noticed::QuestionWaits => {
                self.tell_of_changes(names);
                assert_eq!(self.question(), None, "the question does not wait");
            }
            Noticed::KeptByAnAgent => {
                let asked = self.follow(names);
                assert!(asked.as_ref().is_some_and(|question| question.kind == CHANGED_ON_DISK), "Rustide did not ask by itself: {asked:?}");
                assert_eq!(self.answer_for(AGENT, &[], "keep"), CommandOutcome::Completed);
                assert_eq!(self.question(), None, "the question is still open");
            }
        }
    }

    /// Returns the open question, or `None` while there is none.
    pub(crate) fn question(&self) -> Option<AskedQuestion> {
        let state = self.state("shell.question");
        let items = state.get("items").and_then(Value::as_array).cloned().unwrap_or_default();
        let mut files: Vec<String> = items.iter().filter_map(|item| item.get("path")?.as_str().map(file_name)).collect();
        files.sort();
        Some(AskedQuestion { number: state.get("id")?.as_u64()?, kind: state.get("kind")?.as_str()?.to_owned(), files })
    }

    /// Gives the open question the answer `answer` for `origin` while exactly `permissions` are on, and lets what follows settle.
    pub(crate) fn answer_for(&self, origin: CommandOrigin, permissions: &[&'static str], answer: &str) -> CommandOutcome {
        let number = self.question().map_or_default(|question| question.number.to_string());
        self.run_for(origin, permissions, "window.answer-question", &[("question", &number), ("answer", answer)])
    }

    /// Gives the open question the answer `answer` as a person does.
    pub(crate) fn answer(&self, answer: &str) -> CommandOutcome {
        self.answer_for(CommandOrigin::User, &[], answer)
    }

    /// Lets a person save on the way `way`: runs its command, and answers Save when the save prompt comes first. Returns the question that is open then.
    pub(crate) fn save_by(&self, way: Way) -> Option<AskedQuestion> {
        self.save_by_for(CommandOrigin::User, &[], way)
    }

    /// Lets `origin` save on the way `way` as [`Self::save_by`] does, while exactly `permissions` are on.
    pub(crate) fn save_by_for(&self, origin: CommandOrigin, permissions: &[&'static str], way: Way) -> Option<AskedQuestion> {
        let outcome = self.run_for(origin, permissions, way.command(), &[]);
        assert!(!matches!(outcome, CommandOutcome::Unknown | CommandOutcome::NotImplemented { .. }), "{way:?} cannot be run: {outcome:?}");
        let asked = self.question();
        if asked.as_ref().is_some_and(|question| question.kind.contains("save") && !question.kind.starts_with(SAVE_OVER_CHANGES)) {
            self.answer_for(origin, permissions, "save");
            return self.question();
        }
        asked
    }

    /// Returns whether what `way` does after saving has begun, as far as that is known at once.
    pub(crate) fn has_gone_on(&self, way: Way) -> bool {
        match way {
            Way::Save | Way::SaveAll => false,
            Way::CloseDocument => self.open_count() == 0,
            Way::Exit => self.context.read(exit_progress) != ExitProgress::Running,
            Way::Build => {
                let state = self.state("build.status").pointer("/current/state").cloned().unwrap_or_default();
                state == "succeeded" || state == "failed" || state == "running"
            }
            Way::Start => self.fake_adapter.start_count() > 0,
            Way::StageAll | Way::StageAllWithoutAsking | Way::CommitAll => {
                if self.operations.next_operation().is_some() {
                    self.has_operation.set(true);
                }
                self.has_operation.get()
            }
        }
    }

    /// Waits until what `way` does after saving has begun, and returns whether it does. Nothing is waited for when it only saves.
    pub(crate) fn goes_on(&self, way: Way) -> bool {
        way.only_saves() || self.wait_until(|waiting| waiting.has_gone_on(way))
    }

    /// Returns how many documents are open.
    fn open_count(&self) -> usize {
        self.state("shell.documents").get("documents").and_then(Value::as_array).map_or(0, Vec::len)
    }

    /// Returns the entry of the document `name` in the state of the documents, or null when it is not open.
    pub(crate) fn document(&self, name: &str) -> Value {
        let path = json!(self.argument(name));
        let listed = self.state("shell.documents").get("documents").and_then(Value::as_array).cloned().unwrap_or_default();
        listed.into_iter().find(|document| document.get("path") == Some(&path)).unwrap_or_default()
    }

    /// Returns what there is of the document `name` and its file now.
    pub(crate) fn seen(&self, name: &str) -> Seen {
        let document = self.document(name);
        Seen {
            text: document.pointer("/state/text").and_then(Value::as_str).map(str::to_owned),
            is_unsaved: document.get("isDirty").and_then(Value::as_bool),
            on_disk: fs::read(self.path(name)).ok(),
        }
    }

    /// Returns the content of every file in both folders, and of every temporary file of a save that is left. The other files that Rustide keeps for itself in
    /// the folder `.rt` of the solution are left out.
    pub(crate) fn everything_on_disk(&self) -> BTreeMap<PathBuf, Vec<u8>> {
        let mut files = BTreeMap::new();
        let mut folders = vec![self.root.path().to_path_buf()];
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(&folder).into_iter().flatten().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    folders.push(if path.ends_with(".rt") { path.join("saves") } else { path });
                } else {
                    files.insert(path.clone(), fs::read(&path).unwrap_or_default());
                }
            }
        }
        files
    }
}

/// Writes `text` to the file at `path`, creating its folder.
///
/// # Errors
///
/// Returns why it could not be written.
fn write_file(path: &Path, text: &str) -> Result<(), Box<dyn Error>> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    Ok(fs::write(path, text)?)
}

/// Returns the path of `name`, whose parts are separated by slashes, below `folder`.
fn path_below(folder: &Path, name: &str) -> PathBuf {
    name.split('/').fold(folder.to_path_buf(), |path, part| path.join(part))
}

/// Returns the last part of `path`, whichever separator it has.
pub(crate) fn file_name(path: &str) -> String {
    path.rsplit(['/', '\\']).next().unwrap_or(path).to_owned()
}
