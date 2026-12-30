//! [`RestoringShell`]: the shell with a solution whose load the test plays, event by event, and whose projects have packages to restore.

use std::{
    cell::RefCell,
    fs::{self, File},
    io,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use async_channel::Sender;
use rustide_build::BuildOptions;
use rustide_commands::CommandOrigin;
use rustide_host_protocol::{BuildOutcome, BuildOutput, BuildSeverity, EvaluatedProject, MessageToHost, ProjectEvaluationOutcome, RestoreChoice, RestoreFiles};
use rustide_user_interface::{CommandDispatcher, LanguageHost, Setting, SettingsRegistry};
use rustide_workspace::{SolutionFile, SolutionLoad, SolutionLoadEvent, fixtures::FakeLanguageHost};
use serde_json::{Value, json};

use crate::build_shell::{BuildShell, PlayedBuild, report};

/// The command that restores the packages.
pub(crate) const RESTORE: &str = "packages.restore";

/// The command that cancels the running restore.
pub(crate) const CANCEL_RESTORE: &str = "packages.cancel-restore";

/// What the status bar says while packages are restored.
pub(crate) const RESTORING: &str = "Restoring packages...";

/// How long the cancelled build of a test gets before it is ended by force.
const CANCEL_LIMIT: Duration = Duration::from_millis(200);

/// The shell with the solution `Shop`. What its projects need is known once the test says that they were evaluated, and nothing of it was restored until the
/// test writes it.
pub(crate) struct RestoringShell {
    /// The shell, whose host plays the processes that restore and build.
    pub(crate) shell: BuildShell,
    /// The language host.
    pub(crate) languages: FakeLanguageHost,
    /// The names of the solution's projects.
    names: Vec<&'static str>,
    /// Where the events of the load go that is under way or was the last one.
    events: RefCell<Option<Sender<SolutionLoadEvent>>>,
}

impl RestoringShell {
    /// Sets up the shell with the projects `names`, with the solution still closed.
    ///
    /// # Errors
    ///
    /// Returns why that did not work.
    pub(crate) fn new(names: &[&'static str]) -> Result<Self, String> {
        let host = FakeLanguageHost::default();
        let options = BuildOptions::with_connection(host.connector()).with_cancel_limit(CANCEL_LIMIT);
        let projects: Vec<String> = names.iter().map(|name| format!("<Project Path=\"{name}/{name}.csproj\" />")).collect();
        let shell = BuildShell::with_options(host, options, &format!("<Solution>{}</Solution>", projects.concat()))?;
        let languages = FakeLanguageHost::default();
        shell.context.update(|app| LanguageHost::set(app, languages.client()));
        let restoring = Self { shell, languages, names: names.to_vec(), events: RefCell::default() };
        for name in names {
            let an_hour_ago = SystemTime::now() - Duration::from_secs(3_600);
            write(&restoring.project_path(name), "<Project />", an_hour_ago).map_err(|error| error.to_string())?;
        }
        Ok(restoring)
    }

    /// Returns the file of the project `name`.
    pub(crate) fn project_path(&self, name: &str) -> PathBuf {
        self.shell.path_of(name).join(format!("{name}.csproj"))
    }

    /// Returns the folder that a restore of the project `name` writes to.
    fn results_folder(&self, name: &str) -> PathBuf {
        self.shell.path_of(name).join("obj")
    }

    /// Returns the file that says that the package of every project is complete.
    pub(crate) fn package_file(&self) -> PathBuf {
        self.shell.path_of("packages").join("tiny.1.0.0.nupkg.sha512")
    }

    /// Writes what a successful restore of the project `name` leaves behind.
    ///
    /// # Errors
    ///
    /// Returns why a file could not be written.
    pub(crate) fn write_results(&self, name: &str) -> io::Result<()> {
        let folder = self.results_folder(name);
        let now = SystemTime::now();
        write(&self.package_file(), "a checksum", now)?;
        write(&folder.join("project.assets.json"), "{}", now)?;
        for extension in ["props", "targets"] {
            write(&folder.join(format!("{name}.csproj.nuget.g.{extension}")), "<Project />", now)?;
        }
        let results = json!({ "version": 2, "dgSpecHash": "3yvgIR8hJLI=", "success": true, "expectedPackageFiles": [self.package_file()], "logs": [] });
        write(&folder.join("project.nuget.cache"), &results.to_string(), now)
    }

    /// Writes what a successful restore leaves behind for all projects.
    ///
    /// # Errors
    ///
    /// Returns why a file could not be written.
    pub(crate) fn write_all_results(&self) -> io::Result<()> {
        self.names.iter().try_for_each(|name| self.write_results(name))
    }

    /// Starts opening the solution: its file is read, and none of its projects yet.
    ///
    /// # Errors
    ///
    /// Returns why the solution file could not be read.
    pub(crate) fn start_opening(&self) -> Result<(), String> {
        self.start_opening_for(CommandOrigin::User, &[])
    }

    /// Starts opening the solution as [`RestoringShell::start_opening`] does, on behalf of `origin`, which has the permissions called `names` if it is an
    /// agent.
    ///
    /// # Errors
    ///
    /// Returns why the solution file could not be read.
    pub(crate) fn start_opening_for(&self, origin: CommandOrigin, names: &[&'static str]) -> Result<(), String> {
        let solution = SolutionFile::read(&self.shell.path_of("Shop.slnx")).map_err(|error| error.to_string())?;
        let (sender, events) = async_channel::unbounded();
        *self.events.borrow_mut() = Some(sender);
        let load = SolutionLoad::with_events(events);
        self.shell.context.update(|app| {
            CommandDispatcher::run_with_permissions(app, origin, names.iter().copied().collect(), |origin_app| {
                self.shell.solution.update(origin_app, |service, context| service.open_load(load, context));
            });
        });
        self.send(SolutionLoadEvent::SolutionRead(solution));
        self.shell.context.run_until_parked();
        Ok(())
    }

    /// Reports the project `name` as evaluated, with packages that a restore brings.
    pub(crate) fn evaluate(&self, name: &str) {
        self.report(name, self.evaluation(name));
    }

    /// Returns what the language host finds in the project `name`, with packages that a restore brings.
    pub(crate) fn evaluation(&self, name: &str) -> ProjectEvaluationOutcome {
        let inputs = vec![self.project_path(name).to_string_lossy().into_owned()];
        evaluated(Some(RestoreFiles { folder: self.results_folder(name).to_string_lossy().into_owned(), inputs, central_versions_file: None }))
    }

    /// Reports the project `name` as evaluated, with `restore` as what a restore reads and writes.
    pub(crate) fn evaluate_with(&self, name: &str, restore: Option<RestoreFiles>) {
        self.report(name, evaluated(restore));
    }

    /// Reports `outcome` for the project `name`.
    pub(crate) fn report(&self, name: &str, outcome: ProjectEvaluationOutcome) {
        self.send(SolutionLoadEvent::ProjectEvaluated { project_path: self.project_path(name), outcome });
    }

    /// Reports that every project was reported. Nothing is worked on yet.
    pub(crate) fn finish_load(&self) {
        self.send(SolutionLoadEvent::Finished);
    }

    /// Sends `event` to the load, if there is one.
    fn send(&self, event: SolutionLoadEvent) {
        if let Some(sender) = self.events.borrow().as_ref() {
            drop(sender.try_send(event));
        }
    }

    /// Opens the solution and waits until its tree is complete.
    ///
    /// # Errors
    ///
    /// Returns that it did not load.
    pub(crate) fn open(&self) -> Result<(), String> {
        self.start_opening()?;
        for name in &self.names {
            self.evaluate(name);
        }
        self.finish_load();
        if self.shell.wait_until_shown(|_| !self.is_loading()) { Ok(()) } else { Err("the solution did not load".to_owned()) }
    }

    /// Returns whether the solution is still loading.
    pub(crate) fn is_loading(&self) -> bool {
        self.shell.context.read(|app| self.shell.solution.read(app).is_loading())
    }

    /// Opens the solution, whose packages are missing, and returns the restore that follows.
    ///
    /// # Errors
    ///
    /// Returns what did not happen.
    pub(crate) fn open_and_restore(&self) -> Result<PlayedBuild, String> {
        self.open()?;
        self.take_restore()
    }

    /// Returns the restore that was started, as the host sees it: asked for, and with nothing said yet.
    ///
    /// # Errors
    ///
    /// Returns what did not happen.
    pub(crate) fn take_restore(&self) -> Result<PlayedBuild, String> {
        // Without this state nothing can restore, and waiting for a process would take long.
        if self.state().is_null() || !self.shell.wait_until_shown(|_| self.is_restoring()) {
            return Err("no restore was started".to_owned());
        }
        let restore = self.shell.take_started_build().map_err(|error| error.to_string())?;
        if restore.request.restore == RestoreChoice::Only { Ok(restore) } else { Err(format!("a build was started: {:?}", restore.request)) }
    }

    /// Ends `restore` with `outcome`, and waits until Rustide knows.
    ///
    /// # Errors
    ///
    /// Returns what did not happen.
    pub(crate) fn end(&self, restore: &mut PlayedBuild, outcome: BuildOutcome) -> Result<(), String> {
        restore.send_response(outcome, [0; 4]).map_err(|error| error.to_string())?;
        if self.shell.wait_until_shown(|_| !self.is_restoring()) { Ok(()) } else { Err("the restore did not end".to_owned()) }
    }

    /// Ends `restore`, which found all packages.
    ///
    /// # Errors
    ///
    /// Returns what did not happen.
    pub(crate) fn succeed(&self, restore: &mut PlayedBuild) -> Result<(), String> {
        self.write_all_results().map_err(|error| error.to_string())?;
        self.end(restore, BuildOutcome::Succeeded)
    }

    /// Returns the state of the restore.
    pub(crate) fn state(&self) -> Value {
        self.shell.state("packages.restore")
    }

    /// Returns whether a restore runs.
    pub(crate) fn is_restoring(&self) -> bool {
        self.state().get("isRunning") == Some(&json!(true))
    }

    /// Returns the items of the status bar that belong to something that runs.
    pub(crate) fn running_items(&self) -> Vec<Value> {
        let items = self.shell.state("shell.status-bar").get("items").and_then(Value::as_array).cloned().unwrap_or_default();
        items.into_iter().filter(|item| item.get("side") == Some(&json!("running"))).collect()
    }

    /// Returns whether nothing was started in some seconds, neither a restore nor a build.
    pub(crate) fn starts_nothing(&self) -> bool {
        self.shell.settle();
        self.shell.host.try_next_start().is_none()
    }

    /// Gives the setting `name` the value `value`, as the user chose it.
    pub(crate) fn choose(&self, name: &'static str, value: bool) {
        self.choose_any(name, &json!(value));
    }

    /// Gives the setting `name` the value `value`, whatever it is.
    pub(crate) fn choose_any(&self, name: &'static str, value: &Value) {
        let setting = Setting { name, default: Value::Null, description: "The test's own view of it." };
        self.shell.context.update(|app| SettingsRegistry::set(app, &setting, value.clone()));
        self.shell.context.run_until_parked();
    }

    /// Returns the error `text` of NuGet about the packages of the project `name`.
    pub(crate) fn package_error(&self, name: &str, text: &str) -> BuildOutput {
        let mut output = report(None, BuildSeverity::Error, text, Some(&self.project_path(name).to_string_lossy()));
        if let Some(diagnostic) = &mut output.diagnostic {
            diagnostic.code = Some("NU1102".to_owned());
            diagnostic.tool = None;
            diagnostic.line = None;
            diagnostic.column = None;
            diagnostic.target_framework = None;
        }
        output
    }
}

/// Returns what the language host finds in a project of which a restore reads and writes `restore`.
fn evaluated(restore: Option<RestoreFiles>) -> ProjectEvaluationOutcome {
    let project = EvaluatedProject {
        is_web_project: false,
        is_test_project: false,
        is_sdk_style: true,
        properties_folder: None,
        target_frameworks: vec!["net11.0".to_owned()],
        root_namespace: None,
        language_version: None,
        items: Vec::new(),
        item_patterns: Vec::new(),
        package_references: Vec::new(),
        project_references: Vec::new(),
        framework_references: Vec::new(),
        analyzers: Vec::new(),
        start_target: None,
        restore,
        input_files: None,
        assembly_name: None,
    };
    ProjectEvaluationOutcome::Evaluated { project: Box::new(project) }
}

/// Returns whether `message` cancels the request.
pub(crate) const fn is_cancellation(message: &MessageToHost) -> bool {
    matches!(message, MessageToHost::CancelRequestNotification(_))
}

/// Writes the file at `path` with its folder, last changed at `time`.
///
/// # Errors
///
/// Returns why it could not be written.
fn write(path: &Path, text: &str, time: SystemTime) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    fs::write(path, text)?;
    File::options().write(true).open(path)?.set_modified(time)
}
