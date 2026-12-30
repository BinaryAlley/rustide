//! The [`SampleSolutionLoad`] type.

use std::path::{Path, PathBuf};

use async_channel::{Receiver, Sender};
use rustide_host_protocol::{EvaluatedProject, PackageReference, ProjectEvaluationOutcome, RestoreFiles};

use crate::{SolutionFile, SolutionLoad, SolutionLoadEvent, SolutionSession, SolutionTree, fixtures::fake_host_program::project_of};

/// The sample solution: a solution folder with two files, then a web project, a class library and a test project.
const SOLUTION: &str = r#"<Solution>
  <Folder Name="/docs/"><File Path="readme.md" /><File Path="Big Customer Notes.txt" /></Folder>
  <Project Path="Sample.App/Sample.App.csproj" />
  <Project Path="Sample.Library/Sample.Library.csproj" />
  <Project Path="Sample.Library.Tests/Sample.Library.Tests.csproj" />
</Solution>"#;

/// The sample's solution file; no such file is read. The path is absolute on every platform, so the files of the sample can be opened.
const SOLUTION_PATH: &str = if cfg!(windows) { "C:/solutions/SampleSolution.slnx" } else { "/solutions/SampleSolution.slnx" };

/// The solution file of [`SampleSolutionLoad::with_container_project`]; no such file is read.
const CONTAINER_SOLUTION_PATH: &str = if cfg!(windows) { "C:/solutions/ContainerSolution.slnx" } else { "/solutions/ContainerSolution.slnx" };

/// The solution file of [`SampleSolutionLoad::with_project_in_folders`]; no such file is read.
const FOLDERS_SOLUTION_PATH: &str = if cfg!(windows) { "C:/solutions/FoldersSolution.slnx" } else { "/solutions/FoldersSolution.slnx" };

/// A load of the sample solution of `specs/solution-explorer/search.md`, which the test plays: each event arrives when the test sends it. It has a node of
/// every kind that a search covers, and names that the examples of the spec use. Nothing is read from disk and no language host is started.
///
/// Once everything is loaded the tree shows this, with everything expanded:
///
/// ```text
/// Solution 'SampleSolution' (3 of 3 projects)
///   docs
///     Big Customer Notes.txt
///     readme.md
///   Sample.App
///     Dependencies
///       Analyzers
///         Sample.Analyzer
///       Frameworks
///         Microsoft.NETCore.App
///       Packages
///         Sample.Package (1.2.0)
///       Projects
///         Sample.Library
///     Properties
///       launchSettings.json
///     wwwroot
///       customer.css
///     Models
///       Customer.cs
///       CustomerOrder.cs
///     appsettings.json
///       appsettings.Development.json
///     Program.cs
///   Sample.Library
///     Dependencies
///       Frameworks
///         Microsoft.NETCore.App
///     Helpers
///       MyCustomerHelper.cs
///     Services
///       OrderService.cs
///     customer.json
///     CUSTOMERUPPER.txt
///   Sample.Library.Tests
///     Dependencies
///       Frameworks
///         Microsoft.NETCore.App
///       Projects
///         Sample.Library
///     OrderServiceTests.cs
/// ```
#[derive(Debug)]
pub struct SampleSolutionLoad {
    /// The solution being loaded.
    solution: SolutionFile,
    /// Where the test's events go.
    sender: Sender<SolutionLoadEvent>,
    /// Where the load takes the events from. It stays open here, so that events sent after the load was dropped are lost the way a real load's late events
    /// are.
    events: Receiver<SolutionLoadEvent>,
}

