//! Integration tests for the comparisons of files that come back with a solution in the real program (specs/editor/comparison.md, COMPARE-016).

use std::{
    fs,
    path::Path,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

use gpui::TestAppContext;
use rustide::{Workbench, main_window_bounds, start_desktop};
use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_editor_view::active_comparison;
use rustide_git::{GitProgram, GitServiceOptions, fixtures::TestRepository};
use rustide_platform::FolderWatch;
use rustide_user_interface::{CommandDispatcher, SolutionState, StateRegistry, WindowLayout, exit_rustide};
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::workbench::git_that_reads_nothing;

/// How long a test waits for Git before it fails in place of hanging.
const WAIT_LIMIT: Duration = Duration::from_secs(100);

/// The pause between two looks at whether Git has answered.
const LOOK_INTERVAL: Duration = Duration::from_millis(5);

/// The names and values of a command's arguments.
type Arguments<'values> = &'values [(&'static str, &'values str)];

/// A Rustide with its solution open.
struct Session {
    /// The app.
    context: TestAppContext,
    /// Its parts, which end with it.
    _workbench: Workbench,
}

impl Session {
    /// Starts the desktop app with its settings in `folder` and opens the solution `files`, as a person does. Git reads nothing.
    ///
    /// # Errors
    ///
    /// Returns why it could not be started.
    fn start(folder: &Path, files: &SolutionOnDisk) -> Result<Self, String> {
        Self::start_with(folder, files, git_that_reads_nothing())
    }

    /// Starts the desktop app as [`Session::start`] does, with `git` as its Git.
    ///
    /// # Errors
    ///
    /// Returns why it could not be started.
    fn start_with(folder: &Path, files: &SolutionOnDisk, git: GitServiceOptions) -> Result<Self, String> {
        let context = TestAppContext::single();
        let started = context.update(|app| {
            WindowLayout::start(app, Some(folder.to_path_buf()));
            SolutionState::start(app, Some(files.key_folder()));
            let bounds = main_window_bounds(app, false);
            start_desktop(app, None, &folder.join("endpoint.json"), bounds, git)
        });
        let workbench = started.map_err(|error| error.to_string())?;
        context.run_until_parked();
        let load = files.load();
        context.update(|app| workbench.solution.update(app, |service, solution_context| service.open_load(load, solution_context)));
        let session = Self { context, _workbench: workbench };
        session.settle();
        Ok(session)
    }

    /// Lets everything that was started end.
    fn settle(&self) {
        self.context.run_until_parked();
        self.context.executor().advance_clock(Duration::from_secs(1));
        self.context.run_until_parked();
    }

    /// Runs the command `id` with `arguments`, as a person.
    fn run(&self, id: &'static str, arguments: &[(&'static str, &str)]) {
        let all = arguments.iter().fold(CommandArguments::default(), |all, (name, value)| all.with(*name, *value));
        let outcome = self.context.update(|app| CommandDispatcher::run(CommandId::new(id), &all, app));
        self.settle();
        assert_eq!(outcome, CommandOutcome::Completed, "command: {id}");
    }

    /// Returns the state `name`.
    fn state(&self, name: &str) -> Value {
        self.context.read(|app| StateRegistry::read(app, name)).unwrap_or_default()
    }

    /// Lets Rustide work until `is_met` holds, for as long as Git takes. `what` says what is waited for.
    fn wait_until(&self, what: &str, is_met: impl Fn(&Self) -> bool) {
        self.context.executor().allow_parking();
        let deadline = Instant::now() + WAIT_LIMIT;
        loop {
            self.settle();
            if is_met(self) {
                return;
            }
            assert!(Instant::now() < deadline, "not in time: {what}: {}", self.state("shell.documents"));
            thread::park_timeout(LOOK_INTERVAL);
        }
    }

    /// Returns the open documents in the order of their tabs, each with what it is kept as, its title and whether it is active.
    fn tabs(&self) -> Vec<[Value; 3]> {
        let state = self.state("shell.documents");
        let all = state.get("documents").and_then(Value::as_array).cloned().unwrap_or_default();
        all.iter().map(|document| ["path", "title", "isActive"].map(|name| document.get(name).cloned().unwrap_or_default())).collect()
    }

    /// Waits until the active tab has differences that hold `words`, and returns these, the files beside them and the commit whose details it shows.
    fn shown(&self, words: [&str; 2]) -> [Value; 3] {
        self.wait_until(&format!("the comparison of {words:?}"), |waiting| {
            let seen = waiting.state("comparison.active");
            let differences = seen.get("differences").map_or_default(Value::to_string);
            seen.get("isComputing") == Some(&json!(false)) && words.iter().all(|word| differences.contains(word))
        });
        let (seen, documents) = (self.state("comparison.active"), self.state("shell.documents"));
        let active = documents.get("documents").and_then(Value::as_array).into_iter().flatten().find(|document| document.get("isActive") == Some(&json!(true)));
        let commit = active.and_then(|document| document.pointer("/state/commit")).cloned().unwrap_or_default();
        let [differences, files] = [seen.get("differences"), self.state("comparison.files").get("files")].map(|part| part.cloned().unwrap_or_default());
        [differences, files, commit]
    }

    /// Compares the files at `left` and `right`.
    fn compare(&self, left: &Path, right: &Path) {
        self.run("comparison.compare-files", &[("leftPath", &left.to_string_lossy()), ("rightPath", &right.to_string_lossy())]);
    }

    /// Exits Rustide.
    fn exit(self) {
        self.context.update(exit_rustide);
        self.settle();
    }
}

