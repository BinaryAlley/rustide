//! [`SeveralProjects`]: the window of a solution whose projects lie wherever a test puts them, also outside of the solution's folder.

use std::{fs, rc::Rc};

use async_channel::{Receiver, Sender};
use rustide_commands::{CommandOrigin, CommandOutcome};
use rustide_host_protocol::{EvaluatedProject, MessageToHost, PackageReference, ProjectEvaluationOutcome, RestoreFiles};
use rustide_user_interface::{PackageRestoreEnd, set_package_turns};
use rustide_workspace::{SolutionFile, SolutionLoad, SolutionLoadEvent, fixtures::SolutionOnDisk};
use serde_json::Value;

use crate::{
    changing_shell::PROJECT_TEXT,
    fake_turns::FakeTurns,
    packages_shell::{ASK_PACKAGE_SOURCES, PackagesShell},
    shop_host::ShopHost,
};

/// The permissions that a change needs.
pub(crate) const CHANGES: [&str; 2] = ["Run Programs", ASK_PACKAGE_SOURCES];

/// A project that references Alpha.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ProjectOnDisk {
    /// Its file, as [`SolutionOnDisk::path`] takes it. What is not in `Shop` is outside of the solution's folder.
    pub(crate) path: &'static str,
    /// The version of Alpha.
    pub(crate) alpha: &'static str,
    /// The central file that has this version, written like `path`, or `None` when the project names it itself.
    pub(crate) central_file: Option<&'static str>,
}

impl ProjectOnDisk {
    /// Returns a project that names the version `alpha` itself.
    pub(crate) const fn new(path: &'static str, alpha: &'static str) -> Self {
        Self { path, alpha, central_file: None }
    }

    /// Returns the same project with the version in the file `central_file`.
    pub(crate) const fn following(self, central_file: &'static str) -> Self {
        Self { central_file: Some(central_file), ..self }
    }

    /// Returns its name.
    pub(crate) fn name(&self) -> &'static str {
        self.path.rsplit('/').next().unwrap_or_default().trim_end_matches(".csproj")
    }

    /// Returns the text of its file with Alpha in the version `alpha`.
    pub(crate) fn text_with(&self, alpha: &str) -> String {
        if self.central_file.is_some() { PROJECT_TEXT.replace(" Version=\"1.0.0\"", "") } else { PROJECT_TEXT.replace("1.0.0", alpha) }
    }
}

/// Returns the text of a central file with Alpha in the version `alpha`.
pub(crate) fn central_text(alpha: &str) -> String {
    format!("<Project>\n  <ItemGroup>\n    <PackageVersion Include=\"Alpha\" Version=\"{alpha}\" />\n  </ItemGroup>\n</Project>\n")
}

/// The shell with the window of the solution in front.
pub(crate) struct SeveralProjects {
    /// The shell with the window.
    pub(crate) shell: PackagesShell,
    /// The files. The solution is in the folder `Shop`.
    pub(crate) files: SolutionOnDisk,
    /// What restores the packages.
    pub(crate) turns: Rc<FakeTurns>,
    /// The projects as they were at first.
    projects: Vec<ProjectOnDisk>,
    /// Where the events of the load go.
    sender: Sender<SolutionLoadEvent>,
    /// Keeps the events coming, whatever the shell does.
    _events: Receiver<SolutionLoadEvent>,
}

impl SeveralProjects {
    /// Writes `projects`, opens their solution and its window, with a host that answers as `answers` say and knows the versions of Alpha.
    ///
    /// # Errors
    ///
    /// Returns why that did not work.
    pub(crate) fn new(answers: ShopHost, projects: &[ProjectOnDisk]) -> Result<Self, String> {
        Self::with_files(SolutionOnDisk::new(), answers, projects)
    }

