//! The [`SampleSolutionFolder`] type.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use async_channel::{Receiver, Sender};
use rustide_host_protocol::{EvaluatedProject, ProjectEvaluationOutcome, ProjectItem};
use rustide_platform::SaveRecovery;
use tempfile::TempDir;

use crate::{ProjectReferences, SolutionFile, SolutionLoad, SolutionLoadEvent, fixtures::fake_host_program::project_of};

/// The folders that an SDK-style project leaves out, beside those whose name begins with a dot.
const LEFT_OUT_FOLDERS: [&str; 2] = ["bin", "obj"];

/// The projects that hold files.
const PROJECTS: [&str; 3] = ["Sample.Library", "Sample.Listing", "Sample.Standard"];

/// The files on disk and their texts, written with `/` relative to the solution's folder.
const FILES: [(&str, &str); 9] = [
    ("readme.md", "# Sample\n"),
    ("Sample.Library/Sample.Library.csproj", "<Project Sdk=\"Microsoft.NET.Sdk\" />\n"),
    ("Sample.Library/Models/Customer.cs", "namespace Sample.Library.Models;\n"),
    ("Sample.Library/Services/OrderService.cs", "namespace Sample.Library.Services;\n"),
    ("Sample.Library/bin/Debug/Sample.Library.dll", ""),
    ("Sample.Listing/Sample.Listing.csproj", "<Project><ItemGroup><Compile Include=\"Program.cs\" /></ItemGroup></Project>\n"),
    ("Sample.Listing/Program.cs", ""),
    ("Sample.Standard/Sample.Standard.csproj", "<Project Sdk=\"Microsoft.NET.Sdk\" />\n"),
    ("Sample.Standard/Shelf.cs", ""),
];

/// A solution whose files are on disk, in a temporary folder of its own that goes with this value, for tests that change files. The test plays its load, and
/// [`Self::evaluation`] reads a project from the disk the way the language host would, so no language host is started. The tree shows this once everything
/// is loaded:
///
/// ```text
/// Solution 'SampleSolution'
///   docs
///     readme.md
///   Sample.Library            SDK-style, C# 14
///     Dependencies
///     Models
///       Customer.cs
///     Nothing                 an empty folder
///     Services
///       OrderService.cs
///   Sample.Listing            lists its files one by one
///     Program.cs
///   Sample.Standard           SDK-style, for .NET Standard 2.0, so C# 7.3
///     Dependencies
///     Shelf.cs
/// ```
///
/// Beside them stand as many further projects as the test asked for, which exist only in the solution file and hold nothing.
#[derive(Debug)]
pub struct SampleSolutionFolder {
    /// The temporary folder that holds the solution.
    folder: TempDir,
    /// The names of all projects, in the order the solution file lists them.
    projects: Vec<String>,
    /// Where the load's events go.
    sender: Sender<SolutionLoadEvent>,
    /// Where the load takes the events from.
    receiver: Receiver<SolutionLoadEvent>,
}

impl SampleSolutionFolder {
    /// Writes the solution, with `further_project_count` projects beside the three that hold files.
    ///
    /// # Errors
    ///
    /// Returns the error of the write when the files cannot be written.
    pub fn new(further_project_count: usize) -> io::Result<Self> {
        let folder = tempfile::tempdir()?;
        for (name, text) in FILES {
            let path = folder.path().join(name);
            fs::create_dir_all(path.parent().unwrap_or_else(|| folder.path()))?;
            fs::write(path, text)?;
        }
        fs::create_dir_all(folder.path().join("Sample.Library").join("Nothing"))?;
        let further = (0..further_project_count).map(|index| format!("Further{index:04}"));
        let projects: Vec<String> = PROJECTS.into_iter().map(str::to_owned).chain(further).collect();
        let elements: Vec<String> = projects.iter().map(|name| format!("  <Project Path=\"{name}/{name}.csproj\" />\n")).collect();
        let solution = format!("<Solution>\n  <Folder Name=\"/docs/\"><File Path=\"readme.md\" /></Folder>\n{}</Solution>\n", elements.concat());
        fs::write(folder.path().join("SampleSolution.slnx"), solution)?;
        let (sender, receiver) = async_channel::unbounded();
        Ok(Self { folder, projects, sender, receiver })
    }

