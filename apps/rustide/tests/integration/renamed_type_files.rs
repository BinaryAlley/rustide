//! Behavior tests for the file that is renamed with its type (RENAME-037 in specs/editor/rename.md), with the installed Git and the real language host. They
//! need no network. Run `dotnet build host` first.

use std::{
    env,
    error::Error,
    fs,
    path::{Path, PathBuf},
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

use gpui::TestAppContext;
use rustide::{Workbench, main_window_bounds, open_main_window};
use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_git::{GitServiceOptions, fixtures::TestRepository};
use rustide_platform::FolderWatch;
use rustide_user_interface::{CommandDispatcher, LanguageKnowledge};
use rustide_workspace::HostLaunchOptions;
use serde_json::{Value, json};

use crate::workbench::{open_solution_as_a_person, read_state, run_command, wait_until_loaded};

/// How long the host may take. It is started for the test, on a computer that may be busy.
const WAIT_LIMIT: Duration = Duration::from_secs(150);

/// How long the test waits before it looks again.
const LOOK_INTERVAL: Duration = Duration::from_millis(20);

/// The file whose class is renamed.
const SHELF: &str = "namespace Shop;\n\npublic class Shelf\n{\n    public int Count()\n    {\n        return 3;\n    }\n}\n";

/// The number of the line in [`SHELF`] with the breakpoint, counted from 1.
const BREAKPOINT_LINE: &str = "7";

/// A file that uses the class.
const ROOM: &str = "namespace Shop;\n\npublic class Room\n{\n    public Shelf Left = new Shelf();\n}\n";

/// The workbench in its window, with a solution of one project in a repository in which everything is committed.
struct RenamedShelf {
    /// The application.
    context: TestAppContext,
    /// Its parts, which live as long as this does.
    _workbench: Workbench,
    /// The repository.
    repository: TestRepository,
}

impl RenamedShelf {
    /// Commits the solution, opens it as a person, and opens `Shelf.cs` with a breakpoint in it and the caret in the name of the class.
    ///
    /// # Errors
    ///
    /// Returns what could not be set up, also that the host was not built.
    fn new() -> Result<Self, Box<dyn Error>> {
        let built = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../host/Rustide.Host/bin/Debug/net11.0/Rustide.Host.dll");
        let assembly = env::var_os("RUSTIDE_HOST_PATH").map_or(built, PathBuf::from);
        if !assembly.exists() {
            return Err(format!("{} does not exist; run `dotnet build host` first", assembly.display()).into());
        }
        let host = HostLaunchOptions::new(env::var_os("RUSTIDE_DOTNET").map_or_else(|| PathBuf::from("dotnet"), PathBuf::from), assembly);
        let repository = TestRepository::new()?;
        for (name, text) in [
            ("nuget.config", "<configuration><packageSources><clear /></packageSources></configuration>"),
            (".gitignore", "obj/\n.rustide/\n"),
            ("Shop.slnx", "<Solution><Project Path=\"Shop.csproj\" /></Solution>"),
            ("Shop.csproj", "<Project Sdk=\"Microsoft.NET.Sdk\"><PropertyGroup><TargetFramework>net11.0</TargetFramework></PropertyGroup></Project>"),
            ("Shelf.cs", SHELF),
            ("Room.cs", ROOM),
        ] {
            repository.commit_file(name, text)?;
        }
        let context = TestAppContext::single();
        let (watch, events, _) = FolderWatch::with_reporter();
        let git = GitServiceOptions::new(Arc::new(repository.program())).with_folder_watch(watch, events);
        let workbench = context.update(|app| Workbench::create_with_git(app, host, git))?;
        context.update(|app| {
            let bounds = main_window_bounds(app, false);
            open_main_window(app, &workbench, bounds);
        });
        context.run_until_parked();
        open_solution_as_a_person(&context, &repository.path("Shop.slnx"));
        wait_until_loaded(&context, &workbench);
        let shell = Self { context, _workbench: workbench, repository };
        let file = shell.path("Shelf.cs");
        run_command(&shell.context, "file.open-file", &[("path", &file)]);
        run_command(&shell.context, "debug.set-breakpoint", &[("file", &file), ("line", BREAKPOINT_LINE)]);
        let caret = SHELF.find("Shelf").ok_or("the class is in the text")?.to_string();
        run_command(&shell.context, "editor.set-selection", &[("anchor", &caret), ("head", &caret)]);
        shell.wait_until("the meaning of the text is known", || {
            let diagnostics = shell.editor().get("diagnostics").cloned().unwrap_or_default();
            diagnostics.get("isSyntaxOnly") == Some(&json!(false)) && diagnostics.get("isCurrent") == Some(&json!(true))
        });
        shell.wait_until("the language services have the solution", || !shell.context.read(LanguageKnowledge::lacks_solution));
        Ok(shell)
    }

    /// Returns the path of the file `name` as text.
    fn path(&self, name: &str) -> String {
        self.repository.path(name).to_string_lossy().into_owned()
    }

    /// Runs the command `id` with `arguments` as a person does.
    fn run(&self, id: &'static str, arguments: &[(&str, &str)]) {
        let given = arguments.iter().fold(CommandArguments::default(), |all, (name, value)| all.with(*name, *value));
        let outcome = self.context.update(|app| CommandDispatcher::run(CommandId::new(id), &given, app));
        let problem = if let CommandOutcome::Failed { message } = &outcome { message.as_str() } else { "" };
        assert!(matches!(outcome, CommandOutcome::Completed | CommandOutcome::Started { .. }), "{id}: {outcome:?} {problem}");
        self.context.run_until_parked();
    }

    /// Lets everything go on until `is_met` holds.
    fn wait_until(&self, what: &str, is_met: impl Fn() -> bool) {
        self.context.executor().allow_parking();
        let deadline = Instant::now() + WAIT_LIMIT;
        loop {
            self.context.run_until_parked();
            if is_met() {
                return;
            }
            assert!(Instant::now() < deadline, "not in time: {what}: {} {}", read_state(&self.context, "shell.status-bar"), self.editor());
            let before = Instant::now();
            thread::park_timeout(LOOK_INTERVAL);
            self.context.executor().advance_clock(before.elapsed());
        }
    }

    /// Returns the state of the active document's editor.
    fn editor(&self) -> Value {
        let documents = read_state(&self.context, "shell.documents");
        let active = documents.get("active").cloned().unwrap_or_default();
        let all = documents.get("documents").and_then(Value::as_array).cloned().unwrap_or_default();
        all.iter().find(|document| document.get("path") == Some(&active)).and_then(|document| document.get("state")).cloned().unwrap_or_default()
    }

    /// Returns the path of the active document, its text, and the files that have a breakpoint.
    fn shown(&self) -> (Value, Value, Vec<Value>) {
        let active = read_state(&self.context, "shell.documents").get("active").cloned().unwrap_or_default();
        let listed = read_state(&self.context, "debug.breakpoints").get("breakpoints").and_then(Value::as_array).cloned().unwrap_or_default();
        let files = listed.iter().map(|breakpoint| breakpoint.get("file").cloned().unwrap_or_default()).collect();
        (active, self.editor().get("text").cloned().unwrap_or_default(), files)
    }

    /// Returns whether `Shelf.cs` and `Rack.cs` are on the disk.
    fn are_there(&self) -> [bool; 2] {
        ["Shelf.cs", "Rack.cs"].map(|name| self.repository.path(name).exists())
    }
}

/// Covers RENAME-008, RENAME-021, RENAME-022, RENAME-037 and FILEOP-191: a class that has the name of its file is renamed with the file. The tab, the
/// breakpoint and Git follow, and one Undo takes all of it back.
#[test]
fn rename_when_the_file_has_the_name_of_the_class_should_rename_both_and_one_undo_should_take_both_back() {
    // Arrange
    let shell = RenamedShelf::new().expect("the solution can be opened");
    let git_message = || read_state(&shell.context, "git.repository").get("message").cloned().unwrap_or_default().to_string();
    let changed_files = || read_state(&shell.context, "git.changed-files").to_string();

    // Act
    shell.run("edit.rename", &[("newName", "Rack")]);

    // Assert
    shell.wait_until("the file has the new name", || shell.are_there() == [false, true]);
    shell.wait_until("Git offers to stage the rename", || git_message().contains("Rack.cs"));
    assert!(git_message().contains("git.stage-rename"), "{}", git_message());
    assert_eq!(shell.shown(), (json!(shell.path("Rack.cs")), json!(SHELF.replace("Shelf", "Rack")), vec![json!(shell.path("Rack.cs"))]));

    // Act
    shell.run("edit.undo", &[]);

    // Assert
    shell.wait_until("the file has its old name again", || shell.are_there() == [true, false]);
    shell.wait_until("Git has read the files again", || !changed_files().contains("Rack.cs"));
    assert_eq!(shell.shown(), (json!(shell.path("Shelf.cs")), json!(SHELF), vec![json!(shell.path("Shelf.cs"))]));
    assert_eq!(fs::read_to_string(shell.repository.path("Shelf.cs")).ok().as_deref(), Some(SHELF));
    assert!(!git_message().contains("git.stage-rename"), "{}", git_message());
}