/// Returns `count` numbered lines, of which the one at `changed` is another one.
fn lines(count: usize, changed: usize) -> String {
    (0..count).map(|line| if line == changed { "another\n".to_owned() } else { format!("line {line}\n") }).collect()
}

/// Covers COMPARE-016 and SOLSTATE-023: the caret and the first line in view of the text at the right are where they were, and not at the first difference.
#[test]
fn start_desktop_when_the_user_was_somewhere_in_a_comparison_should_go_there_again() {
    // Arrange
    let files = SolutionOnDisk::new();
    let [left, right] = [("Shop/old.txt", 400), ("Shop/new.txt", 5)].map(|(name, changed)| files.write(name, lines(400, changed)));
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let first = Session::start(folder.path(), &files).expect("the desktop starts");
    first.compare(&left, &right);
    first.run("window.keep-tab-open", &[]);
    first.run("edit.go-to-line", &[("line", "300")]);
    let place = |session: &Session| {
        let state = session.state("comparison.active");
        let scrolled = session.context.read(|app| active_comparison(app).map(|comparison| comparison.read(app).scrolled(app).map(|(top, _, _)| top.floor())));
        (state.pointer("/right/caret/line").cloned().unwrap_or_default(), scrolled)
    };
    let before = place(&first);
    first.exit();

    // Act
    let second = Session::start(folder.path(), &files).expect("the desktop starts");

    // Assert
    assert_eq!(before.0, json!(300));
    assert!(before.1.as_ref().is_ok_and(|[_, top]| *top > 0.0), "the text was scrolled: {before:?}");
    assert_eq!(place(&second), before);
}

/// Covers COMPARE-016 and COMPARE-063: when a file is gone by the next start, the tab is there and says so.
#[test]
fn start_desktop_when_a_compared_file_is_gone_should_say_so_in_the_tab() {
    for gone in ["left", "right"] {
        // Arrange
        let files = SolutionOnDisk::new();
        let [left, right] = [("Shop/old.txt", "one\n"), ("Shop/new.txt", "two\n")].map(|(name, text)| files.write(name, text));
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        let first = Session::start(folder.path(), &files).expect("the desktop starts");
        first.compare(&left, &right);
        first.run("window.keep-tab-open", &[]);
        first.exit();
        fs::remove_file(if gone == "left" { &left } else { &right }).expect("the file is there");

        // Act
        let second = Session::start(folder.path(), &files).expect("the desktop starts");

        // Assert
        let state = second.state("comparison.active");
        let problem = state.get("message").and_then(Value::as_str).unwrap_or_default();
        assert!(!problem.is_empty(), "gone: {gone}, {state}");
    }
}