    /// Returns the path of `name`, written with `/` relative to the solution's folder.
    pub fn path(&self, name: &str) -> PathBuf {
        name.split('/').filter(|segment| !segment.is_empty()).fold(self.folder.path().to_path_buf(), |path, segment| path.join(segment))
    }

    /// Returns the path of the project file of `project`.
    pub fn project_path(&self, project: &str) -> PathBuf {
        self.path(&format!("{project}/{project}.csproj"))
    }

    /// Returns the load that the test plays, to give to whatever opens the solution.
    pub fn load(&self) -> SolutionLoad {
        SolutionLoad::with_events(self.receiver.clone())
    }

    /// Reports that the solution file was read, so that all its projects are loading.
    ///
    /// # Panics
    ///
    /// Panics when the solution file cannot be read, which makes the test fail.
    #[expect(clippy::expect_used, reason = "a fixture that cannot read its own file must fail the test that uses it")]
    pub fn read_solution(&self) {
        let solution = SolutionFile::read(&self.path("SampleSolution.slnx")).expect("the written solution file is valid");
        self.send(SolutionLoadEvent::SolutionRead(solution));
    }

    /// Reports `project` as [`Self::evaluation`] finds it now.
    pub fn evaluate_project(&self, project: &str) {
        self.report(project, self.evaluation(project));
    }

    /// Reports `outcome` for `project`, such as one that [`Self::evaluation`] found before the files changed.
    pub fn report(&self, project: &str, outcome: ProjectEvaluationOutcome) {
        self.send(SolutionLoadEvent::ProjectEvaluated { project_path: self.project_path(project), outcome });
    }

    /// Reports the project whose file is at `project_path`, wherever that lies, with the files that are in its folder now and the files at `linked` elsewhere.
    pub fn evaluate_project_at(&self, project_path: &Path, linked: &[&Path]) {
        let mut items = Vec::new();
        if let Some(folder) = project_path.parent() {
            add_items_in(folder, &mut items);
        }
        items.extend(project_of(linked).items);
        let outcome = ProjectEvaluationOutcome::Evaluated { project: Box::new(EvaluatedProject { items, ..project_of(&[]) }) };
        self.send(SolutionLoadEvent::ProjectEvaluated { project_path: project_path.to_path_buf(), outcome });
    }

    /// Reports the end of the load.
    pub fn finish(&self) {
        self.send(SolutionLoadEvent::Finished);
    }

    /// Reports that `project` could not be evaluated.
    pub fn fail_project(&self, project: &str) {
        let outcome = ProjectEvaluationOutcome::Failed { message: "the project is broken".to_owned() };
        self.send(SolutionLoadEvent::ProjectEvaluated { project_path: self.project_path(project), outcome });
    }

    /// Reports that the save of the file `name`, relative to the solution's folder, had been cut off and is finished now.
    pub fn recover_save(&self, name: &str) {
        let target = self.path(name);
        self.send(SolutionLoadEvent::SaveRecovered { temporary_path: target.with_extension("tmp"), target, recovery: SaveRecovery::Finished });
    }

    /// Reports everything: the solution, each project as it is on disk, and the end.
    pub fn finish_everything(&self) {
        self.finish_everything_with(&[]);
    }

