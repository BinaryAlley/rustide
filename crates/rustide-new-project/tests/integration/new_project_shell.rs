//! [`NewProjectShell`]: the shell with the text editor and what adds projects, whose picker is the test's own (specs/shell/new-project.md).

use std::{cell::RefCell, collections::BTreeSet, fs, path::PathBuf, rc::Rc};

use gpui::{App, AppContext as _, Entity, TestAppContext};
use rustide_commands::{AgentConnectionId, CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_editor_view::register_text_editor;
use rustide_new_project::{ProjectTaker, register_new_project};
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, ChangedFilesHook, CommandDispatcher, DockingService, DocumentWell, LanguageHost, MainWindow, OPEN_SOLUTIONS, SolutionService, StateRegistry,
    StatusMessage,
    fixtures::{expect_other_threads, switch_agent_permissions_off, switch_agent_permissions_on, switch_mcp},
    install_key_bindings, register_changed_files, register_shell_commands, register_shell_states,
};
use rustide_workspace::{
    HostLaunchOptions, LanguageHostClient,
    fixtures::{FakeLanguageHost, SolutionOnDisk},
};
use serde_json::{Value, json};

/// An agent, which may use the solution's folder only unless a test gives it another one.
pub(crate) const AGENT: CommandOrigin = CommandOrigin::Agent(Some(CONNECTION));

/// The connection of [`AGENT`].
pub(crate) const CONNECTION: AgentConnectionId = AgentConnectionId::new(5);

/// What an agent is told about a file outside of its folders (MCPOPTIONS-059).
pub(crate) const OUTSIDE: &str = "This did not run. The file is outside the folders AI agents may use.";

/// Adds a project that is on the disk already.
pub(crate) const ADD_EXISTING: &str = "file.add-existing-project";

/// The solution file as it is before a test adds something.
pub(crate) const SOLUTION: &str = "<Solution>\n  <!-- kept -->\n  <Folder Name=\"/Tools/\" />\n  <Project Path=\"App/App.csproj\" />\n</Solution>\n";

/// The solution file with `Library` in the solution itself.
pub(crate) const WITH_LIBRARY: &str = "<Solution>\n  <!-- kept -->\n  <Folder Name=\"/Tools/\" />\n  <Project Path=\"App/App.csproj\" />\n  <Project Path=\"Library/Library.csproj\" />\n</Solution>\n";

/// The shell with what adds projects, and the solution [`SOLUTION`] open in it. Beside its project `App` there are the projects `Library`, in the folder of the
/// solution, and `Shared`, outside of it, which it does not have.
pub(crate) struct NewProjectShell {
    /// The application.
    pub(crate) context: TestAppContext,
    /// The open solution.
    pub(crate) solution: Entity<SolutionService>,
    /// The open documents.
    documents: Entity<DocumentWell>,
    /// The files.
    pub(crate) files: SolutionOnDisk,
    /// What waits for the choice in each picker that was opened, in that order.
    pickers: Rc<RefCell<Vec<ProjectTaker>>>,
}

impl NewProjectShell {
    /// Sets up the shell with the solution open.
    ///
    /// # Errors
    ///
    /// Returns why that was not possible.
    pub(crate) fn new() -> Result<Self, String> {
        let shell = Self::with_nothing_open()?;
        let load = shell.files.load();
        fs::write(shell.files.solution_path(), SOLUTION).map_err(|error| error.to_string())?;
        shell.context.update(|app| shell.solution.update(app, |service, context| service.open_load(load, context)));
        shell.context.run_until_parked();
        Ok(shell)
    }