impl SampleSolutionLoad {
    /// The name of the container orchestration project that only the solution of [`Self::with_container_project`] has.
    pub const CONTAINER_PROJECT: &'static str = "Sample.Compose";
    /// The names of the sample's projects, in the order the tree shows them.
    pub const PROJECTS: [&'static str; 3] = ["Sample.App", "Sample.Library", "Sample.Library.Tests"];

    /// Creates a load of which nothing has arrived yet.
    ///
    /// # Panics
    ///
    /// Panics when the sample is not a valid solution file, which makes the test fail.
    pub fn new() -> Self {
        Self::of(Path::new(SOLUTION_PATH), SOLUTION)
    }

    /// Creates a load of the same solution in `folder`, of which nothing has arrived yet, for a test that remembers something beside the solution.
    ///
    /// # Panics
    ///
    /// Panics when the sample is not a valid solution file, which makes the test fail.
    pub fn in_folder(folder: &Path) -> Self {
        Self::of(&folder.join("SampleSolution.slnx"), SOLUTION)
    }

    /// Creates a load of another solution, of which nothing has arrived yet. It holds what the sample holds, and the project [`Self::CONTAINER_PROJECT`] after
    /// that, which [`Self::finish_everything`] leaves loading.
    ///
    /// # Panics
    ///
    /// Panics when the solution is not a valid solution file, which makes the test fail.
    pub fn with_container_project() -> Self {
        let name = Self::CONTAINER_PROJECT;
        let text = SOLUTION.replace("</Solution>", &format!("  <Project Path=\"{name}/{name}.dcproj\" />\n</Solution>"));
        Self::of(Path::new(CONTAINER_SOLUTION_PATH), &text)
    }

    /// Creates a load of another solution, of which nothing has arrived yet. It holds what the sample holds, but the project `Sample.Library` is in the
    /// solution folder `inner`, which is in the solution folder `outer`.
    ///
    /// # Panics
    ///
    /// Panics when the solution is not a valid solution file, which makes the test fail.
    pub fn with_project_in_folders() -> Self {
        let project = "  <Project Path=\"Sample.Library/Sample.Library.csproj\" />\n";
        let in_folders = format!("  <Folder Name=\"/outer/\" />\n  <Folder Name=\"/outer/inner/\">\n  {project}  </Folder>\n");
        Self::of(Path::new(FOLDERS_SOLUTION_PATH), &SOLUTION.replace(project, &in_folders))
    }

    /// Creates a load of the solution at `path` whose file holds `text`.
    #[expect(clippy::expect_used, reason = "a fixture that cannot make its solution must fail the test that asked for it")]
    fn of(path: &Path, text: &str) -> Self {
        let solution = SolutionFile::parse(path, text).expect("the sample is a valid slnx file");
        let (sender, events) = async_channel::unbounded();
        Self { solution, sender, events }
    }

    /// Returns the load that receives what the test sends. Take it once: two loads would share the events between them.
    pub fn load(&self) -> SolutionLoad {
        SolutionLoad::with_events(self.events.clone())
    }

    /// Returns the project file of the project `name`.
    pub fn project_path(&self, name: &str) -> PathBuf {
        let extension = if name == Self::CONTAINER_PROJECT { "dcproj" } else { "csproj" };
        self.solution.folder().join(name).join(format!("{name}.{extension}"))
    }

    /// Returns the path of `file`, written with `/` relative to the folder of the project `project`.
    pub fn project_file(&self, project: &str, file: &str) -> PathBuf {
        file.split('/').fold(self.solution.folder().join(project), |folder, segment| folder.join(segment))
    }

    /// Returns the tree of the solution once everything is loaded.
    pub fn tree(&self) -> SolutionTree {
        let mut session = SolutionSession::new(self.solution.clone());
        for name in Self::PROJECTS {
            session.apply_project_outcome(
                &self.project_path(name),
                ProjectEvaluationOutcome::Evaluated { project: Box::new(self.project(name, usual_files(name))) },
            );
        }
        session.build_tree()
    }

    /// Returns the tree of the solution with the project `name`, which holds `files`, loaded and the other projects still loading. The files are written with
    /// `/` relative to the project's folder.
    pub fn tree_with_files(&self, name: &str, files: &[&str]) -> SolutionTree {
        let mut session = SolutionSession::new(self.solution.clone());
        session.apply_project_outcome(&self.project_path(name), ProjectEvaluationOutcome::Evaluated { project: Box::new(self.project(name, files)) });
        session.build_tree()
    }

    /// Reports that the solution file was read.
    pub fn read_solution(&self) {
        self.send(SolutionLoadEvent::SolutionRead(self.solution.clone()));
    }

    /// Reports the project `name` as evaluated, with its usual contents.
    pub fn evaluate_project(&self, name: &str) {
        self.evaluate_project_with(name, usual_files(name));
    }

    /// Reports the project `name` as evaluated, holding `files` in place of its usual ones, written with `/` relative to the project's folder. A project that
    /// was evaluated before changes, as when files are added, removed or renamed.
    pub fn evaluate_project_with(&self, name: &str, files: &[&str]) {
        self.evaluate_changed_project(name, files, |_| {});
    }

    /// Reports the project `name` as evaluated, holding `files`, after `change` changed what the evaluation found: a project of the older format, for example.
    pub fn evaluate_changed_project(&self, name: &str, files: &[&str], change: impl FnOnce(&mut EvaluatedProject)) {
        let mut project = self.project(name, files);
        change(&mut project);
        let outcome = ProjectEvaluationOutcome::Evaluated { project: Box::new(project) };
        self.send(SolutionLoadEvent::ProjectEvaluated { project_path: self.project_path(name), outcome });
    }

    /// Reports the project `name` as evaluated, with its usual contents and with the notes of its last restore in the folder `restore_folder`.
    pub fn evaluate_restored_project(&self, name: &str, restore_folder: &str) {
        let restore = RestoreFiles { folder: restore_folder.to_owned(), inputs: Vec::new(), central_versions_file: None };
        let project = EvaluatedProject { restore: Some(restore), ..self.project(name, usual_files(name)) };
        let outcome = ProjectEvaluationOutcome::Evaluated { project: Box::new(project) };
        self.send(SolutionLoadEvent::ProjectEvaluated { project_path: self.project_path(name), outcome });
    }

    /// Reports that the project `name` could not be evaluated.
    pub fn fail_project(&self, name: &str) {
        self.fail_project_with(name, "the project is broken");
    }

    /// Reports that the project `name` could not be evaluated, for the reason `message`.
    pub fn fail_project_with(&self, name: &str, message: &str) {
        let outcome = ProjectEvaluationOutcome::Failed { message: message.to_owned() };
        self.send(SolutionLoadEvent::ProjectEvaluated { project_path: self.project_path(name), outcome });
    }

    /// Reports that every project was reported. Later events still change the solution.
    pub fn finish(&self) {
        self.send(SolutionLoadEvent::Finished);
    }

    /// Reports everything: the solution, each project with its usual contents, and the end.
    pub fn finish_everything(&self) {
        self.read_solution();
        for name in Self::PROJECTS {
            self.evaluate_project(name);
        }
        self.finish();
    }

    /// Returns the evaluation of the project `name` holding `files`.
    fn project(&self, name: &str, files: &[&str]) -> EvaluatedProject {
        let paths: Vec<PathBuf> = files.iter().map(|file| self.project_file(name, file)).collect();
        let path_references: Vec<&Path> = paths.iter().map(PathBuf::as_path).collect();
        let is_app = name == "Sample.App";
        let package = PackageReference { name: "Sample.Package".to_owned(), version: Some("1.2.0".to_owned()) };
        let library = self.project_path("Sample.Library").to_string_lossy().into_owned();
        EvaluatedProject {
            is_web_project: is_app,
            is_test_project: name == "Sample.Library.Tests",
            properties_folder: Some("Properties".to_owned()),
            package_references: if is_app { vec![package] } else { Vec::new() },
            project_references: if name == "Sample.Library" { Vec::new() } else { vec![library] },
            framework_references: vec!["Microsoft.NETCore.App".to_owned()],
            analyzers: if is_app { vec!["/analyzers/Sample.Analyzer.dll".to_owned()] } else { Vec::new() },
            start_target: None,
            restore: None,
            input_files: Some(Vec::new()),
            ..project_of(&path_references)
        }
    }

    /// Sends `event` to the load.
    #[expect(clippy::expect_used, reason = "the channel has no limit and this value keeps its receiver, so sending cannot fail")]
    fn send(&self, event: SolutionLoadEvent) {
        self.sender.try_send(event).expect("the fixture keeps the receiver open");
    }
}

impl Default for SampleSolutionLoad {
    fn default() -> Self {
        Self::new()
    }
}

/// Returns the files that the project `name` usually holds, written with `/` relative to its folder; none for a project the sample does not have.
fn usual_files(name: &str) -> &'static [&'static str] {
    match name {
        "Sample.App" => &[
            "Properties/launchSettings.json",
            "wwwroot/customer.css",
            "Models/Customer.cs",
            "Models/CustomerOrder.cs",
            "appsettings.json",
            "appsettings.Development.json",
            "Program.cs",
        ],
        "Sample.Library" => &["Helpers/MyCustomerHelper.cs", "Services/OrderService.cs", "customer.json", "CUSTOMERUPPER.txt"],
        "Sample.Library.Tests" => &["OrderServiceTests.cs"],
        _ => &[],
    }
}