/// Covers COMPARE-013 and COMPARE-016: a comparison that was only a preview does not come back.
#[test]
fn start_desktop_when_a_comparison_was_a_preview_should_not_bring_it_back() {
    // Arrange
    let files = SolutionOnDisk::new();
    let [left, right] = [("Shop/old.txt", "one\n"), ("Shop/new.txt", "two\n")].map(|(name, text)| files.write(name, text));
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let first = Session::start(folder.path(), &files).expect("the desktop starts");
    first.compare(&left, &right);
    first.exit();

    // Act
    let second = Session::start(folder.path(), &files).expect("the desktop starts");

    // Assert
    assert_eq!(second.state("shell.documents").pointer("/documents"), Some(&json!([])));
}

/// Covers COMPARE-016 and GITHISTORY-050 with the installed Git: a file that is compared with the last commit, two compared branches and the details of a
/// commit are there again after the next start, in their order, the active one active, and each shows the same when it is gone to.
#[test]
fn start_desktop_when_comparisons_with_git_were_open_should_bring_them_back() {
    // Arrange
    let files = SolutionOnDisk::new();
    let environment = TestRepository::without_repository().expect("git works");
    let git = |arguments: &[&str]| environment.git_in(&files.solution_folder(), arguments, b"").expect("git works");
    let commit = |text: &str, message: &str| {
        files.write("Shop/Cart.cs", text);
        git(&["add", "Cart.cs"]);
        git(&["commit", "--quiet", "--message", message]);
    };
    git(&["init", "--quiet", "--initial-branch", "main"]);
    commit("heron\n", "First");
    git(&["checkout", "--quiet", "-b", "feature"]);
    commit("ibis\n", "Second");
    let cart = files.write("Shop/Cart.cs", "tapir\n");
    let second_commit = git(&["rev-parse", "HEAD"]);
    let options = || {
        let program = Arc::new(environment.program());
        let (watch, events, _) = FolderWatch::with_reporter();
        GitServiceOptions::new(Arc::<GitProgram>::clone(&program)).with_operation_runner(program).with_folder_watch(watch, events)
    };
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let first = Session::start_with(folder.path(), &files, options()).expect("the desktop starts");
    first.wait_until("the repository is read", |waiting| {
        let state = waiting.state("git.repository");
        state.get("isReading") == Some(&json!(false)) && state.to_string().contains("feature")
    });
    let opened: [(&'static str, Arguments<'_>, [&str; 2]); 3] = [
        ("git.compare-with-unmodified", &[("path", &cart.to_string_lossy())], ["ibis", "tapir"]),
        ("git.compare-branches", &[("branch", "main"), ("with", "feature")], ["heron", "ibis"]),
        ("git.open-commit-details-in-new-tab", &[("commit", second_commit.trim())], ["heron", "ibis"]),
    ];
    let before = opened.map(|(command, arguments, words)| {
        first.run(command, arguments);
        let shown = first.shown(words);
        let is_preview = |tab: &Value| tab["isActive"] == true && tab["isPreview"] == true;
        if first.state("shell.documents")["documents"].as_array().is_some_and(|all| all.iter().any(is_preview)) {
            first.run("window.keep-tab-open", &[]);
        }
        let path = first.state("shell.documents")["active"].as_str().unwrap_or_default().to_owned();
        (path, words, shown)
    });
    let tabs = first.tabs();
    first.exit();

    // Act
    let second = Session::start_with(folder.path(), &files, options()).expect("the desktop starts");

    // Assert
    assert_eq!((tabs.len(), second.tabs()), (3, tabs));
    for (index, (path, words, shown)) in before.iter().enumerate().rev() {
        if index < 2 {
            second.run("window.activate-document", &[("path", path)]);
        }
        assert_eq!(&second.shown(*words), shown, "{path}");
    }
    assert_eq!(before[2].2[2], json!(second_commit.trim()), "the last tab has the details of the commit");
}