    /// Does what [`Self::new`] does where `files` has links already.
    ///
    /// # Errors
    ///
    /// Returns why that did not work.
    pub(crate) fn with_files(files: SolutionOnDisk, mut answers: ShopHost, projects: &[ProjectOnDisk]) -> Result<Self, String> {
        for project in projects {
            files.write(project.path, project.text_with(project.alpha));
            if let Some(central_file) = project.central_file {
                files.write(central_file, central_text(project.alpha));
            }
        }
        answers.alpha_versions = projects.iter().map(|project| (project.name(), Some(project.alpha))).collect();
        let solution = solution_of(&files, projects)?;
        let (sender, events) = async_channel::unbounded();
        let mut told = vec![SolutionLoadEvent::SolutionRead(solution)];
        told.extend(projects.iter().map(|project| evaluated(&files, project)));
        told.push(SolutionLoadEvent::Finished);
        for event in told {
            sender.try_send(event).map_err(|error| error.to_string())?;
        }
        let shell = PackagesShell::with_load(answers, SolutionLoad::with_events(events.clone()), || {})?;
        let turns = Rc::new(FakeTurns::default());
        let used = Rc::clone(&turns);
        shell.context.update(|app| set_package_turns(app, used));
        shell.run("packages.manage-solution", &[]);
        shell.settle();
        Ok(Self { shell, files, turns, projects: projects.to_vec(), sender, _events: events })
    }

    /// Shows `page` and selects `package`, as a person does.
    pub(crate) fn select(&self, page: &str, package: &str) {
        self.shell.run("packages.show-page", &[("page", page)]);
        self.shell.run("packages.select-package", &[("package", package)]);
        self.shell.settle();
    }

    /// Selects Alpha with the version 1.2.0 and lets a person check exactly `projects`.
    pub(crate) fn choose_for(&self, projects: &[ProjectOnDisk]) {
        self.select("installed", "Alpha");
        self.shell.run("packages.choose-version", &[("version", "1.2.0")]);
        self.shell.settle();
        for project in projects {
            self.shell.run("packages.check-project", &[("project", &self.files.path(project.path).to_string_lossy())]);
        }
    }

    /// Takes over a solution file that has exactly `projects`.
    ///
    /// # Errors
    ///
    /// Returns why the solution file makes no sense.
    pub(crate) fn take_solution_with(&self, projects: &[ProjectOnDisk]) -> Result<(), String> {
        let changed = solution_of(&self.files, projects)?;
        self.shell.context.update(|app| self.shell.solution.update(app, |service, context| service.take_changed_solution(changed, context)));
        self.shell.wait_until(|shell| !shell.context.read(|app| shell.solution.read(app).is_reading_projects()));
        Ok(())
    }

    /// Reports `project` as evaluated, as it is now.
    ///
    /// # Errors
    ///
    /// Returns why nobody hears it.
    pub(crate) fn evaluate(&self, project: &ProjectOnDisk) -> Result<(), String> {
        self.sender.try_send(evaluated(&self.files, project)).map_err(|error| error.to_string())
    }

    /// Returns what the file `relative` holds now.
    pub(crate) fn text(&self, relative: &str) -> String {
        fs::read_to_string(self.files.path(relative)).unwrap_or_default()
    }