    /// Reports everything as [`Self::finish_everything`] does, and `others`, projects by the paths of their files wherever these lie, each with the projects
    /// that it references. One of them that is a project of this folder is reported this way only.
    pub fn finish_everything_with(&self, others: &[(PathBuf, Vec<PathBuf>)]) {
        self.read_solution();
        for project in &self.projects {
            if !others.iter().any(|(path, _)| *path == self.project_path(project)) {
                self.evaluate_project(project);
            }
        }
        for (path, references) in others {
            let project_references = references.iter().map(|referenced| referenced.to_string_lossy().into_owned()).collect();
            let outcome = ProjectEvaluationOutcome::Evaluated { project: Box::new(EvaluatedProject { project_references, ..project_of(&[]) }) };
            self.send(SolutionLoadEvent::ProjectEvaluated { project_path: path.clone(), outcome });
        }
        self.send(SolutionLoadEvent::Finished);
    }

    /// Returns what evaluating `project` gives now, with the files, empty folders and project references that are on disk at this moment.
    pub fn evaluation(&self, project: &str) -> ProjectEvaluationOutcome {
        let project_folder = self.path(project);
        let evaluated = if project == "Sample.Listing" {
            let program = project_folder.join("Program.cs");
            EvaluatedProject { is_sdk_style: false, item_patterns: Vec::new(), language_version: Some("7.3".to_owned()), ..project_of(&[&program]) }
        } else {
            let mut items = Vec::new();
            add_items_in(&project_folder, &mut items);
            let language_version = Some(if project == "Sample.Standard" { "7.3" } else { "14.0" }.to_owned());
            EvaluatedProject { items, language_version, ..project_of(&[]) }
        };
        let project_references = self.references(project);
        let root_namespace = Some(project.to_owned());
        ProjectEvaluationOutcome::Evaluated { project: Box::new(EvaluatedProject { root_namespace, project_references, ..evaluated }) }
    }

    /// Returns the paths of the projects of the solution that the project file of `project` names, in the order of the solution. A project that exists only in
    /// the solution file names none.
    fn references(&self, project: &str) -> Vec<String> {
        let path = self.project_path(project);
        let text = fs::read_to_string(&path).unwrap_or_default();
        let Ok(references) = ProjectReferences::parse(&path, &text) else { return Vec::new() };
        let projects = self.projects.iter().map(|name| self.project_path(name));
        projects.filter(|referenced| references.names(referenced)).map(|referenced| referenced.to_string_lossy().into_owned()).collect()
    }

    /// Sends `event` to the load.
    #[expect(clippy::expect_used, reason = "the channel has no limit and this value keeps its receiver, so sending cannot fail")]
    fn send(&self, event: SolutionLoadEvent) {
        self.sender.try_send(event).expect("the fixture keeps the receiver open");
    }
}

/// Adds what an SDK-style project includes in `folder` to `items`: the files, those below its folders, and the folders with nothing in them. A folder that
/// cannot be read, such as one of a project that exists only in the solution file, holds nothing.
fn add_items_in(folder: &Path, items: &mut Vec<ProjectItem>) {
    let mut paths: Vec<PathBuf> = fs::read_dir(folder).into_iter().flatten().filter_map(Result::ok).map(|entry| entry.path()).collect();
    paths.sort();
    for path in paths {
        let name = path.file_name().map_or_default(|name| name.to_string_lossy().into_owned());
        let is_folder = path.is_dir();
        let is_left_out = if is_folder { LEFT_OUT_FOLDERS.contains(&name.as_str()) || name.starts_with('.') } else { name.ends_with(".csproj") };
        let holds_nothing = is_folder && fs::read_dir(&path).is_ok_and(|mut entries| entries.next().is_none());
        if is_left_out {
            continue;
        }
        if is_folder && !holds_nothing {
            add_items_in(&path, items);
            continue;
        }
        let item_type = if is_folder {
            "Folder"
        } else if path.extension().is_some_and(|extension| extension == "cs") {
            "Compile"
        } else {
            "None"
        };
        items.push(ProjectItem { item_type: item_type.to_owned(), path: path.to_string_lossy().into_owned(), link: None, dependent_upon: None });
    }
}
