//! Behavior tests for what the language service knows of a file that is compared with the version of Git (COMPARE-036 in specs/editor/comparison.md), with the
//! installed Git and the real language host. They need no network. Run `dotnet build host` first.

use std::{
    env,
    error::Error,
    path::{Path, PathBuf},
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

use gpui::TestAppContext;
use rustide::{Workbench, main_window_bounds, open_main_window};
use rustide_editor_view::ComparisonDocument;
use rustide_git::{GitServiceOptions, fixtures::TestRepository};
use rustide_platform::FolderWatch;
use rustide_text::ComparedSide;
use rustide_user_interface::{DocumentView as _, main_document_well};
use rustide_workspace::HostLaunchOptions;
use serde_json::{Value, json};

use crate::workbench::{open_solution_as_a_person, read_state, run_command, wait_until_loaded};

/// How long the host may take. It is started for the test, on a computer that may be busy.
const WAIT_LIMIT: Duration = Duration::from_secs(150);

/// How long the test waits before it looks again.
const LOOK_INTERVAL: Duration = Duration::from_millis(20);

/// The compared file: a type that another project uses, with a type of .NET.
const SHELF: &str = "using System;\n\nnamespace Core;\n\npublic class Shelf\n{\n    public DateTime Built { get; set; }\n}\n";

/// The file of the other project, which uses the type three times.
const ROOM: &str = "using Core;\n\nnamespace Store;\n\npublic class Room\n{\n    public Shelf Left = new Shelf();\n    public Shelf Right;\n}\n";

/// The workbench in its window, with a solution of two projects in a repository.
struct ComparedProjects {
    /// The application.
    context: TestAppContext,
    /// Its parts, which live as long as this does.
    _workbench: Workbench,
    /// The repository.
    repository: TestRepository,
}

impl ComparedProjects {
    /// Commits the solution, changes `src/Core/Shelf.cs`, and opens the solution as a person.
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
        let project = |reference: &str| {
            format!("<Project Sdk=\"Microsoft.NET.Sdk\"><PropertyGroup><TargetFramework>net11.0</TargetFramework></PropertyGroup>{reference}</Project>")
        };
        let reference = "<ItemGroup><ProjectReference Include=\"../Core/Core.csproj\" /></ItemGroup>";
        for (name, text) in [
            ("nuget.config", "<configuration><packageSources><clear /></packageSources></configuration>"),
            (".gitignore", "obj/\n"),
            ("Shop.slnx", "<Solution><Project Path=\"src/Core/Core.csproj\" /><Project Path=\"src/Store/Store.csproj\" /></Solution>"),
            ("src/Core/Core.csproj", &project("")),
            ("src/Core/Shelf.cs", SHELF),
            ("src/Store/Store.csproj", &project(reference)),
            ("src/Store/Room.cs", ROOM),
        ] {
            repository.commit_file(name, text)?;
        }
        repository.write("src/Core/Shelf.cs", &SHELF.replace("Built", "Made"))?;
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
        shell.wait_until("the changed file is read", || read_state(&shell.context, "git.changed-files").to_string().contains("Shelf.cs"));
        Ok(shell)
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
            assert!(Instant::now() < deadline, "not in time: {what}: {}", self.right());
            let before = Instant::now();
            thread::park_timeout(LOOK_INTERVAL);
            self.context.executor().advance_clock(before.elapsed());
        }
    }

    /// Returns the state of the text at the right of the comparison in the active tab, or null when there is none.
    fn right(&self) -> Value {
        self.context.read(|app| {
            let active = main_document_well(app).and_then(|well| well.read(app).active().cloned());
            let comparison = active.and_then(|entry| entry.view().clone().downcast::<ComparisonDocument>().ok());
            comparison.map_or(Value::Null, |shown| shown.read(app).editor(ComparedSide::Right).read(app).state(app))
        })
    }
}

/// Returns the classifications on the 1-based `line` of the text with `state`, joined.
fn colors_on(state: &Value, line: u64) -> String {
    let lines = state.get("classifiedLines").and_then(Value::as_array);
    lines.and_then(|all| all.iter().find(|found| found.get("line") == Some(&json!(line)))).map_or_else(String::new, Value::to_string)
}

/// Covers COMPARE-036 and REFHINT-020: the file at the right is that of its project. A type of .NET has its color, and the uses in the other project count.
#[test]
fn compare_with_unmodified_when_the_file_is_in_a_project_should_show_the_colors_and_numbers_of_the_project() {
    // Arrange
    let shell = ComparedProjects::new().expect("the solution can be opened");
    let file = shell.repository.path("src/Core/Shelf.cs").to_string_lossy().into_owned();

    // Act
    run_command(&shell.context, "git.compare-with-unmodified", &[("path", &file)]);

    // Assert
    let number = |state: &Value| state.pointer("/referenceHints/0/count").cloned().unwrap_or_default();
    shell.wait_until("the number of references", || !number(&shell.right()).is_null());
    let right = shell.right();
    assert_eq!(number(&right), json!(3), "{right}");
    assert!(colors_on(&right, 7).contains("type.struct"), "{right}");
}