    /// Returns the paths of those project files and central files that do not hold their first text any more.
    pub(crate) fn changed_files(&self) -> Vec<&'static str> {
        let own = self.projects.iter().map(|project| (project.path, project.text_with(project.alpha)));
        let central = self.projects.iter().filter_map(|project| Some((project.central_file?, central_text(project.alpha))));
        own.chain(central).filter(|(path, text)| self.text(path) != *text).map(|(path, _)| path).collect()
    }

    /// Returns for which projects the host was asked for the packages, by the names of their files, in this order.
    pub(crate) fn asked_projects(&self) -> Vec<String> {
        self.shell.asked(|message| {
            if let MessageToHost::ListInstalledPackagesRequest(request) = message { Some(file_name(&request.project_path).to_owned()) } else { None }
        })
    }

    /// Returns on which projects the host was asked to try something out, by the names of their files, in the order of these names.
    pub(crate) fn tried_projects(&self) -> Vec<String> {
        let mut tried = self.shell.asked(|message| {
            if let MessageToHost::PreparePackageChangeRequest(request) = message { Some(file_name(&request.project_path).to_owned()) } else { None }
        });
        tried.sort();
        tried
    }

    /// Returns what `field` is for each project in the table, as `origin` reads it.
    pub(crate) fn table(&self, origin: CommandOrigin, field: &str) -> Vec<Value> {
        let state = self.shell.state_for(origin, "packages.projects");
        let projects = state.get("projects").and_then(Value::as_array).cloned().unwrap_or_default();
        projects.iter().map(|project| project.get(field).cloned().unwrap_or_default()).collect()
    }

    /// Lets the next restore succeed.
    pub(crate) fn let_restore_succeed(&self) {
        self.turns.ends.borrow_mut().push_back(PackageRestoreEnd::Succeeded);
    }

    /// Waits until the change has ended, and returns its result with the message.
    pub(crate) fn wait_for_end(&self) -> (String, String) {
        self.shell.wait_until(|shell| shell.state("/isChanging") == false);
        let text = |pointer| self.shell.state(pointer).as_str().unwrap_or_default().to_owned();
        (text("/change/result"), text("/change/message"))
    }

    /// Returns the open question as `origin` reads it.
    pub(crate) fn question(&self, origin: CommandOrigin) -> Value {
        self.shell.state_for(origin, "shell.question")
    }

    /// Waits until the question `kind` is open.
    pub(crate) fn wait_for_question(&self, kind: &str) {
        self.shell.wait_until(|_| self.question(CommandOrigin::User).get("kind") == Some(&kind.into()));
    }

    /// Gives the open question the answer `answer` on behalf of `origin`.
    pub(crate) fn answer(&self, origin: CommandOrigin, answer: &str) -> CommandOutcome {
        let id = self.question(CommandOrigin::User).get("id").map_or_default(Value::to_string);
        self.shell.run_for(origin, "window.answer-question", &[("question", &id), ("answer", answer)])
    }
}

/// Returns the last part of `path`.
fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or_default()
}

/// Returns the solution `Shop` with `projects`, which is written too.
fn solution_of(files: &SolutionOnDisk, projects: &[ProjectOnDisk]) -> Result<SolutionFile, String> {
    let relative = |project: &ProjectOnDisk| project.path.strip_prefix("Shop/").map_or_else(|| format!("../{}", project.path), str::to_owned);
    let elements: String = projects.iter().map(|project| format!("<Project Path=\"{}\" />", relative(project))).collect::<Vec<_>>().concat();
    let text = format!("<Solution>{elements}</Solution>");
    let path = files.write("Shop/Shop.slnx", &text);
    SolutionFile::parse(&path, &text).map_err(|error| error.to_string())
}

/// Returns the report that `project` was evaluated.
fn evaluated(files: &SolutionOnDisk, project: &ProjectOnDisk) -> SolutionLoadEvent {
    let version = project.central_file.is_none().then(|| project.alpha.to_owned());
    let central_versions_file = project.central_file.map(|file| files.path(file).to_string_lossy().into_owned());
    let evaluated = EvaluatedProject {
        is_web_project: false,
        is_test_project: false,
        is_sdk_style: true,
        properties_folder: None,
        target_frameworks: Vec::new(),
        root_namespace: None,
        language_version: None,
        items: Vec::new(),
        item_patterns: Vec::new(),
        package_references: vec![PackageReference { name: "Alpha".to_owned(), version }],
        project_references: Vec::new(),
        framework_references: Vec::new(),
        analyzers: Vec::new(),
        start_target: None,
        restore: Some(RestoreFiles { folder: "C:/notes".to_owned(), inputs: Vec::new(), central_versions_file }),
        input_files: None,
        assembly_name: None,
    };
    SolutionLoadEvent::ProjectEvaluated {
        project_path: files.path(project.path),
        outcome: ProjectEvaluationOutcome::Evaluated { project: Box::new(evaluated) },
    }
}