    /// Sets up the shell with no solution open.
    ///
    /// # Errors
    ///
    /// Returns why that was not possible.
    pub(crate) fn with_nothing_open() -> Result<Self, String> {
        Self::create(HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll")), false)
    }

    /// Sets up the shell with no solution open and the language host that `options` start.
    ///
    /// # Errors
    ///
    /// Returns why that was not possible.
    pub(crate) fn with_host(options: HostLaunchOptions) -> Result<Self, String> {
        Self::create(options, true)
    }

    /// Sets up the shell with no solution open. Its solutions are read by the host that `options` start, which also has the language services if
    /// `has_language_host` says so.
    fn create(options: HostLaunchOptions, has_language_host: bool) -> Result<Self, String> {
        let mut files = SolutionOnDisk::new();
        files.add_project("App", &[]);
        files.write("Shop/Library/Library.csproj", "<Project Sdk=\"Microsoft.NET.Sdk\" />");
        files.write("Outside/Shared/Shared.csproj", "<Project Sdk=\"Microsoft.NET.Sdk\" />");
        let context = TestAppContext::single();
        let pickers: Rc<RefCell<Vec<ProjectTaker>>> = Rc::default();
        let opened = Rc::clone(&pickers);
        let (solution, documents) = context.update(|app| {
            app.set_global(ActiveTheme(Theme::dark()));
            app.set_global(StatusMessage::default());
            if has_language_host {
                LanguageHost::set(app, LanguageHostClient::start(options.clone()));
            }
            let solution = app.new(|_| SolutionService::new(options));
            let documents = app.new(|_| DocumentWell::new());
            register_shell_commands(app, &solution, &documents).map_err(|error| error.to_string())?;
            register_shell_states(app, &solution).map_err(str::to_owned)?;
            register_text_editor(app).map_err(|error| error.to_string())?;
            let picker = Rc::new(move |_: &mut App, take: ProjectTaker| opened.borrow_mut().push(take));
            register_new_project(app, &solution, picker).map_err(|error| error.to_string())?;
            // What an agent has started is checked again when its turn comes (MCPOPTIONS-041).
            switch_mcp(app, true);
            switch_agent_permissions_on(app, &[OPEN_SOLUTIONS.name]);
            Ok::<_, String>((solution, documents))
        })?;
        context.run_until_parked();
        Ok(Self { context, solution, documents, files, pickers })
    }

    /// Opens the main window as the application does, over which dialogs open.
    pub(crate) fn open_window(&mut self) {
        self.context.update(install_key_bindings);
        let (solution, documents) = (self.solution.clone(), self.documents.clone());
        let docking = self.context.update(|app| app.new(|_| DockingService::new(0.25)));
        self.context.add_window_view(move |window, context| MainWindow::new(solution, docking, documents, window, context));
        self.context.run_until_parked();
    }

    /// Runs the command `id` with the arguments `pairs` of names and values for a person. What it starts in the background has not run yet.
    pub(crate) fn start(&self, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        self.context.update(|app| CommandDispatcher::run(CommandId::new(id), &arguments_of(pairs), app))
    }

    /// Runs the command `id` as [`Self::start`] does, and lets everything it started come to its end.
    pub(crate) fn run(&self, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let outcome = self.start(id, pairs);
        self.context.run_until_parked();
        outcome
    }

    /// Runs the command `id` for `agent`, with every permission on. What it starts in the background has not run yet, and goes by what the user has switched
    /// on: MCP and Open Solutions, unless a test switches them off.
    pub(crate) fn start_for(&self, agent: CommandOrigin, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        self.context.update(|app| {
            let all: BTreeSet<&'static str> = CommandDispatcher::permissions(app).iter().map(|permission| permission.name).collect();
            CommandDispatcher::run_with_permissions(app, agent, all, |agent_app| CommandDispatcher::run(CommandId::new(id), &arguments_of(pairs), agent_app))
        })
    }

    /// Runs the command `id` as [`Self::start_for`] does, and lets everything it started come to its end.
    pub(crate) fn run_for(&self, agent: CommandOrigin, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let outcome = self.start_for(agent, id, pairs);
        self.context.run_until_parked();
        outcome
    }

    /// Runs the command `id` for [`AGENT`] with the permissions that the user has switched on, and no others. What it starts in the background has not run yet.
    pub(crate) fn start_as_an_agent(&self, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let run = |app: &mut App| CommandDispatcher::run(CommandId::new(id), &arguments_of(pairs), app);
        self.context.update(|app| CommandDispatcher::run_for(app, AGENT, run))
    }

    /// Runs the command `id` as [`Self::start_as_an_agent`] does, and lets everything it started come to its end.
    pub(crate) fn run_as_an_agent(&self, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let outcome = self.start_as_an_agent(id, pairs);
        self.context.run_until_parked();
        outcome
    }

    /// Starts to add the project at `path` for [`AGENT`], or else for a person, with [`Self::start_as_an_agent`] or [`Self::start`].
    pub(crate) fn start_adding(&self, is_an_agents: bool, path: &str) -> CommandOutcome {
        let pairs = [("path", path)];
        if is_an_agents { self.start_as_an_agent(ADD_EXISTING, &pairs) } else { self.start(ADD_EXISTING, &pairs) }
    }

    /// Gives `answer` to the open question for [`AGENT`] with the permissions that the user has switched on, or else for a person, and lets everything that
    /// follows come to its end.
    pub(crate) fn give_answer(&self, is_an_agents: bool, answer: &str) -> CommandOutcome {
        let number = self.question().map_or_else(String::new, |(number, _)| number);
        let (id, pairs) = ("window.answer-question", [("question", number.as_str()), ("answer", answer)]);
        if is_an_agents { self.run_as_an_agent(id, &pairs) } else { self.run(id, &pairs) }
    }

    /// Lets up to `count` of the steps run that wait in the background, one after the other, and returns whether there were so many.
    pub(crate) fn take_steps(&self, count: usize) -> bool {
        (0..count).all(|_| self.context.executor().tick())
    }

    /// Gives the shell a language host that the test plays and that answers nothing by itself, so a project that is asked for goes on being read.
    pub(crate) fn give_language_host(&self) -> FakeLanguageHost {
        let host = FakeLanguageHost::default();
        expect_other_threads(&self.context);
        self.context.update(|app| LanguageHost::set(app, host.client()));
        host
    }

    /// Switches MCP off when `is_mcp` says so, or else Open Solutions, as the user does.
    pub(crate) fn switch_off(&self, is_mcp: bool) {
        self.context.update(|app| if is_mcp { switch_mcp(app, false) } else { switch_agent_permissions_off(app, &[OPEN_SOLUTIONS.name]) });
    }

    /// Returns the value of the state `state` as [`AGENT`] reads it.
    pub(crate) fn state_for_an_agent(&self, state: &str) -> Value {
        let read = |app: &mut App| StateRegistry::read(app, state).unwrap_or_default();
        self.context.update(|app| CommandDispatcher::run_for(app, AGENT, read))
    }

    /// Returns how many pickers were opened that were not answered yet.
    pub(crate) fn open_picker_count(&self) -> usize {
        self.pickers.borrow().len()
    }

    /// Chooses the file `relative` in the picker that was opened last, and lets everything that follows come to its end. Returns what the picker is told.
    ///
    /// # Errors
    ///
    /// Returns why the file is not taken.
    pub(crate) fn choose(&self, relative: &str) -> Result<(), String> {
        let take = self.pickers.borrow_mut().pop().ok_or("no picker is open")?;
        let path = self.files.path(relative);
        let taken = self.context.update(|app| CommandDispatcher::run_for(app, CommandOrigin::User, |user_app| take(path, user_app)));
        self.context.run_until_parked();
        taken
    }

    /// Returns the text of the solution file.
    pub(crate) fn solution_text(&self) -> String {
        fs::read_to_string(self.files.solution_path()).unwrap_or_default()
    }

    /// Returns the names of the projects of the open solution, in their order.
    pub(crate) fn projects(&self) -> Vec<String> {
        self.context.read(|app| {
            let paths = self.solution.read(app).session().map_or_else(Vec::new, |session| session.solution().project_paths());
            paths.iter().filter_map(|path| Some(path.file_stem()?.to_string_lossy().into_owned())).collect()
        })
    }

    /// Returns the value of the state `state`, or null when it is not registered.
    pub(crate) fn state(&self, state: &str) -> Value {
        self.context.read(|app| StateRegistry::read(app, state)).unwrap_or_default()
    }

    /// Returns the field `field` of the last addition, or null.
    pub(crate) fn last_addition(&self, field: &str) -> Value {
        let state = self.state("new-project.additions");
        state.get("additions").and_then(Value::as_array).and_then(|all| all.last()?.get(field).cloned()).unwrap_or_default()
    }

    /// Returns the text of the status bar.
    pub(crate) fn status(&self) -> String {
        self.context.read(|app| StatusMessage::text(app).to_string())
    }

    /// Returns whether the command that adds a project is enabled.
    pub(crate) fn can_add(&self) -> bool {
        self.context.read(|app| CommandDispatcher::is_enabled(app, CommandId::new(ADD_EXISTING)))
    }

    /// Returns the number of the open question and what kind it is of, or `None` when none is open.
    pub(crate) fn question(&self) -> Option<(String, String)> {
        let question = self.state("shell.question");
        Some((question.get("id")?.to_string(), question.get("kind")?.as_str()?.to_owned()))
    }

    /// Gives `answer` to the open question for `agent`. What waited for it has not gone on yet.
    pub(crate) fn start_answer(&self, agent: CommandOrigin, answer: &str) -> CommandOutcome {
        let number = self.question().map_or_else(String::new, |(number, _)| number);
        self.start_for(agent, "window.answer-question", &[("question", number.as_str()), ("answer", answer)])
    }

    /// Gives `answer` to the open question for `origin`.
    pub(crate) fn answer(&self, origin: CommandOrigin, answer: &str) -> CommandOutcome {
        let number = self.question().map_or_else(String::new, |(number, _)| number);
        let pairs = [("question", number.as_str()), ("answer", answer)];
        match origin {
            CommandOrigin::Agent(_) => self.run_for(origin, "window.answer-question", &pairs),
            CommandOrigin::User | CommandOrigin::Rustide => {
                self.context.update(|app| {
                    CommandDispatcher::run_for(app, origin, |user_app| {
                        CommandDispatcher::run(CommandId::new("window.answer-question"), &arguments_of(&pairs), user_app)
                    })
                });
                self.context.run_until_parked();
                CommandOutcome::Completed
            }
        }
    }

    /// Lets the solution file have unsaved changes of a feature, as those of the Configuration Manager. Saving them writes `saved` into it, or fails with the
    /// reason. Returns what counts the saves.
    pub(crate) fn change_solution_file(&self, saved: Result<&'static str, &'static str>) -> Rc<RefCell<usize>> {
        let path = self.files.solution_path();
        let save_count: Rc<RefCell<usize>> = Rc::default();
        let (counted, counting, listed) = (Rc::clone(&save_count), Rc::clone(&save_count), path.clone());
        let hook = ChangedFilesHook {
            changed_files: Rc::new(move |_| if *counted.borrow() == 0 { vec![listed.clone()] } else { Vec::new() }),
            save: Rc::new(move |app, only| {
                let is_wanted = *counting.borrow() == 0 && only.is_none_or(|paths| paths.contains(&path));
                is_wanted.then(|| {
                    let written = saved.map_err(str::to_owned).and_then(|text| fs::write(&path, text).map_err(|error| error.to_string()));
                    if written.is_ok() {
                        *counting.borrow_mut() += 1;
                    }
                    app.background_spawn(async move { written })
                })
            }),
        };
        self.context.update(|app| register_changed_files(app, hook));
        save_count
    }
}

/// Returns the arguments `pairs` of names and values.
fn arguments_of(pairs: &[(&str, &str)]) -> CommandArguments {
    pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value))
}

/// Returns the reason why `outcome` failed, or an empty text when it did not.
pub(crate) fn failure(outcome: &CommandOutcome) -> &str {
    if let CommandOutcome::Failed { message } = outcome { message } else { "" }
}

/// The result of an addition that has done what it was asked to.
pub(crate) fn succeeded() -> Value {
    json!("succeeded")
}
