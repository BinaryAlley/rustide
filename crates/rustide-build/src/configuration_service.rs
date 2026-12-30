//! The [`ConfigurationService`] type: the active configuration and platform, the Configuration Manager and its dialogs, and the debug toolbar's
//! configuration boxes and start controls (specs/build/configurations.md, specs/build/start-toolbar.md).

use std::{
    array,
    collections::{HashMap, HashSet},
    iter, mem,
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui::{App, AppContext as _, Bounds, Context, Entity, Global, Pixels, SharedString, Subscription, Task};
use rustide_commands::{
    AgentAccess, Command, CommandArguments, CommandId, CommandOrigin, CommandParameter, MenuCommandRow, MenuItem, ParameterKind, PermissionNeed,
};
use rustide_platform::{PathDestination, is_same_path};
use rustide_theme::LogicalPixels;
use rustide_user_interface::{
    ActiveTheme, AgentPermissions, ChangedFileLister, ChangedFileSaver, ChangedFilesHook, ColumnSorting, CommandDispatcher, CommandEnablement, CommandHandler,
    DELETE_FILES, DebugService, DialogError, FileAccess, GroupPlace, ModalDialog, OPEN_SOLUTIONS, OpenSolutionSaves, ProjectUsedLast, Question, QuestionAnswer,
    QuestionItem, QuestionKind, QuestionService, RegistrationError, SolutionEvent, SolutionService, SortValue, StartupMark, StatePart, StateRegistry,
    StatusMessage, ToolbarButton, ToolbarButtonBounds, ToolbarDropDownBox, ToolbarGroup, ToolbarItem, follow_changed_files, main_document_well,
    note_after_saving, note_failed_save, register_changed_files, register_toolbar_group,
};
use rustide_workspace::{
    LaunchProfile, ProjectConfigurations, ProjectState, RememberedConfiguration, RememberedConfigurationsFile, SolutionEntry, SolutionFile, SolutionSession,
    StartupChoice, TextFile, change_solution_file,
};
use serde_json::{Value, json};

use crate::{
    BuildService,
    chosen_projects::unloaded_text,
    configuration_dialogs,
    configuration_files::{change_project_file, unclear_names},
    configuration_model::{ConfigurationModel, ModelProject, NameProblem, project_name},
    debug_commands::{
        CHOOSE_PROJECT_PARAMETERS, CLOSE_CONFIGURATION_LIST, CLOSE_CONFIGURATION_MANAGER, CLOSE_LINKED_BROWSERS_LIST, CLOSE_PLATFORM_LIST, CLOSE_START_LIST,
        CLOSE_STARTUP_ITEM_LIST, CONFIGURATION_LIST, CONFIGURATION_MANAGER, CONFIGURE_STARTUP_PROJECTS, CREATE_CONFIGURATION, CREATE_PARAMETERS,
        CREATE_PLATFORM, DEBUG_PROPERTIES, EDIT_APPLY_RENAME, EDIT_CANCEL_RENAME, EDIT_CLOSE, EDIT_REMOVE, EDIT_SELECT, EDIT_SET_NAME,
        EDIT_SET_REMOVE_FROM_PROJECTS, EDIT_START_RENAME, HOT_RELOAD, LINKED_BROWSERS_LIST, MANAGER_CHOOSE_PROJECT_CONFIGURATION,
        MANAGER_CHOOSE_PROJECT_PLATFORM, MANAGER_CHOOSE_SOLUTION_CONFIGURATION, MANAGER_CHOOSE_SOLUTION_PLATFORM, MANAGER_CLOSE_LIST,
        MANAGER_OPEN_PROJECT_CONFIGURATION_LIST, MANAGER_OPEN_PROJECT_PLATFORM_LIST, MANAGER_OPEN_SOLUTION_CONFIGURATION_LIST,
        MANAGER_OPEN_SOLUTION_PLATFORM_LIST, MANAGER_SELECT_PROJECT, MANAGER_SET_COLUMN_WIDTH, MANAGER_SORT_COLUMN, MANAGER_TOGGLE_BUILD,
        NEW_CONFIGURATION_CANCEL, NEW_CONFIGURATION_CONFIRM, NEW_CONFIGURATION_SET_COPY_FROM, NEW_CONFIGURATION_SET_CREATE, NEW_CONFIGURATION_SET_NAME,
        NEW_PLATFORM_CANCEL, NEW_PLATFORM_CONFIRM, NEW_PLATFORM_SET_COPY_FROM, NEW_PLATFORM_SET_CREATE, NEW_PLATFORM_SET_NAME, OPEN_LINKED_BROWSERS_DASHBOARD,
        PLATFORM_LIST, REFRESH_LINKED_BROWSERS, REMOVE_CONFIGURATION, REMOVE_PARAMETERS, REMOVE_PLATFORM, RENAME_CONFIGURATION, RENAME_PARAMETERS,
        RENAME_PLATFORM, SELECT_STARTUP_ITEM, SELECT_WEB_BROWSER, SET_COLUMN_WIDTH_PARAMETERS, SET_CONFIGURATION, SET_PAIR_PARAMETERS, SET_PLATFORM,
        SET_PROJECT_CONTEXT, SET_PROJECT_CONTEXT_PARAMETERS, SORT_COLUMN_PARAMETERS, START, START_LIST, START_WITHOUT_DEBUGGING, TOGGLE_CSS_HOT_RELOAD,
        TOGGLE_LINKED_BROWSERS, TOGGLE_SCRIPT_DEBUGGING, VALUE_PARAMETERS, hot_reload_command, linked_browsers_command, startup_item_command,
    },
    debug_toolbar_overlay,
    launch_profile_commands::{PROFILE_ARGUMENT, SELECT_LAUNCH_PROFILE, SHARED_ARGUMENT, register_launch_profiles},
    launch_profile_service::{LaunchProfileEvent, LaunchProfileService},
    name_change::{NameAction, NameChange, NameCreation},
    session_boxes::{current_thread_row, frame_rows, process_rows, register_session_boxes, thread_rows},
    startup_candidate::{StartupCandidate, startup_items, startup_project},
    startup_page::StartupPage,
    startup_page_commands::register_startup_page,
    startup_page_dialog::StartupPageDialog,
    startup_state::StartupState,
};

/// The label that a copy-from list shows when nothing is copied.
pub(crate) const COPY_EMPTY: &str = "<Empty>";
/// The row that opens a New dialog.
pub(crate) const NEW_ROW: &str = "<New...>";
/// The row that opens an Edit dialog.
pub(crate) const EDIT_ROW: &str = "<Edit...>";
/// The platforms that a New Platform dialog offers besides the solution's own (BUILDCONFIG-042).
pub(crate) const KNOWN_PLATFORMS: [&str; 4] = ["ARM32", "ARM64", "x64", "x86"];
/// The id of the Configuration Manager's Project column (BUILDCONFIG-031).
pub(crate) const COLUMN_PROJECT: &str = "project";
/// The id of its Configuration column.
pub(crate) const COLUMN_CONFIGURATION: &str = "configuration";
/// The id of its Platform column.
pub(crate) const COLUMN_PLATFORM: &str = "platform";
/// The id of its Build column.
pub(crate) const COLUMN_BUILD: &str = "build";
/// The id of its Deploy column.
pub(crate) const COLUMN_DEPLOY: &str = "deploy";
/// The ids of the grid's columns, left to right.
pub(crate) const GRID_COLUMNS: [&str; 5] = [COLUMN_PROJECT, COLUMN_CONFIGURATION, COLUMN_PLATFORM, COLUMN_BUILD, COLUMN_DEPLOY];
/// The title of the Configuration Manager dialog.
pub(crate) const MANAGER_TITLE: &str = "Configuration Manager";
/// The question kind that asks before a configuration or platform is removed (BUILDCONFIG-046).
const REMOVE_NAME_KIND: &str = "build.remove-name";
/// The question kind that asks before the active configuration or platform is removed, after which the solution is loaded again (BUILDCONFIG-062).
const REMOVE_ACTIVE_NAME_KIND: &str = "build.remove-active-name";
/// What the startup item shows when no project of the solution can be started (STARTBAR-044).
const NO_STARTUP_ITEM: &str = "No Startup Item";
/// The argument of `debug.select-startup-item` that names the project to choose.
const STARTUP_PROJECT_ARGUMENT: &str = "project";
/// What the agent explanation of a removal says.
const REMOVE_EXPLANATION: &str = "Removing a configuration or platform asks a question first and loses settings that used to belong to it, so an agent needs Delete Files. For the active one it needs Open Solutions as well, because the solution is loaded again then.";
/// What the agent explanation of creating or renaming a configuration or platform says.
const CHANGE_NAMES_EXPLANATION: &str = "When another configuration or platform of the solution is active afterwards, the solution is loaded again, which can run what its files say, so an agent needs Open Solutions then.";
/// What an agent needs to choose the active configuration or platform: the language host loads the solution again (BUILDCONFIG-062).
const LOADS_SOLUTION: AgentAccess = AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&OPEN_SOLUTIONS)]);
/// What an agent is told about a project whose path nobody has followed yet, shortly after the solution opened (BUILDCONFIG-065).
const UNREAD_PROJECT_REFUSAL: &str =
    "This did not run. Rustide is still finding out where this project file lies, and AI agents cannot change it before that. Try again in a moment.";
/// The answer that removes the name.
const REMOVE_ANSWER: QuestionAnswer = QuestionAnswer { id: "remove", permissions: &[&DELETE_FILES], is_default: false, is_way_out: false };
/// The answer that removes the active name.
const REMOVE_ACTIVE_ANSWER: QuestionAnswer = QuestionAnswer { permissions: &[&DELETE_FILES, &OPEN_SOLUTIONS], ..REMOVE_ANSWER };
/// The default answer and the way out: Cancel (BUILDCONFIG-046).
const CANCEL_ANSWER: QuestionAnswer = QuestionAnswer { id: "cancel", permissions: &[], is_default: true, is_way_out: true };
/// The question before removing a configuration or platform.
const REMOVE_NAME: QuestionKind = QuestionKind {
    id: REMOVE_NAME_KIND,
    description: "Whether a configuration or platform of the solution or of a project is removed, which can lose project settings that belong to it.",
    answers: &[REMOVE_ANSWER, CANCEL_ANSWER],
    user_only: None,
};
/// The question before removing the active configuration or platform.
const REMOVE_ACTIVE_NAME: QuestionKind = QuestionKind {
    id: REMOVE_ACTIVE_NAME_KIND,
    description: "Whether the active configuration or platform of the solution is removed, which can lose project settings that belong to it and loads the solution again.",
    answers: &[REMOVE_ACTIVE_ANSWER, CANCEL_ANSWER],
    user_only: None,
};

/// The application's configuration service.
struct MainConfiguration(Entity<ConfigurationService>);

impl Global for MainConfiguration {}

/// What the Configuration Manager keeps besides its rows.
#[derive(Debug, Clone)]
pub(crate) struct ManagerState {
    /// The project whose row is selected, if any.
    pub selected_project: Option<PathBuf>,
    /// The open box list in the dialog, if any.
    pub open_list: Option<ManagerOpenList>,
    /// The column the grid is sorted by and the direction, when the user chose one (BUILDCONFIG-031).
    pub sort: Option<ColumnSorting>,
    /// The widths that the user dragged the columns to, in column order, or `None` for the default width (BUILDCONFIG-031).
    pub widths: [Option<LogicalPixels>; 5],
}

/// Which list of a Configuration Manager box is open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ManagerOpenList {
    /// The solution configuration box.
    SolutionConfiguration,
    /// The solution platform box.
    SolutionPlatform,
    /// The configuration box of a project row.
    ProjectConfiguration(PathBuf),
    /// The platform box of a project row.
    ProjectPlatform(PathBuf),
}

/// The state of the New Solution Configuration or New Project Configuration dialog (BUILDCONFIG-040, BUILDCONFIG-043).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NewConfigurationState {
    /// The project the dialog is for, or `None` for the solution.
    pub target: Option<PathBuf>,
    /// The name typed.
    pub name: String,
    /// The entry chosen in Copy settings from.
    pub copy_from: String,
    /// Whether Create new project configurations is checked.
    pub create_in_projects: bool,
}

/// The state of the New Solution Platform or New Project Platform dialog (BUILDCONFIG-042, BUILDCONFIG-043).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NewPlatformState {
    /// The project the dialog is for, or `None` for the solution.
    pub target: Option<PathBuf>,
    /// The platform typed or chosen.
    pub name: String,
    /// The entry chosen in Copy settings from.
    pub copy_from: String,
    /// Whether Create new project platforms is checked.
    pub create_in_projects: bool,
}

/// Whether an Edit dialog edits configurations or platforms.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EditKind {
    /// Configurations.
    Configurations,
    /// Platforms.
    Platforms,
}

/// The configuration or platform whose name is being typed in an Edit dialog (BUILDCONFIG-045).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Renaming {
    /// The name that the row had.
    pub original: String,
    /// What the box holds now.
    pub text: String,
}

/// The state of an Edit Solution/Project Configurations/Platforms dialog (BUILDCONFIG-044, BUILDCONFIG-045).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct EditState {
    /// The project the dialog is for, or `None` for the solution.
    pub target: Option<PathBuf>,
    /// Whether it edits configurations or platforms.
    pub kind: EditKind,
    /// The selected name.
    pub selected: Option<String>,
    /// The name being renamed, when one is.
    pub renaming: Option<Renaming>,
    /// Whether removing also takes the name out of projects that no longer use it.
    pub remove_from_projects: bool,
}

/// The modal windows of the dialogs, while they are open.
#[derive(Debug, Default)]
pub(crate) struct DialogHandles {
    /// The Configuration Manager.
    pub manager: Option<ModalDialog>,
    /// The New Configuration dialog.
    pub new_configuration: Option<ModalDialog>,
    /// The New Platform dialog.
    pub new_platform: Option<ModalDialog>,
    /// The Edit dialog.
    pub edit: Option<ModalDialog>,
    /// The page "Configure Startup Projects".
    pub startup_page: Option<ModalDialog>,
}

/// The open lists under the toolbar boxes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ToolbarListKind {
    /// The solution configuration list.
    Configuration,
    /// The solution platform list.
    Platform,
    /// The startup item's list.
    StartupItem,
    /// The Start button's list.
    Start,
    /// The linked browsers button's list.
    LinkedBrowsers,
    /// The list of the box Process (DEBUGRUN-011).
    Process,
    /// The list of the box Thread (DEBUGRUN-168).
    Thread,
    /// The list of the box Stack Frame (DEBUGRUN-011).
    Frame,
}

/// The list under a toolbar box, ready to draw.
pub(crate) struct ActiveToolbarList {
    /// Which list it is.
    pub kind: ToolbarListKind,
    /// The rows, top to bottom.
    pub rows: Vec<ToolbarListRow>,
    /// Where the box was drawn.
    pub anchor: Option<Bounds<Pixels>>,
    /// Which row has the highlight when the list opens.
    pub initial_row: Option<usize>,
}

/// One row of a list under a toolbar box.
#[derive(Debug, Clone)]
#[expect(clippy::struct_excessive_bools, reason = "each flag is an independent fact of a menu row that the state reports")]
pub(crate) struct ToolbarListRow {
    /// The label.
    pub label: SharedString,
    /// The icon, if it has one.
    pub icon: Option<&'static str>,
    /// The shortcut text, if it has one.
    pub shortcut: Option<SharedString>,
    /// Whether it shows a check mark.
    pub is_checked: bool,
    /// Whether it is a separator line.
    pub is_separator: bool,
    /// Whether it can be chosen.
    pub is_enabled: bool,
    /// Whether its command is implemented.
    pub is_implemented: bool,
    /// Whether it shows a submenu arrow.
    pub has_submenu_arrow: bool,
    /// What it runs when chosen.
    pub command: CommandId,
    /// What it is run with.
    pub arguments: CommandArguments,
}

/// Whether the linked browsers feature and CSS Hot Reload are on, and whether script debugging is on (STARTBAR-031).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StartSettings {
    /// Whether Linked Browsers is enabled. Off at first.
    pub is_linked_browsers_enabled: bool,
    /// Whether CSS Hot Reload is enabled. On at first.
    pub is_css_hot_reload_enabled: bool,
    /// Whether script debugging is enabled. Off at first.
    pub is_script_debugging_enabled: bool,
}

impl Default for StartSettings {
    fn default() -> Self {
        Self { is_linked_browsers_enabled: false, is_css_hot_reload_enabled: true, is_script_debugging_enabled: false }
    }
}

/// The bounds at which the debug toolbar's controls are drawn, so that lists and tooltips hang from them.
#[derive(Debug, Default)]
pub(crate) struct DebugToolbarBounds {
    /// The configuration box.
    pub configuration: ToolbarButtonBounds,
    /// The platform box.
    pub platform: ToolbarButtonBounds,
    /// The startup item button.
    pub startup: ToolbarButtonBounds,
    /// The Start button.
    pub start: ToolbarButtonBounds,
    /// The Start Without Debugging button.
    pub start_without_debugging: ToolbarButtonBounds,
    /// The Hot Reload button.
    pub hot_reload: ToolbarButtonBounds,
    /// The linked browsers button.
    pub linked_browsers: ToolbarButtonBounds,
    /// The box Process.
    pub process: ToolbarButtonBounds,
    /// The box Thread.
    pub thread: ToolbarButtonBounds,
    /// The box Stack Frame.
    pub frame: ToolbarButtonBounds,
}

/// What a removal asks the user to confirm.
#[derive(Debug, Clone)]
struct RemovalRequest {
    /// The kind of name removed.
    kind: EditKind,
    /// The project whose name is removed, or `None` for the solution.
    target: Option<PathBuf>,
    /// The name removed.
    name: String,
    /// Whether a removed solution name is taken out of the projects that no longer use it.
    remove_from_projects: bool,
}

impl RemovalRequest {
    /// Returns the removal of a name of `kind` that `arguments` of a command ask for.
    ///
    /// # Errors
    ///
    /// Returns which argument is missing or cannot be read.
    fn read(kind: EditKind, arguments: &CommandArguments) -> Result<Self, String> {
        let name = arguments.get("name").ok_or_else(|| "The command needs a name.".to_owned())?.to_owned();
        let remove_from_projects = parse_bool(arguments.get("removeFromProjects").unwrap_or("false"))?;
        Ok(Self { kind, target: arguments.get("project").map(PathBuf::from), name, remove_from_projects })
    }
}

/// What the background writer remembers for a solution.
struct RememberedWrite {
    /// The solution file.
    solution_path: PathBuf,
    /// The active configuration.
    configuration: String,
    /// The active platform.
    platform: String,
    /// What was chosen just now besides the pair.
    part: RememberedPart,
}

/// What was chosen just now for a solution. Everything else that is remembered for it stays.
#[derive(Debug, Clone)]
enum RememberedPart {
    /// The pair alone.
    Pair,
    /// The startup project (STARTBAR-013).
    Project(PathBuf),
    /// The startup choice (REFS-058).
    Choice(StartupChoice),
}

/// The configuration service: the active pair of the open solution, the Configuration Manager and its dialogs, and the start controls.
#[derive(Debug)]
pub(crate) struct ConfigurationService {
    /// The open solution.
    solution: Entity<SolutionService>,
    /// The builds, which disable the controls while one runs.
    build: Entity<BuildService>,
    /// The remembered pairs file, when there is a configuration folder.
    remembered_file: Option<RememberedConfigurationsFile>,
    /// The remembered pairs, by solution path.
    remembered_pairs: Vec<RememberedConfiguration>,
    /// Sends each choice to the background writer, which writes them in order so that the newest choice wins.
    remembered_writer: Option<async_channel::Sender<RememberedWrite>>,
    /// Whether the user chose the active pair of the open solution, so that a remembered pair that arrives later does not replace it.
    has_chosen_pair: bool,
    /// The projects of the open solution in the order of the solution file, as the startup item knows them.
    pub(crate) startup_candidates: Vec<StartupCandidate>,
    /// What is started: one project or a launch profile.
    pub(crate) startup: StartupState,
    /// The launch profiles of the open solution.
    pub(crate) profiles: Entity<LaunchProfileService>,
    /// The startup project that was chosen for the open solution, by the user or as it was remembered. The solution may no longer have it.
    chosen_startup_project: Option<PathBuf>,
    /// Whether the user chose the startup project of the open solution, so that a remembered one that arrives later does not replace it.
    has_chosen_startup_project: bool,
    /// Whether the solution has projects and the user has unloaded all of them, so that there is nothing to choose a configuration for (SECTX-049).
    has_only_unloaded_projects: bool,
    /// The configuration model of the open solution, or `None` while none is open.
    pub(crate) model: Option<ConfigurationModel>,
    /// Where the path of each project file of the open solution led when the project was read, for what an agent may change (BUILDCONFIG-065). A project
    /// that was not read yet is missing.
    project_destinations: HashMap<PathBuf, PathDestination>,
    /// The task that reads the project configurations of the open solution.
    project_configurations_task: Option<Task<()>>,
    /// The projects that were added to the open solution and whose files are still read, so that the model lacks them.
    projects_being_read: HashSet<PathBuf>,
    /// The task that loads the remembered pairs.
    remembered_load_task: Option<Task<()>>,
    /// The open list under a toolbar box.
    pub(crate) open_list: Option<ToolbarListKind>,
    /// Where the debug toolbar's controls were drawn.
    pub(crate) bounds: DebugToolbarBounds,
    /// The modal windows of the open dialogs.
    pub(crate) dialogs: DialogHandles,
    /// The Configuration Manager's state, while it is open.
    pub(crate) manager: Option<ManagerState>,
    /// The New Configuration dialog's state, while it is open.
    pub(crate) new_configuration: Option<NewConfigurationState>,
    /// The New Platform dialog's state, while it is open.
    pub(crate) new_platform: Option<NewPlatformState>,
    /// The Edit dialog's state, while it is open.
    pub(crate) edit: Option<EditState>,
    /// The draft of the page "Configure Startup Projects", while it is open (REFS-066).
    pub(crate) startup_page: Option<StartupPage>,
    /// The start controls' choices.
    pub(crate) start_settings: StartSettings,
    /// The subscriptions to the solution and the builds.
    _subscriptions: Vec<Subscription>,
}

impl ConfigurationService {
    /// Returns the service that exists in `app`, if there is one.
    pub(crate) fn main(app: &App) -> Option<Entity<Self>> {
        app.try_global::<MainConfiguration>().map(|main| main.0.clone())
    }

    /// Creates the service for `solution`, `build` and the remembered pairs in `folder`.
    pub(crate) fn create(app: &mut App, solution: &Entity<SolutionService>, build: &Entity<BuildService>, folder: Option<PathBuf>) -> Entity<Self> {
        let remembered_file = folder.map(RememberedConfigurationsFile::new);
        let (remembered_writer, writes) = async_channel::unbounded::<RememberedWrite>();
        let file_writer = remembered_file.clone().map(|file| (file, writes));
        let has_writer = file_writer.is_some();
        let profiles = LaunchProfileService::create(app, solution);
        let service = app.new(|context: &mut Context<'_, Self>| {
            if let Some((file, receiver)) = file_writer {
                context.background_spawn(Self::write_remembered(file, receiver)).detach();
            }
            let subscriptions: Vec<Subscription> = vec![
                context.observe(solution, |this, _, observer_context| this.follow_solution(observer_context)),
                context.subscribe(solution, |this, _, event, subscriber_context| this.follow_change(event, subscriber_context)),
                context.observe(build, |this, _, observer_context| this.follow_build(observer_context)),
                context.subscribe(&profiles, |this, _, event, subscriber_context| this.follow_profile(event, subscriber_context)),
                context.observe(&profiles, |this, _, observer_context| {
                    this.follow_files_in_page(observer_context);
                    Self::show_startup_change(observer_context);
                }),
                context.observe_global::<ProjectUsedLast>(Self::follow_selected_project),
            ];
            Self {
                solution: solution.clone(),
                build: build.clone(),
                remembered_file,
                remembered_pairs: Vec::new(),
                remembered_writer: has_writer.then_some(remembered_writer),
                has_chosen_pair: false,
                startup_candidates: Vec::new(),
                startup: StartupState::default(),
                profiles,
                chosen_startup_project: None,
                has_chosen_startup_project: false,
                has_only_unloaded_projects: false,
                model: None,
                project_destinations: HashMap::new(),
                project_configurations_task: None,
                projects_being_read: HashSet::new(),
                remembered_load_task: None,
                open_list: None,
                bounds: DebugToolbarBounds::default(),
                dialogs: DialogHandles::default(),
                manager: None,
                new_configuration: None,
                new_platform: None,
                edit: None,
                startup_page: None,
                start_settings: StartSettings::default(),
                _subscriptions: subscriptions,
            }
        });
        app.set_global(MainConfiguration(service.clone()));
        app.observe(&service, |observed, observer_app| {
            let mark = observed.read(observer_app).startup_mark(observer_app);
            StartupMark::set(observer_app, mark);
        })
        .detach();
        Self::load_remembered(&service, app);
        service
    }

    /// Writes to `file` what `receiver` gets, one after another, on a background thread.
    async fn write_remembered(file: RememberedConfigurationsFile, receiver: async_channel::Receiver<RememberedWrite>) {
        while let Ok(write) = receiver.recv().await {
            let RememberedWrite { solution_path, configuration, platform, part } = &write;
            let written = match part {
                RememberedPart::Pair => file.remember(solution_path, configuration, platform),
                RememberedPart::Project(project) => file.remember_startup_project(solution_path, configuration, platform, project),
                RememberedPart::Choice(choice) => file.remember_startup_choice(solution_path, configuration, platform, choice),
            };
            if let Err(error) = written {
                tracing::warn!(%error, "what was chosen for the solution could not be remembered");
            }
        }
    }

    /// Starts reading the remembered pairs in the background and takes them in when done.
    fn load_remembered(service: &Entity<Self>, app: &mut App) {
        let Some(file) = service.read(app).remembered_file.clone() else { return };
        let read = app.background_spawn(async move { file.read().map_err(|error| error.to_string()) });
        let service_for_task = service.downgrade();
        let task = app.spawn(async move |task_app| {
            let result = read.await;
            if service_for_task.update(task_app, |this, context| this.take_remembered(result, context)).is_err() {
                tracing::debug!("the remembered configurations arrived after the configuration service was gone");
            }
        });
        service.update(app, |this, _| this.remembered_load_task = Some(task));
    }

    /// Takes the `result` of reading the remembered pairs.
    fn take_remembered(&mut self, result: Result<Vec<RememberedConfiguration>, String>, context: &mut Context<'_, Self>) {
        self.remembered_load_task = None;
        match result {
            Ok(pairs) => self.remembered_pairs = pairs,
            Err(reason) => tracing::warn!(reason, "the remembered configurations could not be read"),
        }
        let path = self.model.as_ref().map(|model| model.solution_path.clone());
        let remembered = path.as_deref().and_then(|path| self.remembered_for(path));
        if !self.has_chosen_startup_project
            && let Some(project) = remembered.as_ref().and_then(|known| known.startup_project.clone())
        {
            self.chosen_startup_project = Some(project.clone());
            self.replace_unloaded_startup_project(Some(&project), context);
        }
        if !self.startup.is_chosen
            && let Some(known) = &remembered
        {
            self.startup.take_remembered(known.startup_choice.clone());
        }
        if !self.has_chosen_pair
            && let (Some(model), Some(remembered)) = (&mut self.model, remembered)
            && model.set_active(&remembered.configuration, &remembered.platform).is_ok()
        {
            let (configuration, platform) = (model.active_configuration.clone(), model.active_platform.clone());
            self.apply_pair_to_solution(&configuration, &platform, context);
        }
        refresh_window_overlays(context);
        context.notify();
    }

    /// Returns the remembered pair for the solution at `path`.
    fn remembered_for(&self, path: &Path) -> Option<RememberedConfiguration> {
        self.remembered_pairs.iter().find(|pair| is_same_path(&pair.solution_path, path)).cloned()
    }

    /// Makes `configuration` and `platform` known to the language services, so that projects are evaluated again in the new pair and code coloring
    /// follows its symbols (BUILDCONFIG-021).
    fn apply_pair_to_solution(&self, configuration: &str, platform: &str, context: &mut Context<'_, Self>) {
        if self.solution.read(context).session().is_some() {
            self.solution.update(context, |service, solution_context| service.set_configuration_pair(configuration, platform, solution_context));
        }
    }

    /// Follows the open solution: builds the model when a solution opens, and keeps the projects' usability in step with what loaded.
    fn follow_solution(&mut self, context: &mut Context<'_, Self>) {
        let session_info = self.solution.read(context).session().map(|session| {
            let solution = session.solution().clone();
            let paths = solution.project_paths();
            let startable: Vec<bool> = paths.iter().map(|project| can_be_started(session, project)).collect();
            let states: Vec<(PathBuf, bool)> = paths
                .into_iter()
                .map(|project| {
                    let can_be_used = is_usable(session, &project);
                    (project, can_be_used)
                })
                .collect();
            (solution.path().to_path_buf(), solution, states, startable)
        });
        let Some((path, solution, states, startable)) = session_info else {
            self.forget_solution(context);
            return;
        };
        if self.model.as_ref().is_some_and(|model| model.solution_path == path) {
            let startup_before = self.single_startup_project().map(|project| project.path.clone());
            let is_usability_changed = self.update_project_usability(&states);
            let are_candidates_changed = self.update_startup_candidates(&solution, &startable);
            let is_startup_replaced = self.replace_unloaded_startup_project(startup_before.as_deref(), context);
            self.read_added_projects(states.into_iter().map(|(project, _)| project), context);
            if is_usability_changed || are_candidates_changed || is_startup_replaced {
                refresh_window_overlays(context);
                context.notify();
            }
            return;
        }
        self.close_startup_page(context);
        let names = project_names(solution.entries());
        let usable: HashMap<PathBuf, bool> = states.into_iter().collect();
        let known = self.remembered_for(&path);
        self.startup_candidates = startup_candidates_of(&solution, &names, &startable);
        self.chosen_startup_project = known.as_ref().and_then(|remembered| remembered.startup_project.clone());
        self.has_chosen_startup_project = false;
        self.startup = StartupState::default();
        self.startup.take_remembered(known.as_ref().map_or_default(|remembered| remembered.startup_choice.clone()));
        let pair = known.map(|pair| (pair.configuration, pair.platform));
        let remembered = pair.as_ref().map(|(configuration, platform)| (configuration.as_str(), platform.as_str()));
        let model = ConfigurationModel::from_solution(&solution, &names, &HashMap::new(), &usable, remembered);
        let (configuration, platform) = (model.active_configuration.clone(), model.active_platform.clone());
        let project_paths: Vec<PathBuf> = model.projects.iter().map(|project| project.path.clone()).collect();
        self.model = Some(model);
        let startup = self.chosen_startup_project.clone();
        self.replace_unloaded_startup_project(startup.as_deref(), context);
        self.has_chosen_pair = false;
        self.open_list = None;
        self.projects_being_read = HashSet::new();
        self.spawn_project_configuration_reads(project_paths, context);
        self.apply_pair_to_solution(&configuration, &platform, context);
        refresh_window_overlays(context);
        context.notify();
    }

    /// Makes the first project that is still loaded, in the order of the tree, the startup project when the user has unloaded the one at `startup`, which was
    /// it until now (SECTX-049). Returns whether that changed anything. When none is loaded, there is no startup project. The lists of the configuration and
    /// the platform close when no project is left for them.
    fn replace_unloaded_startup_project(&mut self, startup: Option<&Path>, context: &mut Context<'_, Self>) -> bool {
        let service = self.solution.read(context);
        let Some(session) = service.session() else { return false };
        let paths = session.solution().project_paths();
        let had_only_unloaded = self.has_only_unloaded_projects;
        self.has_only_unloaded_projects = !paths.is_empty() && paths.iter().all(|project| session.is_unloaded(project));
        if self.has_only_unloaded_projects && matches!(self.open_list, Some(ToolbarListKind::Configuration | ToolbarListKind::Platform)) {
            self.open_list = None;
        }
        let is_changed = had_only_unloaded != self.has_only_unloaded_projects;
        if startup.is_none_or(|project| !session.is_unloaded(project)) {
            return is_changed;
        }
        let is_loaded = |project: &&Path| session.project_state(project).is_some_and(|state| !state.is_not_loaded());
        let tree = service.tree();
        let shown = tree.as_ref().and_then(|shown| shown.projects_in_order().find(is_loaded).map(Path::to_path_buf));
        match shown.or_else(|| paths.iter().map(AsRef::<Path>::as_ref).find(is_loaded).map(Path::to_path_buf)) {
            Some(project) => self.keep_startup_project(project),
            None => self.chosen_startup_project = None,
        }
        true
    }

    /// Takes in what something else changed in the solution file or in files that projects are made from (OUTSIDE-070, OUTSIDE-073).
    fn follow_change(&mut self, event: &SolutionEvent, context: &mut Context<'_, Self>) {
        match event {
            SolutionEvent::SolutionFileChanged => {
                let Some(model) = &self.model else { return };
                let known: HashSet<&Path> = model.projects.iter().map(|project| project.path.as_path()).collect();
                let paths = self.solution.read(context).session().map_or_else(Vec::new, |session| session.solution().project_paths());
                let added: Vec<PathBuf> = paths.into_iter().filter(|path| !known.contains(path.as_path())).collect();
                self.rebuild_model(HashMap::new(), context);
                self.read_configurations_again(added, context);
            }
            SolutionEvent::ProjectsReadAgain { projects } => self.read_configurations_again(projects.clone(), context),
            SolutionEvent::ProjectAdded { .. } => {}
        }
    }

    /// Reads the configurations of the projects at `paths` in the background, and takes in what is new then.
    fn read_configurations_again(&self, paths: Vec<PathBuf>, context: &mut Context<'_, Self>) {
        let Some(solution_path) = self.model.as_ref().map(|model| model.solution_path.clone()).filter(|_| !paths.is_empty()) else { return };
        let read = context.background_spawn(async move { read_projects(paths) });
        let reading = context.spawn(async move |service, task_context| {
            let (own, destinations) = read.await;
            if service.update(task_context, |this, update| this.take_configurations_read_again(&solution_path, own, destinations, update)).is_err() {
                tracing::debug!("the configurations of a changed project arrived after the configuration service was gone");
            }
        });
        reading.detach();
    }

    /// Takes in the configurations `own` of projects of the solution at `solution_path` that something else has changed, with where their paths led when they
    /// were read.
    fn take_configurations_read_again(
        &mut self,
        solution_path: &Path,
        own: HashMap<PathBuf, ProjectConfigurations>,
        destinations: HashMap<PathBuf, PathDestination>,
        context: &mut Context<'_, Self>,
    ) {
        let Some(model) = self.model.as_ref().filter(|model| model.solution_path == solution_path) else { return };
        let is_new = own.iter().any(|(path, read)| model.project(path).is_some_and(|project| project.own != *read));
        self.project_destinations.extend(destinations);
        if is_new {
            self.rebuild_model(own, context);
        }
    }

    /// Makes the model anew from the solution file as it is now and from the projects' own configurations, of which those in `read` were just read. The active
    /// pair and the startup project stay as long as the solution has them (OUTSIDE-073). When something is not saved yet, the model stays as it is.
    fn rebuild_model(&mut self, read: HashMap<PathBuf, ProjectConfigurations>, context: &mut Context<'_, Self>) {
        let Some(model) = self.model.as_ref().filter(|model| !model.has_unsaved_changes()) else { return };
        let Some(session) = self.solution.read(context).session().filter(|session| session.solution().path() == model.solution_path) else { return };
        let solution = session.solution();
        let names = project_names(solution.entries());
        let paths = solution.project_paths();
        let startable: Vec<bool> = paths.iter().map(|project| can_be_started(session, project)).collect();
        let usable = paths.into_iter().map(|project| (is_usable(session, &project), project)).map(|(can_be_used, project)| (project, can_be_used)).collect();
        let mut own: HashMap<PathBuf, ProjectConfigurations> = model.projects.iter().map(|project| (project.path.clone(), project.own.clone())).collect();
        own.extend(read);
        let rebuilt = ConfigurationModel::from_solution(solution, &names, &own, &usable, Some((&model.active_configuration, &model.active_platform)));
        let candidates = startup_candidates_of(solution, &names, &startable);
        let (configuration, platform) = (rebuilt.active_configuration.clone(), rebuilt.active_platform.clone());
        self.model = Some(rebuilt);
        self.replace_startup_candidates(candidates);
        // A list that is open can show what is not there any more.
        self.open_list = None;
        self.apply_pair_to_solution(&configuration, &platform, context);
        refresh_window_overlays(context);
        context.notify();
    }

    /// Forgets everything about the solution that was closed.
    fn forget_solution(&mut self, context: &mut Context<'_, Self>) {
        if self.model.take().is_none() && self.manager.is_none() {
            return;
        }
        self.has_chosen_pair = false;
        self.startup_candidates = Vec::new();
        self.chosen_startup_project = None;
        self.has_chosen_startup_project = false;
        self.has_only_unloaded_projects = false;
        self.startup = StartupState::default();
        self.open_list = None;
        self.manager = None;
        self.new_configuration = None;
        self.new_platform = None;
        self.edit = None;
        self.startup_page = None;
        self.project_destinations = HashMap::new();
        self.project_configurations_task = None;
        self.projects_being_read = HashSet::new();
        self.close_all_dialogs(context);
        refresh_window_overlays(context);
        context.notify();
    }

    /// Closes the windows of all open dialogs.
    fn close_all_dialogs(&mut self, context: &mut Context<'_, Self>) {
        let handles = mem::take(&mut self.dialogs);
        for dialog in [handles.manager, handles.new_configuration, handles.new_platform, handles.edit, handles.startup_page].into_iter().flatten() {
            dialog.close(context);
        }
    }

    /// Closes the page "Configure Startup Projects", which was about the solution before (REFS-066).
    fn close_startup_page(&mut self, context: &mut Context<'_, Self>) {
        self.startup_page = None;
        if let Some(dialog) = self.dialogs.startup_page.take() {
            dialog.close(context);
        }
    }

    /// Closes the list of a box or of the startup item when a build starts, since they are disabled while one runs (BUILD-031, STARTBAR-006).
    fn follow_build(&mut self, context: &mut Context<'_, Self>) {
        let is_of_disabled_control = matches!(self.open_list, Some(ToolbarListKind::Configuration | ToolbarListKind::Platform | ToolbarListKind::StartupItem));
        if self.build.read(context).is_running() && is_of_disabled_control {
            self.open_list = None;
        }
        refresh_window_overlays(context);
        context.notify();
    }

    /// Updates whether each project can be changed from the load states, and returns whether that changed anything.
    fn update_project_usability(&mut self, states: &[(PathBuf, bool)]) -> bool {
        let Some(model) = &mut self.model else { return false };
        let mut changed = false;
        for (path, is_usable) in states {
            if let Some(project) = model.projects.iter_mut().find(|project| project.path == *path)
                && project.is_usable != *is_usable
            {
                project.is_usable = *is_usable;
                changed = true;
            }
        }
        changed
    }

    /// Brings the startup item's projects up to date with `startable`, which says of each project of `solution`, in the order of the solution file, whether
    /// it can be started now, and returns whether that changed anything. The startup project stays when projects came or went, also one that nobody chose
    /// (NEWPROJ-050, OUTSIDE-073).
    fn update_startup_candidates(&mut self, solution: &SolutionFile, startable: &[bool]) -> bool {
        if !self.startup_candidates.iter().map(|candidate| &candidate.path).eq(&solution.project_paths()) {
            self.replace_startup_candidates(startup_candidates_of(solution, &project_names(solution.entries()), startable));
            return true;
        }
        let mut changed = false;
        for (candidate, can_be_started) in self.startup_candidates.iter_mut().zip(startable) {
            if candidate.can_be_started != *can_be_started {
                candidate.can_be_started = *can_be_started;
                changed = true;
            }
        }
        changed
    }

    /// Puts `candidates` in the place of the projects of the startup item. A project that nobody chose stays the startup project, and a chosen one that is gone
    /// is it again when it comes back, unless another one was chosen (OUTSIDE-073).
    fn replace_startup_candidates(&mut self, candidates: Vec<StartupCandidate>) {
        if self.chosen_startup_project.is_none() {
            self.chosen_startup_project = startup_project(None, &self.startup_candidates).map(|project| project.path.clone());
        }
        self.startup_candidates = candidates;
        if let Some(page) = &mut self.startup_page {
            page.take_projects(&self.startup_candidates);
        }
    }

    /// Reads the configurations and platforms of the projects at `paths` in the background, finds out there where the paths lead, and updates the model when
    /// they arrive. Until then nobody knows where the paths lead.
    fn spawn_project_configuration_reads(&mut self, paths: Vec<PathBuf>, context: &mut Context<'_, Self>) {
        self.project_destinations = HashMap::new();
        if paths.is_empty() {
            return;
        }
        let read = context.background_spawn(async move { read_projects(paths) });
        let task = context.spawn(async move |service, task_context| {
            let (own, destinations) = read.await;
            if service.update(task_context, |this, update_context| this.take_project_configurations(&own, destinations, update_context)).is_err() {
                tracing::debug!("the projects' configurations arrived after the configuration service was gone");
            }
        });
        self.project_configurations_task = Some(task);
    }

    /// Updates the projects' own configurations when their files were read, and keeps where their paths led then.
    fn take_project_configurations(
        &mut self,
        own: &HashMap<PathBuf, ProjectConfigurations>,
        destinations: HashMap<PathBuf, PathDestination>,
        context: &mut Context<'_, Self>,
    ) {
        self.project_configurations_task = None;
        let Some(model) = &mut self.model else { return };
        // A project that was added meanwhile may have arrived first.
        self.project_destinations.extend(destinations);
        model.apply_project_configurations(own);
        refresh_window_overlays(context);
        context.notify();
    }

    /// Reads those of `projects`, the projects of the open solution, that the model does not have, and takes them into it then (NEWPROJ-067).
    fn read_added_projects(&mut self, projects: impl Iterator<Item = PathBuf>, context: &mut Context<'_, Self>) {
        let Some(model) = &self.model else { return };
        let known: HashSet<&Path> = model.projects.iter().map(|project| project.path.as_path()).collect();
        let added: Vec<PathBuf> = projects.filter(|path| !known.contains(path.as_path()) && !self.projects_being_read.contains(path)).collect();
        if added.is_empty() {
            return;
        }
        let solution_path = model.solution_path.clone();
        self.projects_being_read.extend(added.iter().cloned());
        let read = context.background_spawn(async move { read_projects(added) });
        context
            .spawn(async move |service, task_context| {
                let (own, destinations) = read.await;
                if service.update(task_context, |this, update| this.take_added_projects(&solution_path, &own, destinations, update)).is_err() {
                    tracing::debug!("the configurations of an added project arrived after the configuration service was gone");
                }
            })
            .detach();
    }

    /// Takes the projects of `own` into the model, if the solution at `solution_path` is still open, with where their paths led when they were read.
    fn take_added_projects(
        &mut self,
        solution_path: &Path,
        own: &HashMap<PathBuf, ProjectConfigurations>,
        destinations: HashMap<PathBuf, PathDestination>,
        context: &mut Context<'_, Self>,
    ) {
        let solution = self.solution.read(context).session().map(|session| session.solution().clone());
        let Some((model, solution)) = self.model.as_mut().zip(solution).filter(|(model, _)| model.solution_path == solution_path) else { return };
        model.add_projects(&solution, &project_names(solution.entries()), own);
        self.project_destinations.extend(destinations);
        self.projects_being_read.retain(|path| !own.contains_key(path));
        // Whether they could be loaded may be known by now.
        self.follow_solution(context);
        refresh_window_overlays(context);
        context.notify();
    }

    /// Returns whether the solution is open, no build runs and no program is being debugged, which lets the configuration boxes, the startup item and
    /// the commands that start it be used (STARTBAR-006, DEBUGRUN-012).
    pub(crate) fn can_use_debug_toolbar(&self, app: &App) -> bool {
        self.can_open_start_lists(app) && !DebugService::phase(app).is_session()
    }

    /// Returns whether the solution is open and no build runs, which lets the lists of Start and of the linked browsers open, also during a debugging
    /// session (STARTBAR-021, STARTBAR-031, DEBUGRUN-012).
    fn can_open_start_lists(&self, app: &App) -> bool {
        self.model.is_some() && !self.build.read(app).is_running()
    }

    /// Returns a message why a change cannot be made now, if the solution is not open, a build runs or a program is being debugged.
    fn check_may_change(&self, app: &App) -> Result<(), String> {
        if self.model.is_none() {
            return Err("There is no open solution.".to_owned());
        }
        if self.build.read(app).is_running() {
            return Err("A build is running, so the configuration cannot be changed until it has ended.".to_owned());
        }
        if DebugService::phase(app).is_session() {
            return Err("A program is being debugged, so the configuration cannot be changed until the debugging session has ended.".to_owned());
        }
        Ok(())
    }

    /// Returns whether the solution has a web project, which decides whether Start's list shows the browser and script rows (STARTBAR-021).
    pub(crate) fn has_web_project(&self, app: &App) -> bool {
        let Some(session) = self.solution.read(app).session().cloned() else { return false };
        session
            .solution()
            .project_paths()
            .into_iter()
            .any(|path| matches!(session.project_state(&path), Some(ProjectState::Loaded(project)) if project.is_web_project))
    }

    /// Changes the model with `change` on behalf of whoever runs the command now, and follows the active pair when that changed it. An agent's change is
    /// tried on a copy first: when it would change a solution or project file that the agent may not change, it is refused as a whole and the model stays
    /// as it was (BUILDCONFIG-065), and so when another pair would be active and the agent may not load solutions (BUILDCONFIG-062). Every command that changes
    /// what a file holds comes here.
    ///
    /// # Errors
    ///
    /// Returns why nothing changed: no solution is open, `change` failed, or a file or the active pair is not the agent's to change.
    fn change_model(&mut self, context: &mut Context<'_, Self>, change: impl FnOnce(&mut ConfigurationModel) -> Result<(), String>) -> Result<(), String> {
        let access = FileAccess::now(context);
        let is_for_an_agent = matches!(CommandDispatcher::origin(context), CommandOrigin::Agent(_));
        let model = self.model.as_mut().ok_or_else(|| "There is no open solution.".to_owned())?;
        let before = (model.active_configuration.clone(), model.active_platform.clone());
        if access.is_unrestricted() && !is_for_an_agent {
            change(model)?;
        } else {
            let mut changed = model.clone();
            change(&mut changed)?;
            check_change(&access, &self.project_destinations, model, &changed)?;
            check_pair_change(model, &changed, context)?;
            *model = changed;
        }
        let after = (model.active_configuration.clone(), model.active_platform.clone());
        if before != after {
            self.after_pair_changed(&after.0, &after.1, context);
        }
        Ok(())
    }

    /// Returns whether `change` would make another configuration or platform active, after which the solution is loaded again (BUILDCONFIG-062). A change that
    /// fails makes none active: the command that tries it says why it fails.
    fn changes_active_pair(&self, change: impl FnOnce(&mut ConfigurationModel) -> Result<(), String>) -> bool {
        self.model.as_ref().is_some_and(|model| {
            let mut changed = model.clone();
            change(&mut changed).is_ok() && is_other_pair(model, &changed)
        })
    }

    /// Chooses the solution configuration `name` (BUILDCONFIG-060).
    fn choose_configuration(&mut self, name: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.check_may_change(context)?;
        let model = self.model.as_mut().ok_or_else(|| "There is no open solution.".to_owned())?;
        let before = (model.active_configuration.clone(), model.active_platform.clone());
        let active_platform = model.active_platform.clone();
        model.set_active(name, &active_platform)?;
        let after = (model.active_configuration.clone(), model.active_platform.clone());
        if before != after {
            self.after_pair_changed(&after.0, &after.1, context);
        }
        Ok(())
    }

    /// Chooses the solution platform `name` (BUILDCONFIG-060).
    fn choose_platform(&mut self, name: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.check_may_change(context)?;
        let model = self.model.as_mut().ok_or_else(|| "There is no open solution.".to_owned())?;
        let before = (model.active_configuration.clone(), model.active_platform.clone());
        let active_configuration = model.active_configuration.clone();
        model.set_active(&active_configuration, name)?;
        let after = (model.active_configuration.clone(), model.active_platform.clone());
        if before != after {
            self.after_pair_changed(&after.0, &after.1, context);
        }
        Ok(())
    }

    /// Remembers the new pair, tells the language services and redraws (BUILDCONFIG-021, BUILDCONFIG-022).
    fn after_pair_changed(&mut self, configuration: &str, platform: &str, context: &mut Context<'_, Self>) {
        self.has_chosen_pair = true;
        if let Some(path) = self.model.as_ref().map(|model| model.solution_path.clone()) {
            self.remember_pair(&path, configuration, platform);
            self.apply_pair_to_solution(configuration, platform, context);
        }
        self.open_list = None;
        refresh_window_overlays(context);
    }

    /// Keeps the pair in memory and sends it to the background writer. What is remembered of what is started stays.
    fn remember_pair(&mut self, solution_path: &Path, configuration: &str, platform: &str) {
        self.remember(solution_path, configuration, platform, RememberedPart::Pair);
    }

    /// Keeps the pair of the solution at `solution_path` in memory, with `part`, which was chosen just now, and with what is remembered
    /// otherwise, and sends it to the background writer (BUILDCONFIG-022, STARTBAR-013, REFS-058).
    fn remember(&mut self, solution_path: &Path, configuration: &str, platform: &str, part: RememberedPart) {
        let (mut startup_project, mut startup_choice) =
            self.remembered_for(solution_path).map_or_default(|known| (known.startup_project, known.startup_choice));
        match part.clone() {
            RememberedPart::Pair => {}
            RememberedPart::Project(project) => startup_project = Some(project),
            RememberedPart::Choice(choice) => startup_choice = choice,
        }
        let remembered = RememberedConfiguration {
            solution_path: solution_path.to_path_buf(),
            configuration: configuration.to_owned(),
            platform: platform.to_owned(),
            startup_project,
            startup_choice,
        };
        self.remembered_pairs.retain(|known| !is_same_path(&known.solution_path, solution_path));
        self.remembered_pairs.insert(0, remembered);
        let Some(writer) = &self.remembered_writer else { return };
        let write =
            RememberedWrite { solution_path: solution_path.to_path_buf(), configuration: configuration.to_owned(), platform: platform.to_owned(), part };
        if writer.try_send(write).is_err() {
            tracing::warn!("what was chosen for the solution could not be sent to be remembered");
        }
    }

    /// Returns the startup project, which is started unless a launch profile is ([`Self::chosen_profile`]): the project of the item selected last when that is
    /// the choice, otherwise the chosen one while the solution has it, otherwise the first project that can be started (STARTBAR-014, REFS-058).
    pub(crate) fn startup_project(&self) -> Option<&StartupCandidate> {
        let selected = self.startup.followed_project().filter(|path| self.candidate_at(path).is_some());
        startup_project(selected.or(self.chosen_startup_project.as_deref()), &self.startup_candidates)
    }

    /// Returns the project of "Single startup project:", whichever choice is on (REFS-041).
    pub(crate) fn single_startup_project(&self) -> Option<&StartupCandidate> {
        startup_project(self.chosen_startup_project.as_deref(), &self.startup_candidates)
    }

    /// Makes `choice` what is started, and remembers it for the solution (REFS-058). The list of the startup item closes.
    pub(crate) fn choose(&mut self, choice: StartupChoice) {
        if self.open_list == Some(ToolbarListKind::StartupItem) {
            self.open_list = None;
        }
        if !self.startup.choose(choice.clone()) {
            return;
        }
        let Some(model) = &self.model else { return };
        let (solution_path, configuration, platform) = (model.solution_path.clone(), model.active_configuration.clone(), model.active_platform.clone());
        self.remember(&solution_path, &configuration, &platform, RememberedPart::Choice(choice));
    }

    /// Draws the toolbar anew and tells the observers, because what is started may have changed.
    pub(crate) fn show_startup_change(context: &mut Context<'_, Self>) {
        refresh_window_overlays(context);
        context.notify();
    }

    /// Follows what happened to a launch profile: one that was made for the choice is chosen, and the chosen one stays it under its new name (REFS-058).
    fn follow_profile(&mut self, event: &LaunchProfileEvent, context: &mut Context<'_, Self>) {
        match event {
            LaunchProfileEvent::Created { number, key } if self.startup.awaited == Some(*number) => self.choose(StartupChoice::Profile(key.clone())),
            LaunchProfileEvent::Created { .. } => {}
            LaunchProfileEvent::Moved { from, to } => {
                if self.startup.choice == StartupChoice::Profile(from.clone()) {
                    self.choose(StartupChoice::Profile(to.clone()));
                } else if self.startup.last_profile.as_ref() == Some(from) {
                    self.startup.last_profile = Some(to.clone());
                }
            }
            LaunchProfileEvent::Ended { number, reason } => self.follow_written_page(*number, reason.as_deref(), context),
        }
        Self::show_startup_change(context);
    }

    /// Notes the project of the item that was selected in the tree of the solution. Using a document leaves it as it is (REFS-058).
    fn follow_selected_project(&mut self, context: &mut Context<'_, Self>) {
        let Some(project) = ProjectUsedLast::of_selected_item(context).map(Path::to_path_buf) else { return };
        self.startup.selected_project = Some(project);
        if self.startup.choice == StartupChoice::CurrentSelection {
            Self::show_startup_change(context);
        }
    }

    /// Returns what the tree of the solution shows in bold (REFS-030, REFS-045).
    fn startup_mark(&self, app: &App) -> StartupMark {
        if self.model.is_none() {
            StartupMark::Nothing
        } else if self.chosen_profile(app).is_some() {
            StartupMark::Solution
        } else {
            self.startup_project().map_or(StartupMark::Nothing, |project| StartupMark::Project(project.path.clone()))
        }
    }

    /// Returns what the startup item shows: the name of the chosen launch profile or of the startup project, that there is none, or nothing without a solution
    /// (STARTBAR-044).
    fn startup_item_text(&self, app: &App) -> Option<SharedString> {
        self.model.as_ref()?;
        if let Some(profile) = self.chosen_profile(app) {
            return Some(profile.key.name.clone().into());
        }
        Some(self.startup_project().map_or_else(|| NO_STARTUP_ITEM.into(), |project| project.name.clone().into()))
    }

    /// Chooses the project at `path` as the single startup project and remembers it for the solution (STARTBAR-013, STARTBAR-014, STARTBAR-044).
    fn choose_startup_project(&mut self, path: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        if self.model.is_none() {
            return Err("There is no open solution.".to_owned());
        }
        if self.build.read(context).is_running() {
            return Err("A build is running, so the startup item cannot be changed until it has ended.".to_owned());
        }
        let Some(chosen) = self.startup_candidates.iter().find(|candidate| is_same_path(&candidate.path, Path::new(path))) else {
            return Err(format!("The open solution has no project at {path}."));
        };
        let project = chosen.path.clone();
        if self.solution.read(context).session().is_some_and(|session| session.is_unloaded(&project)) {
            return Err(unloaded_text(&project, "the startup project"));
        }
        self.keep_startup_project(project);
        self.choose(StartupChoice::Single);
        Self::show_startup_change(context);
        Ok(())
    }

    /// Makes `project` the single startup project and remembers it for the solution. Whether it is started is up to the choice (REFS-058).
    pub(crate) fn keep_startup_project(&mut self, project: PathBuf) {
        let Some(model) = &self.model else { return };
        let (solution_path, configuration, platform) = (model.solution_path.clone(), model.active_configuration.clone(), model.active_platform.clone());
        self.remember(&solution_path, &configuration, &platform, RememberedPart::Project(project.clone()));
        self.chosen_startup_project = Some(project);
        self.has_chosen_startup_project = true;
    }

    /// Opens the startup item's list, or closes it when it is open (STARTBAR-013).
    fn toggle_startup_item_list(&mut self, app: &App) -> Result<(), String> {
        if self.open_list == Some(ToolbarListKind::StartupItem) {
            self.open_list = None;
        } else {
            if !self.can_use_debug_toolbar(app) {
                return Err("There is no open solution, a build is running, or a program is being debugged.".to_owned());
            }
            let has_project = self.startup_candidates.iter().any(|candidate| candidate.can_be_started);
            if !has_project && self.profiles.read(app).choosable().next().is_none() {
                return Err("No project of the open solution can be started.".to_owned());
            }
            self.open_list = Some(ToolbarListKind::StartupItem);
        }
        Ok(())
    }

    /// Returns the state `debug.startup-items` with the part `part` of its items (STARTBAR-044).
    fn startup_items_state(&self, part: StatePart, app: &App) -> Value {
        let startup = self.startup_project().filter(|_| self.chosen_profile(app).is_none());
        let items = startup_items(&self.startup_candidates);
        let listed = part.read_items(items.iter().skip(part.start()).map(|item| {
            json!({
                "project": item.path.to_string_lossy(),
                "name": item.name,
                "label": item.label,
                "isChosen": startup.is_some_and(|project| project.path == item.path),
            })
        }));
        json!({
            "startupProject": startup.map(|project| project.path.to_string_lossy()),
            "isListOpen": self.open_list == Some(ToolbarListKind::StartupItem),
            "itemCount": items.len(),
            "firstItem": part.start(),
            "items": listed,
        })
    }

    /// Returns the rows of the startup item's list: the launch profiles, a separator and the projects, with the check mark at what is started (STARTBAR-011).
    fn startup_item_rows(&self, app: &App) -> Vec<ToolbarListRow> {
        let chosen = self.chosen_profile(app).map(|profile| &profile.key);
        let startup = self.startup_project().filter(|_| chosen.is_none());
        let row_of_profile = |profile: &LaunchProfile| ToolbarListRow {
            label: profile.key.name.clone().into(),
            icon: None,
            shortcut: None,
            is_checked: chosen == Some(&profile.key),
            is_separator: false,
            is_enabled: true,
            is_implemented: true,
            has_submenu_arrow: false,
            command: SELECT_LAUNCH_PROFILE,
            arguments: CommandArguments::default()
                .with(PROFILE_ARGUMENT, profile.key.name.as_str())
                .with(SHARED_ARGUMENT, if profile.key.is_shared { "true" } else { "false" }),
        };
        let mut rows: Vec<ToolbarListRow> = self.profiles.read(app).choosable().map(row_of_profile).collect();
        let items = startup_items(&self.startup_candidates);
        if !rows.is_empty() && !items.is_empty() {
            rows.push(separator_row(SELECT_STARTUP_ITEM));
        }
        let projects = items.into_iter().map(|item| ToolbarListRow {
            label: item.label.clone().into(),
            icon: None,
            shortcut: None,
            is_checked: startup.is_some_and(|project| project.path == item.path),
            is_separator: false,
            is_enabled: true,
            is_implemented: true,
            has_submenu_arrow: false,
            command: SELECT_STARTUP_ITEM,
            arguments: CommandArguments::default().with(STARTUP_PROJECT_ARGUMENT, item.path.to_string_lossy()),
        });
        rows.extend(projects);
        rows
    }

    /// Returns the names of the solution's configurations, with the last two rows.
    pub(crate) fn configuration_choices(&self) -> Vec<String> {
        let Some(model) = &self.model else { return Vec::new() };
        model.configurations.iter().cloned().chain([NEW_ROW.to_owned(), EDIT_ROW.to_owned()]).collect()
    }

    /// Returns the names of the solution's platforms, with the last two rows.
    pub(crate) fn platform_choices(&self) -> Vec<String> {
        let Some(model) = &self.model else { return Vec::new() };
        model.platforms.iter().cloned().chain([NEW_ROW.to_owned(), EDIT_ROW.to_owned()]).collect()
    }

    /// Returns the list of a project's configuration box.
    pub(crate) fn project_configuration_choices(&self, path: &Path) -> Vec<String> {
        self.model
            .as_ref()
            .and_then(|model| model.project(path))
            .map_or_else(Vec::new, |project| project.own.configurations().iter().cloned().chain([NEW_ROW.to_owned(), EDIT_ROW.to_owned()]).collect())
    }

    /// Returns the list of a project's platform box.
    pub(crate) fn project_platform_choices(&self, path: &Path) -> Vec<String> {
        self.model
            .as_ref()
            .and_then(|model| model.project(path))
            .map_or_else(Vec::new, |project| project.own.platforms().iter().cloned().chain([NEW_ROW.to_owned(), EDIT_ROW.to_owned()]).collect())
    }

    /// Returns the state `build.configurations` (BUILDCONFIG-060).
    pub(crate) fn configurations_state(&self, app: &App) -> Value {
        let is_evaluating =
            self.solution.read(app).session().is_some() && (self.solution.read(app).is_loading() || self.solution.read(app).is_reading_projects());
        match &self.model {
            Some(model) => json!({
                "configurations": model.configurations,
                "platforms": model.platforms,
                "activeConfiguration": model.active_configuration,
                "activePlatform": model.active_platform,
                "isEvaluating": is_evaluating,
                "configurationListOpen": self.open_list == Some(ToolbarListKind::Configuration),
                "platformListOpen": self.open_list == Some(ToolbarListKind::Platform),
                "hasUnsavedChanges": model.has_unsaved_changes(),
            }),
            None => json!({
                "configurations": [],
                "platforms": [],
                "activeConfiguration": null,
                "activePlatform": null,
                "isEvaluating": false,
                "configurationListOpen": false,
                "platformListOpen": false,
                "hasUnsavedChanges": false,
            }),
        }
    }

    /// Returns the state `build.configuration-manager` with the part `part` of its rows (BUILDCONFIG-061).
    pub(crate) fn manager_state(&self, part: StatePart, app: &App) -> Value {
        let Some(model) = &self.model else {
            return json!({
                "isOpen": false,
                "rows": [], "rowCount": 0, "firstRow": part.start(),
                "activeConfiguration": null, "activePlatform": null,
                "solutionConfigurationChoices": [], "solutionPlatformChoices": [],
                "selectedProject": null, "openDialog": null, "newConfiguration": null, "newPlatform": null, "edit": null, "managerList": null,
                "sortColumn": null, "sortDirection": null, "columnWidths": self.manager_column_widths(app).map(LogicalPixels::get),
            });
        };
        let order = self.manager_project_order();
        let projects = order.iter().skip(part.start()).take(part.count()).filter_map(|path| model.project(path));
        let rows = part.read_items(projects.map(|project| {
            let selection = model.selection_for(&project.path);
            json!({
                "path": project.path.to_string_lossy(),
                "name": project.name,
                "configuration": selection.configuration,
                "platform": selection.platform,
                "isBuilt": selection.is_built,
                "deploy": false,
                "isDeployable": false,
                "isUsable": project.is_usable,
                "configurations": project.own.configurations(),
                "platforms": project.own.platforms(),
            })
        }));
        let sort = self.manager.as_ref().and_then(|manager| manager.sort);
        json!({
            "isOpen": self.manager.is_some(),
            "rows": rows,
            "rowCount": model.projects.len(),
            "firstRow": part.start(),
            "activeConfiguration": model.active_configuration,
            "activePlatform": model.active_platform,
            "solutionConfigurationChoices": self.configuration_choices(),
            "solutionPlatformChoices": self.platform_choices(),
            "selectedProject": self.manager.as_ref().and_then(|manager| manager.selected_project.as_ref().map(|path| path.to_string_lossy().into_owned())),
            "openDialog": if self.new_configuration.is_some() { json!("newConfiguration") }
                else if self.new_platform.is_some() { json!("newPlatform") }
                else if self.edit.is_some() { json!("edit") } else { Value::Null },
            "newConfiguration": self.new_configuration.as_ref().map(|state| self.new_configuration_state(state)),
            "newPlatform": self.new_platform.as_ref().map(|state| self.new_platform_state(state)),
            "edit": self.edit.as_ref().map(|state| self.edit_state(state)),
            "managerList": self.manager.as_ref().and_then(|manager| manager.open_list.as_ref()).map(manager_open_list_json),
            "sortColumn": sort.map(|sorting| sorting.column),
            "sortDirection": sort.map(|sorting| sorting.direction.name()),
            "columnWidths": self.manager_column_widths(app).map(LogicalPixels::get),
        })
    }

    /// Returns the project paths of the Configuration Manager's grid rows, top to bottom: sorted as the user chose, otherwise in alphabetical order
    /// (BUILDCONFIG-031).
    pub(crate) fn manager_project_order(&self) -> Vec<PathBuf> {
        let Some(model) = &self.model else { return Vec::new() };
        let sort = self.manager.as_ref().and_then(|manager| manager.sort);
        let Some(sort) = sort else { return model.projects.iter().map(|project| project.path.clone()).collect() };
        let keyed: Vec<(String, PathBuf)> = model
            .projects
            .iter()
            .map(|project| {
                let selection = model.selection_for(&project.path);
                let key = match sort.column {
                    COLUMN_PROJECT => project.name.to_lowercase(),
                    COLUMN_CONFIGURATION => selection.configuration.to_lowercase(),
                    COLUMN_PLATFORM => selection.platform.to_lowercase(),
                    COLUMN_BUILD => u8::from(selection.is_built).to_string(),
                    _ => "0".to_owned(),
                };
                (key, project.path.clone())
            })
            .collect();
        let mut rows: Vec<(&str, PathBuf)> = keyed.iter().map(|(key, path)| (key.as_str(), path.clone())).collect();
        sort.direction.sort_by_key(&mut rows, |(key, _)| SortValue::Text(key));
        rows.into_iter().map(|(_, path)| path).collect()
    }

    /// Returns the path of the project in the Configuration Manager's row `index`, when it has one.
    pub(crate) fn manager_project_at(&self, index: usize) -> Option<PathBuf> {
        self.manager_project_order().get(index).cloned()
    }

    /// Returns the widths of the Configuration Manager's grid columns, in column order, with the defaults where the user dragged none (BUILDCONFIG-031).
    pub(crate) fn manager_column_widths(&self, app: &App) -> [LogicalPixels; 5] {
        let metrics = &ActiveTheme::of(app).metrics;
        let defaults = [
            metrics.configuration_grid_project_width,
            metrics.configuration_grid_configuration_width,
            metrics.configuration_grid_platform_width,
            metrics.configuration_grid_build_width,
            metrics.configuration_grid_deploy_width,
        ];
        let saved = self.manager.as_ref().map_or([None; 5], |manager| manager.widths);
        array::from_fn(|index| saved.get(index).and_then(|width| *width).unwrap_or_else(|| defaults.get(index).copied().unwrap_or(LogicalPixels::new(0.0))))
    }

    /// Returns the New Configuration dialog as state.
    pub(crate) fn new_configuration_state_for(&self, state: &NewConfigurationState) -> Value {
        self.new_configuration_state(state)
    }

    /// Returns the New Platform dialog as state.
    pub(crate) fn new_platform_state_for(&self, state: &NewPlatformState) -> Value {
        self.new_platform_state(state)
    }

    /// Returns the Edit dialog as state.
    pub(crate) fn edit_state_for(&self, state: &EditState) -> Value {
        self.edit_state(state)
    }

    /// Returns one New Configuration dialog as state.
    fn new_configuration_state(&self, state: &NewConfigurationState) -> Value {
        let (title, names, copy_choices) = match &state.target {
            None => {
                let names = self.model.as_ref().map_or_else(Vec::new, |model| model.configurations.clone());
                let choices = iter::once(COPY_EMPTY.to_owned()).chain(names.clone()).collect::<Vec<_>>();
                ("New Solution Configuration", names, choices)
            }
            Some(path) => {
                let names = self.model.as_ref().and_then(|model| model.project(path)).map_or_else(Vec::new, |project| project.own.configurations().to_vec());
                let choices = iter::once(COPY_EMPTY.to_owned()).chain(names.clone()).collect::<Vec<_>>();
                ("New Project Configuration", names, choices)
            }
        };
        let problem = ConfigurationModel::check_new_name(&state.name, &names).err();
        json!({
            "title": title,
            "target": state.target.as_ref().map(|path| path.to_string_lossy().into_owned()),
            "name": state.name,
            "copyFrom": state.copy_from,
            "copyChoices": copy_choices,
            "createInProjects": state.create_in_projects,
            "createLabel": if state.target.is_none() { "Create new project configurations" } else { "Create new solution configurations" },
            "nameMessage": problem.as_ref().and_then(NameProblem::message),
            "isOkEnabled": problem.is_none(),
        })
    }

    /// Returns one New Platform dialog as state.
    fn new_platform_state(&self, state: &NewPlatformState) -> Value {
        let (title, names, copy_choices, create_label) = match &state.target {
            None => {
                let names = self.model.as_ref().map_or_else(Vec::new, |model| model.platforms.clone());
                let choices = iter::once(COPY_EMPTY.to_owned()).chain(names.clone()).collect::<Vec<_>>();
                ("New Solution Platform", names, choices, "Create new project platforms")
            }
            Some(path) => {
                let names = self.model.as_ref().and_then(|model| model.project(path)).map_or_else(Vec::new, |project| project.own.platforms().to_vec());
                let choices = iter::once(COPY_EMPTY.to_owned()).chain(names.clone()).collect::<Vec<_>>();
                ("New Project Platform", names, choices, "Create new solution platforms")
            }
        };
        let problem = ConfigurationModel::check_new_name(&state.name, &names).err();
        let offered: Vec<String> =
            KNOWN_PLATFORMS.iter().filter(|known| !names.iter().any(|name| name.eq_ignore_ascii_case(known))).map(|known| (*known).to_owned()).collect();
        json!({
            "title": title,
            "target": state.target.as_ref().map(|path| path.to_string_lossy().into_owned()),
            "name": state.name,
            "nameChoices": offered,
            "copyFrom": state.copy_from,
            "copyChoices": copy_choices,
            "createInProjects": state.create_in_projects,
            "createLabel": create_label,
            "nameMessage": problem.as_ref().and_then(NameProblem::message),
            "isOkEnabled": problem.is_none(),
        })
    }

    /// Returns one Edit dialog as state.
    fn edit_state(&self, state: &EditState) -> Value {
        let names = self.edit_names(state);
        let is_solution = state.target.is_none();
        let title = match (is_solution, state.kind) {
            (true, EditKind::Configurations) => "Edit Solution Configurations",
            (true, EditKind::Platforms) => "Edit Solution Platforms",
            (false, EditKind::Configurations) => "Edit Project Configurations",
            (false, EditKind::Platforms) => "Edit Project Platforms",
        };
        let label = if state.kind == EditKind::Configurations { "Name:" } else { "Platforms:" };
        let rename_message = state.renaming.as_ref().and_then(|renaming| {
            let others: Vec<String> = names.iter().filter(|name| !name.eq_ignore_ascii_case(&renaming.original)).cloned().collect();
            ConfigurationModel::check_new_name(&renaming.text, &others).err().and_then(|problem| problem.message())
        });
        let can_remove = state.selected.is_some() && names.len() > 1 && state.renaming.is_none();
        json!({
            "title": title,
            "target": state.target.as_ref().map(|path| path.to_string_lossy().into_owned()),
            "kind": if state.kind == EditKind::Configurations { "configurations" } else { "platforms" },
            "label": label,
            "names": names,
            "selected": state.selected,
            "isRenaming": state.renaming.is_some(),
            "renameText": state.renaming.as_ref().map(|renaming| renaming.text.clone()),
            "renameOriginal": state.renaming.as_ref().map(|renaming| renaming.original.clone()),
            "renameMessage": rename_message,
            "isRenameValid": state.renaming.as_ref().is_some_and(|renaming| {
                let others: Vec<String> = names.iter().filter(|name| !name.eq_ignore_ascii_case(&renaming.original)).cloned().collect();
                ConfigurationModel::check_new_name(&renaming.text, &others).is_ok()
            }),
            "canRemove": can_remove,
            "canRename": state.selected.is_some() && state.renaming.is_none(),
            "removeFromProjects": state.remove_from_projects,
            "showRemoveFromProjects": is_solution,
            "removeFromProjectsLabel": if state.kind == EditKind::Configurations {
                "Remove deleted configurations from all projects where it is unused"
            } else {
                "Remove deleted platforms from all projects where it is unused"
            },
        })
    }

    /// Returns the names listed by an Edit dialog.
    pub(crate) fn edit_names(&self, state: &EditState) -> Vec<String> {
        let Some(model) = &self.model else { return Vec::new() };
        match (&state.target, state.kind) {
            (None, EditKind::Configurations) => model.configurations.clone(),
            (None, EditKind::Platforms) => model.platforms.clone(),
            (Some(path), EditKind::Configurations) => model.project(path).map_or_else(Vec::new, |project| project.own.configurations().to_vec()),
            (Some(path), EditKind::Platforms) => model.project(path).map_or_else(Vec::new, |project| project.own.platforms().to_vec()),
        }
    }

    /// Returns the open toolbar list's rows, for the overlay and its state.
    pub(crate) fn active_toolbar_list(&self, app: &App) -> Option<ActiveToolbarList> {
        let kind = self.open_list?;
        match kind {
            ToolbarListKind::Configuration => {
                let model = self.model.as_ref()?;
                let rows = self.plain_list_rows(&model.configurations, SET_CONFIGURATION, app);
                let initial_row = model.configurations.iter().position(|name| name == &model.active_configuration).or(Some(0));
                Some(ActiveToolbarList { kind, rows, anchor: self.bounds.configuration.get(), initial_row })
            }
            ToolbarListKind::Platform => {
                let model = self.model.as_ref()?;
                let rows = self.plain_list_rows(&model.platforms, SET_PLATFORM, app);
                let initial_row = model.platforms.iter().position(|name| name == &model.active_platform).or(Some(0));
                Some(ActiveToolbarList { kind, rows, anchor: self.bounds.platform.get(), initial_row })
            }
            ToolbarListKind::StartupItem => {
                let rows = self.startup_item_rows(app);
                let initial_row = rows.iter().position(|row| row.is_checked);
                Some(ActiveToolbarList { kind, rows, anchor: self.bounds.startup.get(), initial_row })
            }
            ToolbarListKind::Start => Some(ActiveToolbarList { kind, rows: start_list_rows(self, app), anchor: self.bounds.start.get(), initial_row: Some(0) }),
            ToolbarListKind::LinkedBrowsers => {
                Some(ActiveToolbarList { kind, rows: linked_browsers_rows(self, app), anchor: self.bounds.linked_browsers.get(), initial_row: None })
            }
            ToolbarListKind::Process => Some(ActiveToolbarList { kind, rows: process_rows(app), anchor: self.bounds.process.get(), initial_row: None }),
            ToolbarListKind::Thread => {
                Some(ActiveToolbarList { kind, rows: thread_rows(app), anchor: self.bounds.thread.get(), initial_row: current_thread_row(app) })
            }
            ToolbarListKind::Frame => Some(ActiveToolbarList { kind, rows: frame_rows(app), anchor: self.bounds.frame.get(), initial_row: None }),
        }
    }

    /// Returns the rows of a configuration or platform list, with the Configuration Manager row last.
    fn plain_list_rows(&self, names: &[String], choose: CommandId, app: &App) -> Vec<ToolbarListRow> {
        let is_enabled = self.can_use_debug_toolbar(app);
        let mut rows: Vec<ToolbarListRow> = names
            .iter()
            .map(|name| ToolbarListRow {
                label: name.clone().into(),
                icon: None,
                shortcut: None,
                is_checked: false,
                is_separator: false,
                is_enabled,
                is_implemented: true,
                has_submenu_arrow: false,
                command: choose,
                arguments: CommandArguments::default().with("name", name.as_str()),
            })
            .collect();
        rows.push(ToolbarListRow {
            label: "Configuration Manager...".into(),
            icon: None,
            shortcut: None,
            is_checked: false,
            is_separator: false,
            is_enabled: is_enabled && CommandDispatcher::is_enabled(app, CONFIGURATION_MANAGER),
            is_implemented: CommandDispatcher::is_implemented(app, CONFIGURATION_MANAGER),
            has_submenu_arrow: false,
            command: CONFIGURATION_MANAGER,
            arguments: CommandArguments::default(),
        });
        rows
    }

    /// Makes the dialog windows match the dialog states: closes those whose state is gone and opens those whose state is there.
    pub(crate) fn sync_dialogs(&mut self, service: &Entity<Self>, app: &mut App) {
        let mut closed = Vec::new();
        if self.manager.is_none() {
            closed.extend(self.dialogs.manager.take());
        }
        if self.new_configuration.is_none() {
            closed.extend(self.dialogs.new_configuration.take());
        }
        if self.new_platform.is_none() {
            closed.extend(self.dialogs.new_platform.take());
        }
        if self.edit.is_none() {
            closed.extend(self.dialogs.edit.take());
        }
        if self.startup_page.is_none() {
            closed.extend(self.dialogs.startup_page.take());
        }
        for dialog in closed {
            dialog.close(app);
        }
        if self.manager.is_some() && self.dialogs.manager.is_none() {
            self.dialogs.manager = opened(configuration_dialogs::open_manager(service, app));
        }
        if let Some(state) = self.new_configuration.clone()
            && self.dialogs.new_configuration.is_none()
        {
            self.dialogs.new_configuration = opened(configuration_dialogs::open_new_configuration(service, &state, app));
        }
        if let Some(state) = self.new_platform.clone()
            && self.dialogs.new_platform.is_none()
        {
            self.dialogs.new_platform = opened(configuration_dialogs::open_new_platform(service, &state, app));
        }
        if let Some(state) = self.edit.clone()
            && self.dialogs.edit.is_none()
        {
            self.dialogs.edit = opened(configuration_dialogs::open_edit(service, &state, app));
        }
        if self.startup_page.is_some() && self.dialogs.startup_page.is_none() {
            self.dialogs.startup_page = opened(StartupPageDialog::open(service, app));
        }
    }

    /// Runs `work` on the entity, tells observers and keeps the dialog windows in step.
    pub(crate) fn update_command(
        service: &Entity<Self>,
        app: &mut App,
        work: impl FnOnce(&mut Self, &mut Context<'_, Self>) -> Result<(), String>,
    ) -> Result<(), String> {
        service.update(app, |this, context| {
            let result = work(this, context);
            this.sync_dialogs(service, context);
            context.notify();
            refresh_window_overlays(context);
            result
        })
    }

    /// Returns the paths of the solution and project files that have unsaved changes, from memory (BUILDCONFIG-052).
    fn changed_file_paths(&self) -> Vec<PathBuf> {
        let Some(model) = &self.model else { return Vec::new() };
        let mut paths = Vec::new();
        if model.is_solution_dirty {
            paths.push(model.solution_path.clone());
        }
        paths.extend(model.projects.iter().filter(|project| project.is_dirty()).map(|project| project.path.clone()));
        paths
    }

    /// Starts writing the changed solution and project files in the background, those in `only` or all when it is `None`, or returns `None` when nothing
    /// in that scope is unsaved (BUILDCONFIG-052). They are written for whoever runs the command now, whose access goes along to the background: a file
    /// that an agent may not change is left out and stays changed, and the task ends with that file and the reason (BUILDCONFIG-054).
    fn begin_save(service: &Entity<Self>, app: &mut App, only: Option<&[PathBuf]>) -> Option<Task<Result<(), String>>> {
        let snapshot = service.read(app).model.clone()?;
        let is_wanted = |path: &Path| is_same_path_in_scope(path, only);
        let has_solution = snapshot.is_solution_dirty && is_wanted(&snapshot.solution_path);
        let has_projects = snapshot.projects.iter().any(|project| project.is_dirty() && is_wanted(&project.path));
        if !has_solution && !has_projects {
            return None;
        }
        let only = only.map(<[PathBuf]>::to_vec);
        let saved_snapshot = snapshot.clone();
        let access = FileAccess::now(app);
        service.update(app, |_, context| {
            let saves = OpenSolutionSaves::now(context);
            let writing = context.background_spawn(async move { save_model_files(&snapshot, &saves, &access, only.as_deref()) });
            Some(context.spawn(async move |this_service, task_context| {
                let outcome = writing.await;
                if this_service
                    .update(task_context, |this, update_context| {
                        this.finish_save(&saved_snapshot, &outcome.written);
                        for (path, note) in outcome.notes {
                            note_after_saving(update_context, path, note);
                        }
                        for (path, message) in &outcome.failures {
                            note_failed_save(update_context, path.clone(), message.clone());
                        }
                        this.follow_save(outcome.written, update_context);
                        update_context.notify();
                    })
                    .is_err()
                {
                    tracing::debug!("a configuration save ended after the configuration service was gone");
                }
                let messages: Vec<String> = outcome.failures.into_iter().map(|(_, message)| message).collect();
                if messages.is_empty() { Ok(()) } else { Err(messages.join("; ")) }
            }))
        })
    }

    /// Clears the dirty marks of the files `written` when they were written from the snapshot that is still current. A file that was not written keeps
    /// its mark, also when others were (BUILDCONFIG-054).
    fn finish_save(&mut self, snapshot: &ConfigurationModel, written: &[PathBuf]) {
        let Some(model) = &mut self.model else { return };
        let written: HashSet<&Path> = written.iter().map(PathBuf::as_path).collect();
        if written.contains(model.solution_path.as_path()) {
            model.note_saved(snapshot);
        }
        for project in &mut model.projects {
            if written.contains(project.path.as_path())
                && let Some(saved) = snapshot.projects.iter().find(|saved| saved.path == project.path)
            {
                project.note_saved(saved);
            }
        }
    }

    /// Lets the open tabs and the solution follow the files `written`, as after a Git operation that changed them (BUILDCONFIG-057).
    fn follow_save(&self, written: Vec<PathBuf>, context: &mut Context<'_, Self>) {
        if let Some(documents) = main_document_well(context) {
            follow_changed_files(&documents, &written, context);
        }
        self.solution.update(context, |solution, solution_context| solution.follow_files(written.into(), solution_context));
    }

    /// Opens the Configuration Manager dialog.
    fn open_manager(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.check_may_change(context)?;
        check_can_open_dialog(context)?;
        self.open_list = None;
        self.manager = Some(ManagerState { selected_project: None, open_list: None, sort: None, widths: [None; 5] });
        self.new_configuration = None;
        self.new_platform = None;
        self.edit = None;
        Ok(())
    }

    /// Closes the Configuration Manager and every dialog over it.
    fn close_manager(&mut self) {
        self.manager = None;
        self.new_configuration = None;
        self.new_platform = None;
        self.edit = None;
    }

    /// Opens the New Configuration dialog for `target` (BUILDCONFIG-040, BUILDCONFIG-043).
    fn open_new_configuration(&mut self, target: Option<PathBuf>) -> Result<(), String> {
        if self.model.is_none() {
            return Err("There is no open solution.".to_owned());
        }
        self.manager.as_mut().ok_or_else(|| "The Configuration Manager is not open.".to_owned())?;
        self.new_configuration = Some(NewConfigurationState { target, name: String::new(), copy_from: COPY_EMPTY.to_owned(), create_in_projects: true });
        self.new_platform = None;
        self.edit = None;
        Ok(())
    }

    /// Opens the New Platform dialog for `target` (BUILDCONFIG-042, BUILDCONFIG-043).
    fn open_new_platform(&mut self, target: Option<PathBuf>) -> Result<(), String> {
        let model = self.model.as_ref().ok_or_else(|| "There is no open solution.".to_owned())?;
        self.manager.as_ref().ok_or_else(|| "The Configuration Manager is not open.".to_owned())?;
        let (names, default_copy) = match &target {
            None => {
                (model.platforms.clone(), model.platforms.iter().find(|name| name.eq_ignore_ascii_case("Any CPU")).or_else(|| model.platforms.first()).cloned())
            }
            Some(path) => {
                let names = model.project(path).map_or_else(Vec::new, |project| project.own.platforms().to_vec());
                let default = names.iter().find(|name| name.eq_ignore_ascii_case("AnyCPU")).or_else(|| names.first()).cloned();
                (names, default)
            }
        };
        let default_name = KNOWN_PLATFORMS
            .iter()
            .find(|known| !names.iter().any(|name| name.eq_ignore_ascii_case(known)))
            .map_or_else(String::new, |known| (*known).to_owned());
        self.new_platform =
            Some(NewPlatformState { target, name: default_name, copy_from: default_copy.unwrap_or_else(|| COPY_EMPTY.to_owned()), create_in_projects: true });
        self.new_configuration = None;
        self.edit = None;
        Ok(())
    }

    /// Opens an Edit dialog for `target` and `kind` (BUILDCONFIG-044), with the active name selected.
    fn open_edit(&mut self, target: Option<PathBuf>, kind: EditKind) -> Result<(), String> {
        let model = self.model.as_ref().ok_or_else(|| "There is no open solution.".to_owned())?;
        self.manager.as_ref().ok_or_else(|| "The Configuration Manager is not open.".to_owned())?;
        let (names, active) = match (&target, kind) {
            (None, EditKind::Configurations) => (model.configurations.clone(), model.active_configuration.clone()),
            (None, EditKind::Platforms) => (model.platforms.clone(), model.active_platform.clone()),
            (Some(path), EditKind::Configurations) => {
                let names = model.project(path).map_or_else(Vec::new, |project| project.own.configurations().to_vec());
                let active = model.selection_for(path).configuration;
                (names, active)
            }
            (Some(path), EditKind::Platforms) => {
                let names = model.project(path).map_or_else(Vec::new, |project| project.own.platforms().to_vec());
                let active = model.selection_for(path).platform;
                (names, active)
            }
        };
        let selected = ConfigurationModel::canonical_name(&names, &active).or_else(|| names.first().cloned());
        self.edit = Some(EditState { target, kind, selected, renaming: None, remove_from_projects: false });
        self.new_configuration = None;
        self.new_platform = None;
        Ok(())
    }

    /// Applies a choice of one of the Configuration Manager's boxes (BUILDCONFIG-033, BUILDCONFIG-034).
    fn choose_manager_entry(&mut self, target: Option<PathBuf>, kind: EditKind, name: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.check_may_change(context)?;
        match name {
            NEW_ROW => {
                check_can_open_dialog(context)?;
                self.open_new_configuration_or_platform(target, kind)
            }
            EDIT_ROW => {
                check_can_open_dialog(context)?;
                self.open_edit(target, kind)
            }
            _ => match (target, kind) {
                (None, EditKind::Configurations) => self.choose_configuration(name, context),
                (None, EditKind::Platforms) => self.choose_platform(name, context),
                (Some(path), EditKind::Configurations) => self.set_project_field(&path, Some(name), None, context),
                (Some(path), EditKind::Platforms) => self.set_project_field(&path, None, Some(name), context),
            },
        }
    }

    /// Opens the New dialog of `kind` for `target`.
    fn open_new_configuration_or_platform(&mut self, target: Option<PathBuf>, kind: EditKind) -> Result<(), String> {
        match kind {
            EditKind::Configurations => self.open_new_configuration(target),
            EditKind::Platforms => self.open_new_platform(target),
        }
    }

    /// Changes a project's configuration or platform in the active pair, keeping the other.
    fn set_project_field(&mut self, path: &Path, configuration: Option<&str>, platform: Option<&str>, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.change_model(context, |model| {
            let current = model.selection_for(path);
            model.set_project_context(path, configuration.unwrap_or(&current.configuration), platform.unwrap_or(&current.platform), current.is_built)
        })
    }

    /// Switches a project's Build check in the active pair (BUILDCONFIG-035).
    fn toggle_build(&mut self, path: &Path, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.change_model(context, |model| {
            let current = model.selection_for(path);
            model.set_project_context(path, &current.configuration, &current.platform, !current.is_built)
        })
    }

    /// Sorts the Configuration Manager's grid by `column`, cycling upwards, downwards and back to alphabetical order (BUILDCONFIG-031).
    fn sort_manager(&mut self, column: &str) -> Result<(), String> {
        if self.model.is_none() {
            return Err("There is no open solution.".to_owned());
        }
        let column = grid_column(column)?;
        let manager = self.manager.as_mut().ok_or_else(|| "The Configuration Manager is not open.".to_owned())?;
        manager.sort = ColumnSorting::after_click(manager.sort, column);
        Ok(())
    }

    /// Sets how wide the column `column` of the Configuration Manager's grid is (BUILDCONFIG-031).
    fn set_manager_column_width(&mut self, column: &str, width: &str, app: &App) -> Result<(), String> {
        if self.model.is_none() {
            return Err("There is no open solution.".to_owned());
        }
        let column = grid_column(column)?;
        let parsed: f32 = width.trim().parse().map_err(|_| format!("\"{width}\" is not a width."))?;
        if !parsed.is_finite() || parsed < 0.0 {
            return Err(format!("\"{width}\" is not a width."));
        }
        let minimum = ActiveTheme::of(app).metrics.column_minimum_width.get();
        let index = GRID_COLUMNS.iter().position(|known| *known == column).unwrap_or_default();
        let manager = self.manager.as_mut().ok_or_else(|| "The Configuration Manager is not open.".to_owned())?;
        if let Some(slot_width) = manager.widths.get_mut(index) {
            *slot_width = Some(LogicalPixels::new(parsed.max(minimum)));
        }
        Ok(())
    }

    /// Confirms the New Configuration dialog (BUILDCONFIG-041, BUILDCONFIG-043).
    fn confirm_new_configuration(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.check_may_change(context)?;
        let creation = self.new_name(EditKind::Configurations)?;
        self.change_model(context, |model| creation.apply(model))?;
        self.new_configuration = None;
        Ok(())
    }

    /// Confirms the New Platform dialog (BUILDCONFIG-042, BUILDCONFIG-043).
    fn confirm_new_platform(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.check_may_change(context)?;
        let creation = self.new_name(EditKind::Platforms)?;
        self.change_model(context, |model| creation.apply(model))?;
        self.new_platform = None;
        Ok(())
    }

    /// Returns what OK in the New dialog for `kind` creates.
    fn new_name(&self, kind: EditKind) -> Result<NameChange, String> {
        let (project, name, copy_from, create_in_projects) = match kind {
            EditKind::Configurations => {
                let state = self.new_configuration.as_ref().ok_or_else(|| "The New Configuration dialog is not open.".to_owned())?;
                (&state.target, &state.name, &state.copy_from, state.create_in_projects)
            }
            EditKind::Platforms => {
                let state = self.new_platform.as_ref().ok_or_else(|| "The New Platform dialog is not open.".to_owned())?;
                (&state.target, &state.name, &state.copy_from, state.create_in_projects)
            }
        };
        let copy_from = (copy_from != COPY_EMPTY).then(|| copy_from.clone());
        let creation = NameCreation { name: name.clone(), copy_from, create_in_projects };
        Ok(NameChange { kind, project: project.clone(), action: NameAction::Create(creation) })
    }

    /// Returns what the rename box of the Edit dialog changes.
    fn new_name_in_edit(&self) -> Result<NameChange, String> {
        let state = self.edit.as_ref().ok_or_else(|| "The Edit dialog is not open.".to_owned())?;
        let renaming = state.renaming.clone().ok_or_else(|| "No name is being renamed.".to_owned())?;
        Ok(NameChange { kind: state.kind, project: state.target.clone(), action: NameAction::Rename(renaming) })
    }

    /// Applies the rename box of the Edit dialog (BUILDCONFIG-045).
    fn apply_rename(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.check_may_change(context)?;
        let change = self.new_name_in_edit()?;
        self.change_model(context, |model| change.apply(model))?;
        if let Some(edit) = &mut self.edit {
            edit.selected = edit.renaming.take().map(|renaming| renaming.text);
        }
        self.normalize_edit();
        Ok(())
    }

    /// Normalizes the Edit dialog after the model changed, so that its selection still names something.
    fn normalize_edit(&mut self) {
        let Some(current_edit) = self.edit.clone() else { return };
        let names = self.edit_names(&current_edit);
        if let Some(edit_state) = &mut self.edit {
            if edit_state.selected.as_ref().is_none_or(|selected| !names.iter().any(|name| name.eq_ignore_ascii_case(selected))) {
                edit_state.selected = names.first().cloned();
            }
            if let Some(renaming) = &edit_state.renaming
                && !names.iter().any(|name| name.eq_ignore_ascii_case(&renaming.original))
            {
                edit_state.renaming = None;
            }
        }
    }

    /// Returns the names listed by an Edit dialog, for a removal.
    fn edit_removal_request(&self) -> Result<RemovalRequest, String> {
        let state = self.edit.as_ref().ok_or_else(|| "The Edit dialog is not open.".to_owned())?;
        let name = state.selected.clone().ok_or_else(|| "No name is selected.".to_owned())?;
        Ok(RemovalRequest { kind: state.kind, target: state.target.clone(), name, remove_from_projects: state.remove_from_projects })
    }
}

/// Returns the check box label of a dialog's Remove from projects option.
fn manager_open_list_json(list: &ManagerOpenList) -> Value {
    match list {
        ManagerOpenList::SolutionConfiguration => json!("solutionConfiguration"),
        ManagerOpenList::SolutionPlatform => json!("solutionPlatform"),
        ManagerOpenList::ProjectConfiguration(path) => json!({ "projectConfiguration": path.to_string_lossy() }),
        ManagerOpenList::ProjectPlatform(path) => json!({ "projectPlatform": path.to_string_lossy() }),
    }
}

/// Reads the configurations and platforms of the projects at `paths`, and finds out where the paths lead.
fn read_projects(paths: Vec<PathBuf>) -> (HashMap<PathBuf, ProjectConfigurations>, HashMap<PathBuf, PathDestination>) {
    let destinations = paths.iter().map(|path| (path.clone(), PathDestination::of(path))).collect();
    let read = |path: PathBuf| {
        let configurations = ProjectConfigurations::read(&path);
        (path, configurations)
    };
    (paths.into_iter().map(read).collect(), destinations)
}

/// Returns whether Start can start the project at `path` of `session` now.
fn can_be_started(session: &SolutionSession, path: &Path) -> bool {
    matches!(session.project_state(path), Some(ProjectState::Loaded(loaded)) if loaded.can_be_started())
}

/// Returns whether the project at `path` of `session` can be used, as far as it is known. An unloaded one cannot.
fn is_usable(session: &SolutionSession, path: &Path) -> bool {
    !session.project_state(path).is_some_and(ProjectState::is_not_loaded)
}

/// Returns the project names of `entries`, by project path.
fn project_names(entries: &[SolutionEntry]) -> HashMap<PathBuf, String> {
    let mut names = HashMap::new();
    collect_project_names(entries, &mut names);
    names
}

/// Collects the project names of `entries` into `names`.
fn collect_project_names(entries: &[SolutionEntry], names: &mut HashMap<PathBuf, String>) {
    for entry in entries {
        match entry {
            SolutionEntry::Folder { entries: folder_entries, .. } => collect_project_names(folder_entries, names),
            SolutionEntry::Project { name, path } => {
                names.insert(path.clone(), name.clone());
            }
            SolutionEntry::File { .. } => {}
        }
    }
}

/// Returns the projects of `solution` in the order of the solution file, as the startup item knows them: with their `names`, and whether each can be
/// started as `startable` says in the same order.
fn startup_candidates_of(solution: &SolutionFile, names: &HashMap<PathBuf, String>, startable: &[bool]) -> Vec<StartupCandidate> {
    let paths = solution.project_paths();
    paths
        .into_iter()
        .zip(startable.iter().copied().chain(iter::repeat(false)))
        .map(|(path, can_be_started)| {
            let name = names.get(&path).cloned().unwrap_or_else(|| path.file_stem().map_or_default(|stem| stem.to_string_lossy().into_owned()));
            let label = project_name(&path, names);
            StartupCandidate { path, name, label, can_be_started }
        })
        .collect()
}

/// Returns the rows of Start's list, which has the row of the startup project's debug properties during a debugging session (STARTBAR-021,
/// DEBUGRUN-012).
pub(crate) fn start_list_rows(service: &ConfigurationService, app: &App) -> Vec<ToolbarListRow> {
    let mut rows = vec![command_row(START, app, false)];
    rows.push(separator_row(START));
    if service.has_web_project(app) {
        rows.push(own_label_row(SELECT_WEB_BROWSER, "Web Browser", app, true));
        rows.push(own_label_row(TOGGLE_SCRIPT_DEBUGGING, "Script Debugging", app, true));
    }
    if DebugService::phase(app).is_session() {
        rows.push(command_row(DEBUG_PROPERTIES, app, false));
    }
    rows.push(command_row(CONFIGURE_STARTUP_PROJECTS, app, false));
    rows
}

/// Returns the rows of the linked browsers list (STARTBAR-031).
pub(crate) fn linked_browsers_rows(service: &ConfigurationService, app: &App) -> Vec<ToolbarListRow> {
    let is_enabled = service.start_settings.is_linked_browsers_enabled;
    let mut refresh = own_label_row(REFRESH_LINKED_BROWSERS, "Refresh Linked Browsers", app, false);
    refresh.is_enabled = is_enabled && refresh.is_enabled;
    let mut rows = vec![refresh, separator_row(REFRESH_LINKED_BROWSERS)];
    rows.push(command_row(OPEN_LINKED_BROWSERS_DASHBOARD, app, false));
    let toggle_label = if is_enabled { "Disable Linked Browsers" } else { "Enable Linked Browsers" };
    let mut toggle = own_label_row(TOGGLE_LINKED_BROWSERS, toggle_label, app, false);
    toggle.label = toggle_label.into();
    rows.push(toggle);
    let mut css = own_label_row(TOGGLE_CSS_HOT_RELOAD, "Enable CSS Hot Reload", app, false);
    css.is_checked = service.start_settings.is_css_hot_reload_enabled;
    css.is_enabled = is_enabled && css.is_enabled;
    rows.push(css);
    rows
}

/// Returns a separator row for a list.
fn separator_row(command: CommandId) -> ToolbarListRow {
    ToolbarListRow {
        label: SharedString::default(),
        icon: None,
        shortcut: None,
        is_checked: false,
        is_separator: true,
        is_enabled: false,
        is_implemented: true,
        has_submenu_arrow: false,
        command,
        arguments: CommandArguments::default(),
    }
}

/// Returns the row of `command` as a menu lists it.
fn command_row(command: CommandId, app: &App, has_submenu_arrow: bool) -> ToolbarListRow {
    let registered = CommandDispatcher::command(app, command);
    ToolbarListRow {
        label: CommandDispatcher::label(app, command),
        icon: registered.as_ref().and_then(|registered_command| registered_command.icon),
        shortcut: registered.as_ref().and_then(|registered_command| registered_command.shortcut).map(SharedString::from),
        is_checked: false,
        is_separator: false,
        is_enabled: CommandDispatcher::is_enabled(app, command),
        is_implemented: CommandDispatcher::is_implemented(app, command),
        has_submenu_arrow,
        command,
        arguments: CommandArguments::default(),
    }
}

/// Returns a row that runs `command` with `label` instead of the command's.
fn own_label_row(command: CommandId, label: &'static str, app: &App, has_submenu_arrow: bool) -> ToolbarListRow {
    let mut row = command_row(command, app, has_submenu_arrow);
    row.label = label.into();
    row
}

/// Returns whether `path` is among `only`, which `None` covers wholly.
fn is_same_path_in_scope(path: &Path, only: Option<&[PathBuf]>) -> bool {
    only.is_none_or(|paths| paths.iter().any(|known| is_same_path(known, path)))
}

/// Checks that whoever runs the command may open a dialog now (OPTIONS-005). The dialogs open after their states are set, so a command that leads to one asks
/// this before it changes anything.
fn check_can_open_dialog(app: &App) -> Result<(), String> {
    ModalDialog::check_can_open(app).map_err(|error| error.to_string())
}

/// Returns the dialog that was asked for, if it has a window. One that is refused has none; the commands that lead to a dialog ask
/// [`check_can_open_dialog`] first, so that happens only to a state that was there before.
fn opened(dialog: Result<Option<ModalDialog>, DialogError>) -> Option<ModalDialog> {
    dialog.inspect_err(|error| tracing::debug!(%error, "a dialog of the configurations has no window")).ok().flatten()
}

/// Checks whether `access` lets the solution or project file at `path` be changed. The one place that decides it, for the commands that change the model,
/// the dialogs, the question before a removal and its answer, and the save (BUILDCONFIG-054, BUILDCONFIG-065). It goes by the name of the file and, once
/// that was found out, by `destination`, where the name leads. It asks no disk itself.
///
/// # Errors
///
/// Returns why it does not, as the sentence that an agent gets.
fn check_may_change_file(access: &FileAccess, path: &Path, destination: Option<&PathDestination>) -> Result<(), String> {
    access.check(path, None)?;
    destination.map_or(Ok(()), |followed| access.check(path, Some(followed)))
}

/// Checks that `access` lets every file be changed that holds what differs between `current` and `changed`, the model after a change. A project file is
/// refused to an agent until `destinations` says where its path leads. The solution file goes by its name: it lies in the solution's folder.
///
/// # Errors
///
/// Returns which files it does not, and why, as the message of the command that is refused as a whole (BUILDCONFIG-065).
fn check_change(
    access: &FileAccess,
    destinations: &HashMap<PathBuf, PathDestination>,
    current: &ConfigurationModel,
    changed: &ConfigurationModel,
) -> Result<(), String> {
    if access.is_unrestricted() {
        return Ok(());
    }
    let check = |path: &Path| {
        let destination = destinations.get(path);
        check_may_change_file(access, path, destination)?;
        if destination.is_some() || path == changed.solution_path { Ok(()) } else { Err(UNREAD_PROJECT_REFUSAL.to_owned()) }
    };
    let refusals: Vec<String> = changed
        .files_changed_since(current)
        .into_iter()
        .filter_map(|path| check(path).err().map(|refusal| format!("{} cannot be changed: {refusal}", path.display())))
        .collect();
    if refusals.is_empty() { Ok(()) } else { Err(refusals.join("; ")) }
}

/// Returns whether another configuration or platform is active in `changed` than in `current`.
fn is_other_pair(current: &ConfigurationModel, changed: &ConfigurationModel) -> bool {
    (&current.active_configuration, &current.active_platform) != (&changed.active_configuration, &changed.active_platform)
}

/// Checks that whoever acts right now may have the solution loaded again when another configuration or platform is active in `changed` than in `current`.
///
/// # Errors
///
/// Returns what an agent is told while Open Solutions is off (BUILDCONFIG-062).
fn check_pair_change(current: &ConfigurationModel, changed: &ConfigurationModel, app: &App) -> Result<(), String> {
    if is_other_pair(current, changed) { AgentPermissions::check_going_on(app, &[&OPEN_SOLUTIONS]) } else { Ok(()) }
}

/// What agents need for a command that creates or renames a configuration or platform.
const CHANGES_NAMES: AgentAccess = AgentAccess::DependsOnState { explanation: CHANGE_NAMES_EXPLANATION };

/// What a save of the solution and project files did.
#[derive(Debug, Default)]
struct SavedFiles {
    /// The files that hold the model's changes now.
    written: Vec<PathBuf>,
    /// For each file that does not, the message that names it and says why.
    failures: Vec<(PathBuf, String)>,
    /// What there is to say about a file that was written, each with its path (BUILDCONFIG-055).
    notes: Vec<(PathBuf, String)>,
}

impl SavedFiles {
    /// Takes in how saving the file at `path` went.
    fn record(&mut self, path: &Path, result: Result<(), String>) {
        match result {
            Ok(()) => self.written.push(path.to_path_buf()),
            Err(failure) => self.failures.push((path.to_path_buf(), failure)),
        }
    }
}

/// Writes the changed solution and project files of `model` from what their fresh texts hold, those in `only` or all when it is `None`
/// (BUILDCONFIG-050, BUILDCONFIG-053). A file that `access` refuses is not written: by its name, or by where the disk says that the name leads now, since
/// a link can lead out of the folders that an agent may use (BUILDCONFIG-054). This reads and writes the disk, so it belongs on a background thread.
fn save_model_files(model: &ConfigurationModel, saves: &rustide_workspace::SolutionSaves, access: &FileAccess, only: Option<&[PathBuf]>) -> SavedFiles {
    let followed = (!access.is_unrestricted()).then(|| access.with_followed_folders());
    let check = |path: &Path| {
        let by_name = check_may_change_file(access, path, None);
        let on_disk = by_name.and_then(|()| followed.as_ref().map_or(Ok(()), |disk| disk.check(path, Some(&PathDestination::of(path)))));
        on_disk.map_err(|refusal| format!("{} could not be saved: {refusal}", path.display()))
    };
    let mut outcome = SavedFiles::default();
    if model.is_solution_dirty && is_same_path_in_scope(&model.solution_path, only) {
        outcome.record(&model.solution_path, check(&model.solution_path).and_then(|()| save_solution_file(model, saves)));
    }
    for project in model.projects.iter().filter(|project| project.is_dirty() && is_same_path_in_scope(&project.path, only)) {
        let unclear = check(&project.path).and_then(|()| save_project_file(project, saves));
        if let Ok(names) = &unclear
            && !names.is_empty()
        {
            outcome.notes.push((project.path.clone(), unclear_names_note(&project.path, names)));
        }
        outcome.record(&project.path, unclear.map(drop));
    }
    outcome
}

/// Writes what differs into the solution file, or refuses it when that is not safe (BUILDCONFIG-053, BUILDCONFIG-055, BUILDCONFIG-056).
fn save_solution_file(model: &ConfigurationModel, saves: &rustide_workspace::SolutionSaves) -> Result<(), String> {
    let path = &model.solution_path;
    let file = TextFile::read(path).map_err(|error| format!("{} could not be saved: {}", path.display(), error.reason()))?;
    let edited = change_solution_file(path, &file.text, &model.parsed, &model.configurations_to_save())
        .map_err(|reason| format!("{} could not be saved: {reason}", path.display()))?;
    if edited == file.text {
        return Ok(());
    }
    write_changed_text(saves, path, &file.text, &edited)
}

/// Writes what differs into the project file, or refuses it when that is not safe (BUILDCONFIG-055, BUILDCONFIG-056). Returns the old names that a condition in
/// it may still mean.
fn save_project_file(project: &ModelProject, saves: &rustide_workspace::SolutionSaves) -> Result<Vec<String>, String> {
    let path = &project.path;
    let file = TextFile::read(path).map_err(|error| format!("{} could not be saved: {}", path.display(), error.reason()))?;
    let edited = change_project_file(&file.text, project).map_err(|reason| format!("{} could not be saved: {reason}", path.display()))?;
    if edited != file.text {
        write_changed_text(saves, path, &file.text, &edited)?;
    }
    Ok(unclear_names(&file.text, project))
}

/// Returns what the status bar says of the project file at `path`, in which a condition may still mean one of the old names `names` (BUILDCONFIG-055).
fn unclear_names_note(path: &Path, names: &[String]) -> String {
    let names: Vec<String> = names.iter().map(|name| format!("\"{name}\"")).collect();
    format!("A condition in {} may still mean the old name {}.", path.display(), names.join(" or "))
}

/// Replaces the whole text of `path` with `edited`, provided it still holds `before` (BUILDCONFIG-053).
fn write_changed_text(saves: &rustide_workspace::SolutionSaves, path: &Path, before: &str, edited: &str) -> Result<(), String> {
    saves.replace_text(path, before, edited).map_err(|error| format!("{} could not be saved: {}", path.display(), error.reason()))
}

/// Refreshes the main window so that it draws the debug toolbar and its lists anew.
fn refresh_window_overlays(app: &mut App) {
    debug_toolbar_overlay::refresh(app);
}

/// Registers the configuration commands, states, question and the debug toolbar group, and the overlay that draws its lists.
///
/// # Errors
///
/// Returns a [`RegistrationError`] when a command, state, group or overlay is registered already.
pub(crate) fn register_configuration(
    app: &mut App,
    solution: &Entity<SolutionService>,
    build: &Entity<BuildService>,
    folder: Option<PathBuf>,
) -> Result<Entity<ConfigurationService>, RegistrationError> {
    QuestionService::register(app, REMOVE_NAME)?;
    QuestionService::register(app, REMOVE_ACTIVE_NAME)?;
    let service = ConfigurationService::create(app, solution, build, folder);
    register_commands(app, &service)?;
    register_states(app, &service)?;
    register_toolbar(app, &service)?;
    debug_toolbar_overlay::register(app, &service)?;
    let saver: ChangedFileSaver = {
        let service = service.clone();
        Rc::new(move |saver_app, only| ConfigurationService::begin_save(&service, saver_app, only))
    };
    let lister: ChangedFileLister = {
        let service = service.clone();
        Rc::new(move |listed_app| service.read(listed_app).changed_file_paths())
    };
    register_changed_files(app, ChangedFilesHook { changed_files: lister, save: saver });
    Ok(service)
}

/// Registers every command of the configuration boxes, the manager and the start controls.
fn register_commands(app: &mut App, service: &Entity<ConfigurationService>) -> Result<(), RegistrationError> {
    register_configuration_commands(app, service)?;
    register_dialog_commands(app, service)?;
    register_start_commands(app, service)?;
    register_launch_profiles(app, service)?;
    register_startup_page(app, service)?;
    set_enablements(app, service);
    Ok(())
}

/// Registers the commands of the boxes and the manager.
#[expect(clippy::too_many_lines, reason = "every command of the boxes and the manager is registered and set up together, which reads best in order")]
fn register_configuration_commands(app: &mut App, service: &Entity<ConfigurationService>) -> Result<(), RegistrationError> {
    CommandDispatcher::register(
        app,
        Command::new(CONFIGURATION_LIST, "Configuration List"),
        Some(handler(service, move |this, _, context| {
            this.open_list = if this.open_list == Some(ToolbarListKind::Configuration) {
                None
            } else {
                this.check_may_change(context)?;
                Some(ToolbarListKind::Configuration)
            };
            Ok(())
        })),
    )?;
    CommandDispatcher::register(
        app,
        Command::new(CLOSE_CONFIGURATION_LIST, "Close Configuration List"),
        Some(handler(service, |this, _, _| {
            if this.open_list == Some(ToolbarListKind::Configuration) {
                this.open_list = None;
            }
            Ok(())
        })),
    )?;
    CommandDispatcher::register(
        app,
        Command::new(PLATFORM_LIST, "Platform List"),
        Some(handler(service, |this, _, context| {
            this.open_list = if this.open_list == Some(ToolbarListKind::Platform) {
                None
            } else {
                this.check_may_change(context)?;
                Some(ToolbarListKind::Platform)
            };
            Ok(())
        })),
    )?;
    CommandDispatcher::register(
        app,
        Command::new(CLOSE_PLATFORM_LIST, "Close Platform List"),
        Some(handler(service, |this, _, _| {
            if this.open_list == Some(ToolbarListKind::Platform) {
                this.open_list = None;
            }
            Ok(())
        })),
    )?;
    let set_configuration = Command::new(SET_CONFIGURATION, "Solution Configurations").with_parameters(SET_PAIR_PARAMETERS).with_agent_access(LOADS_SOLUTION);
    CommandDispatcher::register(
        app,
        set_configuration,
        Some(handler(service, |this, arguments, context| {
            let name = arguments.get("name").ok_or_else(|| "The command needs the name of a configuration.".to_owned())?;
            this.choose_configuration(name, context)
        })),
    )?;
    let set_platform = Command::new(SET_PLATFORM, "Solution Platforms").with_parameters(SET_PAIR_PARAMETERS).with_agent_access(LOADS_SOLUTION);
    CommandDispatcher::register(
        app,
        set_platform,
        Some(handler(service, |this, arguments, context| {
            let name = arguments.get("name").ok_or_else(|| "The command needs the name of a platform.".to_owned())?;
            this.choose_platform(name, context)
        })),
    )?;
    let manager = Command::new(CONFIGURATION_MANAGER, "Configuration Manager...").with_agent_access(AgentAccess::Harmless);
    CommandDispatcher::register(app, manager, Some(handler(service, |this, _, context| this.open_manager(context))))?;
    CommandDispatcher::register(
        app,
        Command::new(CLOSE_CONFIGURATION_MANAGER, "Close Configuration Manager"),
        Some(handler(service, |this, _, _| {
            this.close_manager();
            Ok(())
        })),
    )?;
    CommandDispatcher::register(
        app,
        Command::new(MANAGER_SELECT_PROJECT, "Select Project").with_parameters(&[CommandParameter {
            name: "project",
            description: "The absolute path of the project file.",
            kind: ParameterKind::Path,
            is_required: true,
        }]),
        Some(handler(service, |this, arguments, _| {
            let project = PathBuf::from(arguments.get("project").ok_or_else(|| "The command needs a project path.".to_owned())?);
            let open_manager = this.manager.as_mut().ok_or_else(|| "The Configuration Manager is not open.".to_owned())?;
            open_manager.selected_project = Some(project);
            open_manager.open_list = None;
            Ok(())
        })),
    )?;
    for (command, label, list) in [
        (MANAGER_OPEN_SOLUTION_CONFIGURATION_LIST, "Open Solution Configuration List", ManagerOpenList::SolutionConfiguration),
        (MANAGER_OPEN_SOLUTION_PLATFORM_LIST, "Open Solution Platform List", ManagerOpenList::SolutionPlatform),
    ] {
        CommandDispatcher::register(
            app,
            Command::new(command, label),
            Some(handler(service, move |this, _, _| {
                let open_manager = this.manager.as_mut().ok_or_else(|| "The Configuration Manager is not open.".to_owned())?;
                open_manager.open_list = Some(list.clone());
                Ok(())
            })),
        )?;
    }
    for (command, label, is_configuration) in [
        (MANAGER_OPEN_PROJECT_CONFIGURATION_LIST, "Open Project Configuration List", true),
        (MANAGER_OPEN_PROJECT_PLATFORM_LIST, "Open Project Platform List", false),
    ] {
        CommandDispatcher::register(
            app,
            Command::new(command, label).with_parameters(CHOOSE_PROJECT_PARAMETERS_FIRST),
            Some(handler(service, move |this, arguments, _| {
                let project = PathBuf::from(arguments.get("project").ok_or_else(|| "The command needs a project path.".to_owned())?);
                let open_manager = this.manager.as_mut().ok_or_else(|| "The Configuration Manager is not open.".to_owned())?;
                open_manager.open_list =
                    Some(if is_configuration { ManagerOpenList::ProjectConfiguration(project) } else { ManagerOpenList::ProjectPlatform(project) });
                Ok(())
            })),
        )?;
    }
    CommandDispatcher::register(
        app,
        Command::new(MANAGER_CLOSE_LIST, "Close Configuration Manager List"),
        Some(handler(service, |this, _, _| {
            if let Some(open_manager) = &mut this.manager {
                open_manager.open_list = None;
            }
            Ok(())
        })),
    )?;
    for (command, label, kind) in [
        (MANAGER_CHOOSE_SOLUTION_CONFIGURATION, "Choose Solution Configuration", EditKind::Configurations),
        (MANAGER_CHOOSE_SOLUTION_PLATFORM, "Choose Solution Platform", EditKind::Platforms),
    ] {
        CommandDispatcher::register(
            app,
            Command::new(command, label).with_parameters(SET_PAIR_PARAMETERS).with_agent_access(LOADS_SOLUTION),
            Some(handler(service, move |this, arguments, context| {
                let name = arguments.get("name").ok_or_else(|| "The command needs a name.".to_owned())?;
                this.manager.as_ref().ok_or_else(|| "The Configuration Manager is not open.".to_owned())?;
                this.choose_manager_entry(None, kind, name, context)?;
                if let Some(open_manager) = &mut this.manager {
                    open_manager.open_list = None;
                }
                Ok(())
            })),
        )?;
    }
    for (command, label, kind) in [
        (MANAGER_CHOOSE_PROJECT_CONFIGURATION, "Choose Project Configuration", EditKind::Configurations),
        (MANAGER_CHOOSE_PROJECT_PLATFORM, "Choose Project Platform", EditKind::Platforms),
    ] {
        CommandDispatcher::register(
            app,
            Command::new(command, label).with_parameters(CHOOSE_PROJECT_PARAMETERS),
            Some(handler(service, move |this, arguments, context| {
                let project = PathBuf::from(arguments.get("project").ok_or_else(|| "The command needs a project path.".to_owned())?);
                let name = arguments.get("name").ok_or_else(|| "The command needs a name.".to_owned())?;
                this.manager.as_ref().ok_or_else(|| "The Configuration Manager is not open.".to_owned())?;
                this.choose_manager_entry(Some(project), kind, name, context)?;
                if let Some(open_manager) = &mut this.manager {
                    open_manager.open_list = None;
                }
                Ok(())
            })),
        )?;
    }
    CommandDispatcher::register(
        app,
        Command::new(MANAGER_TOGGLE_BUILD, "Toggle Build").with_parameters(CHOOSE_PROJECT_PARAMETERS_FIRST),
        Some(handler(service, |this, arguments, context| {
            this.check_may_change(context)?;
            let project = PathBuf::from(arguments.get("project").ok_or_else(|| "The command needs a project path.".to_owned())?);
            this.toggle_build(&project, context)
        })),
    )?;
    CommandDispatcher::register(
        app,
        Command::new(MANAGER_SORT_COLUMN, "Sort Configuration Manager").with_parameters(SORT_COLUMN_PARAMETERS),
        Some(handler(service, |this, arguments, _| {
            let column = arguments.get("column").ok_or_else(|| "The command needs a column.".to_owned())?;
            this.sort_manager(column)
        })),
    )?;
    CommandDispatcher::register(
        app,
        Command::new(MANAGER_SET_COLUMN_WIDTH, "Resize Configuration Manager Column").with_parameters(SET_COLUMN_WIDTH_PARAMETERS),
        Some(handler(service, |this, arguments, context| {
            let column = arguments.get("column").ok_or_else(|| "The command needs a column.".to_owned())?;
            let width = arguments.get("width").ok_or_else(|| "The command needs a width.".to_owned())?;
            this.set_manager_column_width(column, width, context)
        })),
    )?;
    register_model_commands(app, service)?;
    Ok(())
}

/// The parameter of `build.manager-toggle-build`.
const CHOOSE_PROJECT_PARAMETERS_FIRST: &[CommandParameter] =
    &[CommandParameter { name: "project", description: "The absolute path of the project file.", kind: ParameterKind::Path, is_required: true }];

/// Registers the commands that change the model without a dialog (BUILDCONFIG-061).
fn register_model_commands(app: &mut App, service: &Entity<ConfigurationService>) -> Result<(), RegistrationError> {
    CommandDispatcher::register(
        app,
        Command::new(SET_PROJECT_CONTEXT, "Set Project Context").with_parameters(SET_PROJECT_CONTEXT_PARAMETERS).with_agent_access(AgentAccess::Harmless),
        Some(handler(service, |this, arguments, context| {
            this.check_may_change(context)?;
            let project = PathBuf::from(arguments.get("project").ok_or_else(|| "The command needs a project path.".to_owned())?);
            let configuration = arguments.get("configuration").ok_or_else(|| "The command needs a configuration.".to_owned())?;
            let platform = arguments.get("platform").ok_or_else(|| "The command needs a platform.".to_owned())?;
            let is_built = parse_bool(arguments.get("build").unwrap_or("true"))?;
            this.change_model(context, |model| model.set_project_context(&project, configuration, platform, is_built))
        })),
    )?;
    for (command, label, kind) in
        [(CREATE_CONFIGURATION, "Create Configuration", EditKind::Configurations), (CREATE_PLATFORM, "Create Platform", EditKind::Platforms)]
    {
        CommandDispatcher::register(
            app,
            Command::new(command, label).with_parameters(CREATE_PARAMETERS).with_agent_access(CHANGES_NAMES),
            Some(handler(service, move |this, arguments, context| {
                this.check_may_change(context)?;
                let creation = NameChange::creation(kind, arguments)?;
                this.change_model(context, |model| creation.apply(model))?;
                this.normalize_edit();
                Ok(())
            })),
        )?;
        set_name_change_needs(app, service, command, move |_, arguments| NameChange::creation(kind, arguments));
    }
    for (command, label, kind) in
        [(RENAME_CONFIGURATION, "Rename Configuration", EditKind::Configurations), (RENAME_PLATFORM, "Rename Platform", EditKind::Platforms)]
    {
        CommandDispatcher::register(
            app,
            Command::new(command, label).with_parameters(RENAME_PARAMETERS).with_agent_access(CHANGES_NAMES),
            Some(handler(service, move |this, arguments, context| {
                this.check_may_change(context)?;
                let renaming = NameChange::renaming(kind, arguments)?;
                this.change_model(context, |model| renaming.apply(model))?;
                this.normalize_edit();
                Ok(())
            })),
        )?;
        set_name_change_needs(app, service, command, move |_, arguments| NameChange::renaming(kind, arguments));
    }
    for (command, label, kind) in
        [(REMOVE_CONFIGURATION, "Remove Configuration", EditKind::Configurations), (REMOVE_PLATFORM, "Remove Platform", EditKind::Platforms)]
    {
        let access = AgentAccess::DependsOnState { explanation: REMOVE_EXPLANATION };
        CommandDispatcher::register(
            app,
            Command::new(command, label).with_parameters(REMOVE_PARAMETERS).with_agent_access(access),
            Some(handler(service, move |this, arguments, context| {
                this.check_may_change(context)?;
                this.ask_removal(RemovalRequest::read(kind, arguments)?, context)?;
                Ok(())
            })),
        )?;
        set_removal_needs(app, service, command, move |_, arguments| RemovalRequest::read(kind, arguments));
    }
    Ok(())
}

/// Has an agent need Open Solutions for `command` whenever what `read` says the command would change makes another configuration or platform active
/// (BUILDCONFIG-062). Where `read` finds nothing to change, the command itself says why it does nothing.
fn set_name_change_needs(
    app: &mut App,
    service: &Entity<ConfigurationService>,
    command: CommandId,
    read: impl Fn(&ConfigurationService, &CommandArguments) -> Result<NameChange, String> + 'static,
) {
    let entity = service.clone();
    let needs = move |arguments: &CommandArguments, needs_app: &App| {
        let this = entity.read(needs_app);
        let loads_solution = read(this, arguments).is_ok_and(|change| this.changes_active_pair(|model| change.apply(model)));
        Ok(if loads_solution { vec![&OPEN_SOLUTIONS] } else { Vec::new() })
    };
    CommandDispatcher::set_agent_needs(app, command, Rc::new(needs));
}

/// Has an agent need Delete Files for `command`, and Open Solutions as well whenever the name that `read` returns is active (BUILDCONFIG-046, BUILDCONFIG-062).
fn set_removal_needs(
    app: &mut App,
    service: &Entity<ConfigurationService>,
    command: CommandId,
    read: impl Fn(&ConfigurationService, &CommandArguments) -> Result<RemovalRequest, String> + 'static,
) {
    let entity = service.clone();
    let needs = move |arguments: &CommandArguments, needs_app: &App| {
        let this = entity.read(needs_app);
        let loads_solution = read(this, arguments).is_ok_and(|request| this.changes_active_pair(|model| remove_requested(model, &request)));
        Ok(if loads_solution { vec![&DELETE_FILES, &OPEN_SOLUTIONS] } else { vec![&DELETE_FILES] })
    };
    CommandDispatcher::set_agent_needs(app, command, Rc::new(needs));
}

/// The commands of the New and Edit dialogs.
#[expect(clippy::too_many_lines, reason = "every command of the New dialogs is registered together, which reads best in order")]
fn register_dialog_commands(app: &mut App, service: &Entity<ConfigurationService>) -> Result<(), RegistrationError> {
    for (command, label, target_new) in
        [(NEW_CONFIGURATION_SET_NAME, "Set New Configuration Name", true), (NEW_PLATFORM_SET_NAME, "Set New Platform Name", false)]
    {
        CommandDispatcher::register(
            app,
            Command::new(command, label).with_parameters(VALUE_PARAMETERS),
            Some(handler(service, move |this, arguments, _| {
                let value = arguments.get("value").ok_or_else(|| "The command needs a value.".to_owned())?;
                if target_new {
                    value.clone_into(&mut this.new_configuration.as_mut().ok_or_else(|| "The New Configuration dialog is not open.".to_owned())?.name);
                } else {
                    value.clone_into(&mut this.new_platform.as_mut().ok_or_else(|| "The New Platform dialog is not open.".to_owned())?.name);
                }
                Ok(())
            })),
        )?;
    }
    CommandDispatcher::register(
        app,
        Command::new(NEW_CONFIGURATION_SET_COPY_FROM, "Set Copy Settings From").with_parameters(VALUE_PARAMETERS),
        Some(handler(service, |this, arguments, _| {
            let value = arguments.get("value").ok_or_else(|| "The command needs a value.".to_owned())?;
            value.clone_into(&mut this.new_configuration.as_mut().ok_or_else(|| "The New Configuration dialog is not open.".to_owned())?.copy_from);
            Ok(())
        })),
    )?;
    CommandDispatcher::register(
        app,
        Command::new(NEW_PLATFORM_SET_COPY_FROM, "Set Platform Copy Settings From").with_parameters(VALUE_PARAMETERS),
        Some(handler(service, |this, arguments, _| {
            let value = arguments.get("value").ok_or_else(|| "The command needs a value.".to_owned())?;
            value.clone_into(&mut this.new_platform.as_mut().ok_or_else(|| "The New Platform dialog is not open.".to_owned())?.copy_from);
            Ok(())
        })),
    )?;
    for (command, label, is_configuration) in
        [(NEW_CONFIGURATION_SET_CREATE, "Set Create Project Configurations", true), (NEW_PLATFORM_SET_CREATE, "Set Create Project Platforms", false)]
    {
        CommandDispatcher::register(
            app,
            Command::new(command, label).with_parameters(VALUE_PARAMETERS),
            Some(handler(service, move |this, arguments, _| {
                let value = parse_bool(arguments.get("value").ok_or_else(|| "The command needs a value.".to_owned())?)?;
                if is_configuration {
                    this.new_configuration.as_mut().ok_or_else(|| "The New Configuration dialog is not open.".to_owned())?.create_in_projects = value;
                } else {
                    this.new_platform.as_mut().ok_or_else(|| "The New Platform dialog is not open.".to_owned())?.create_in_projects = value;
                }
                Ok(())
            })),
        )?;
    }
    CommandDispatcher::register(
        app,
        Command::new(NEW_CONFIGURATION_CONFIRM, "OK").with_agent_access(CHANGES_NAMES),
        Some(handler(service, |this, _, context| this.confirm_new_configuration(context))),
    )?;
    set_name_change_needs(app, service, NEW_CONFIGURATION_CONFIRM, |this, _| this.new_name(EditKind::Configurations));
    CommandDispatcher::register(
        app,
        Command::new(NEW_CONFIGURATION_CANCEL, "Cancel"),
        Some(handler(service, |this, _, _| {
            this.new_configuration = None;
            Ok(())
        })),
    )?;
    CommandDispatcher::register(
        app,
        Command::new(NEW_PLATFORM_CONFIRM, "OK").with_agent_access(CHANGES_NAMES),
        Some(handler(service, |this, _, context| this.confirm_new_platform(context))),
    )?;
    set_name_change_needs(app, service, NEW_PLATFORM_CONFIRM, |this, _| this.new_name(EditKind::Platforms));
    CommandDispatcher::register(
        app,
        Command::new(NEW_PLATFORM_CANCEL, "Cancel"),
        Some(handler(service, |this, _, _| {
            this.new_platform = None;
            Ok(())
        })),
    )?;
    register_edit_commands(app, service)
}

/// Registers the Edit dialog's commands.
#[expect(clippy::too_many_lines, reason = "every command of the Edit dialog is registered together, which reads best in order")]
fn register_edit_commands(app: &mut App, service: &Entity<ConfigurationService>) -> Result<(), RegistrationError> {
    CommandDispatcher::register(
        app,
        Command::new(EDIT_SELECT, "Select Name").with_parameters(NAME_PARAMETERS_ONLY),
        Some(handler(service, |this, arguments, _| {
            let name = arguments.get("name").ok_or_else(|| "The command needs a name.".to_owned())?.to_owned();
            let names = this.edit.as_ref().map(|state| this.edit_names(state)).ok_or_else(|| "The Edit dialog is not open.".to_owned())?;
            if !names.iter().any(|known| known.eq_ignore_ascii_case(&name)) {
                return Err(format!("There is no entry named \"{name}\"."));
            }
            let state = this.edit.as_mut().ok_or_else(|| "The Edit dialog is not open.".to_owned())?;
            state.selected = Some(name);
            state.renaming = None;
            Ok(())
        })),
    )?;
    CommandDispatcher::register(
        app,
        Command::new(EDIT_START_RENAME, "Rename"),
        Some(handler(service, |this, _, _| {
            let state = this.edit.as_mut().ok_or_else(|| "The Edit dialog is not open.".to_owned())?;
            let selected = state.selected.clone().ok_or_else(|| "No name is selected.".to_owned())?;
            state.renaming = Some(Renaming { original: selected.clone(), text: selected });
            Ok(())
        })),
    )?;
    CommandDispatcher::register(
        app,
        Command::new(EDIT_SET_NAME, "Set Name").with_parameters(VALUE_PARAMETERS),
        Some(handler(service, |this, arguments, _| {
            let value = arguments.get("value").ok_or_else(|| "The command needs a value.".to_owned())?;
            let state = this.edit.as_mut().ok_or_else(|| "The Edit dialog is not open.".to_owned())?;
            let renaming = state.renaming.as_mut().ok_or_else(|| "No name is being renamed.".to_owned())?;
            value.clone_into(&mut renaming.text);
            Ok(())
        })),
    )?;
    CommandDispatcher::register(
        app,
        Command::new(EDIT_APPLY_RENAME, "Apply Rename").with_agent_access(CHANGES_NAMES),
        Some(handler(service, |this, _, context| this.apply_rename(context))),
    )?;
    set_name_change_needs(app, service, EDIT_APPLY_RENAME, |this, _| this.new_name_in_edit());
    CommandDispatcher::register(
        app,
        Command::new(EDIT_CANCEL_RENAME, "Cancel Rename"),
        Some(handler(service, |this, _, _| {
            let state = this.edit.as_mut().ok_or_else(|| "The Edit dialog is not open.".to_owned())?;
            if let Some(renaming) = state.renaming.take() {
                state.selected = Some(renaming.original);
            }
            Ok(())
        })),
    )?;
    CommandDispatcher::register(
        app,
        Command::new(EDIT_SET_REMOVE_FROM_PROJECTS, "Remove From Projects").with_parameters(VALUE_PARAMETERS),
        Some(handler(service, |this, arguments, _| {
            let value = parse_bool(arguments.get("value").ok_or_else(|| "The command needs a value.".to_owned())?)?;
            this.edit.as_mut().ok_or_else(|| "The Edit dialog is not open.".to_owned())?.remove_from_projects = value;
            Ok(())
        })),
    )?;
    let edit_remove_access = AgentAccess::DependsOnState { explanation: REMOVE_EXPLANATION };
    CommandDispatcher::register(
        app,
        Command::new(EDIT_REMOVE, "Remove").with_agent_access(edit_remove_access),
        Some(handler(service, |this, _, context| {
            this.check_may_change(context)?;
            let request = this.edit_removal_request()?;
            this.ask_removal(request, context)?;
            Ok(())
        })),
    )?;
    set_removal_needs(app, service, EDIT_REMOVE, |this, _| this.edit_removal_request());
    CommandDispatcher::register(
        app,
        Command::new(EDIT_CLOSE, "Close"),
        Some(handler(service, |this, _, _| {
            this.edit = None;
            Ok(())
        })),
    )?;
    Ok(())
}

/// The parameter of a command that names a configuration or platform.
const NAME_PARAMETERS_ONLY: &[CommandParameter] =
    &[CommandParameter { name: "name", description: "The name of the configuration or platform.", kind: ParameterKind::Text, is_required: true }];

/// Registers the start controls' commands and lists.
#[expect(clippy::too_many_lines, reason = "the start controls, their placeholders and their lists are registered together, which reads best in order")]
fn register_start_commands(app: &mut App, service: &Entity<ConfigurationService>) -> Result<(), RegistrationError> {
    CommandDispatcher::register(
        app,
        startup_item_command(),
        Some(handler(service, |this, arguments, context| match arguments.get(STARTUP_PROJECT_ARGUMENT) {
            Some(project) => this.choose_startup_project(project, context),
            None => this.toggle_startup_item_list(context),
        })),
    )?;
    CommandDispatcher::register(
        app,
        Command::new(CLOSE_STARTUP_ITEM_LIST, "Close Startup Item List"),
        Some(handler(service, |this, _, _| {
            if this.open_list == Some(ToolbarListKind::StartupItem) {
                this.open_list = None;
            }
            Ok(())
        })),
    )?;
    for command in [
        hot_reload_command(),
        linked_browsers_command(),
        Command::new(SELECT_WEB_BROWSER, "Web Browser"),
        Command::new(TOGGLE_SCRIPT_DEBUGGING, "Script Debugging"),
        Command::new(OPEN_LINKED_BROWSERS_DASHBOARD, "Linked Browsers Dashboard")
            .with_icon("linked-browsers-dashboard")
            .with_agent_access(AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&rustide_user_interface::RUN_PROGRAMS)])),
        Command::new(TOGGLE_LINKED_BROWSERS, "Enable Linked Browsers"),
        Command::new(TOGGLE_CSS_HOT_RELOAD, "Enable CSS Hot Reload"),
    ] {
        CommandDispatcher::register_placeholder(app, command)?;
    }
    CommandDispatcher::register(
        app,
        Command::new(START_LIST, "Start List"),
        Some(handler(service, |this, _, context| {
            if this.open_list == Some(ToolbarListKind::Start) {
                this.open_list = None;
            } else {
                if !this.can_open_start_lists(context) {
                    return Err("There is no open solution, or a build is running.".to_owned());
                }
                this.open_list = Some(ToolbarListKind::Start);
            }
            Ok(())
        })),
    )?;
    CommandDispatcher::register(
        app,
        Command::new(CLOSE_START_LIST, "Close Start List"),
        Some(handler(service, |this, _, _| {
            if this.open_list == Some(ToolbarListKind::Start) {
                this.open_list = None;
            }
            Ok(())
        })),
    )?;
    CommandDispatcher::register(
        app,
        Command::new(LINKED_BROWSERS_LIST, "Linked Browsers List"),
        Some(handler(service, |this, _, context| {
            if this.open_list == Some(ToolbarListKind::LinkedBrowsers) {
                this.open_list = None;
            } else {
                if !this.can_open_start_lists(context) {
                    return Err("There is no open solution, or a build is running.".to_owned());
                }
                this.open_list = Some(ToolbarListKind::LinkedBrowsers);
            }
            Ok(())
        })),
    )?;
    CommandDispatcher::register(
        app,
        Command::new(CLOSE_LINKED_BROWSERS_LIST, "Close Linked Browsers List"),
        Some(handler(service, |this, _, _| {
            if this.open_list == Some(ToolbarListKind::LinkedBrowsers) {
                this.open_list = None;
            }
            Ok(())
        })),
    )?;
    Ok(())
}

/// Sets the enablement of every command whose controls can be disabled.
fn set_enablements(app: &mut App, service: &Entity<ConfigurationService>) {
    let can_use: CommandEnablement = {
        let service = service.clone();
        Rc::new(move |enabled_app| service.read(enabled_app).can_use_debug_toolbar(enabled_app))
    };
    let can_choose_pair: CommandEnablement = {
        let service = service.clone();
        Rc::new(move |enabled_app| {
            let configuration = service.read(enabled_app);
            configuration.can_use_debug_toolbar(enabled_app) && !configuration.has_only_unloaded_projects
        })
    };
    for command in [SET_CONFIGURATION, SET_PLATFORM, CONFIGURATION_LIST, PLATFORM_LIST] {
        CommandDispatcher::set_enablement(app, command, Rc::clone(&can_choose_pair));
    }
    for command in [CONFIGURATION_MANAGER, CREATE_CONFIGURATION, RENAME_CONFIGURATION, REMOVE_CONFIGURATION, CREATE_PLATFORM, RENAME_PLATFORM, REMOVE_PLATFORM]
    {
        CommandDispatcher::set_enablement(app, command, Rc::clone(&can_use));
    }
    CommandDispatcher::set_enablement(app, SELECT_STARTUP_ITEM, can_use);
    let can_list: CommandEnablement = {
        let service = service.clone();
        Rc::new(move |enabled_app| service.read(enabled_app).can_open_start_lists(enabled_app))
    };
    for command in [REFRESH_LINKED_BROWSERS, START_LIST, LINKED_BROWSERS_LIST] {
        CommandDispatcher::set_enablement(app, command, Rc::clone(&can_list));
    }
    CommandDispatcher::set_enablement(app, HOT_RELOAD, Rc::new(|_| false));
}

/// Registers the states `build.configurations`, `build.configuration-manager` and `debug.startup-items`.
fn register_states(app: &mut App, service: &Entity<ConfigurationService>) -> Result<(), RegistrationError> {
    let shown = service.clone();
    StateRegistry::register(
        app,
        "build.configurations",
        "The configurations and platforms of the open solution in order, the active pair, whether the projects are still being evaluated for it, whether each of the two toolbar lists is open, and whether solution or project files have unsaved changes.",
        Rc::new(move |reader_app| shown.read(reader_app).configurations_state(reader_app)),
    )
    .map_err(|id| RegistrationError::DuplicateState { id })?;
    let listed = service.clone();
    StateRegistry::register_long(
        app,
        "build.configuration-manager",
        "The Configuration Manager: whether it is open; its grid rows in alphabetical order (those from firstRow on), each with the project's path, name, configuration, platform, Build check, Deploy check, and own names; the two active solution boxes with their choices; the selected project; any open dialog over it with its fields, lists, check boxes, messages and whether its buttons are enabled; and the open drop-down list of the dialog.",
        Rc::new(move |reader_app, part| listed.read(reader_app).manager_state(part, reader_app)),
    )
    .map_err(|id| RegistrationError::DuplicateState { id })?;
    let started = service.clone();
    StateRegistry::register_long(
        app,
        "debug.startup-items",
        "The startup item of the open solution: startupProject, the path of the project that Start starts, or null when none can be started or a launch profile is chosen (see debug.launch-profiles); whether the item's list is open; and the projects that can be started in alphabetical order (those from firstItem on out of itemCount), each with its project path, name, label as the list shows it and whether it is the chosen one.",
        Rc::new(move |reader_app, part| started.read(reader_app).startup_items_state(part, reader_app)),
    )
    .map_err(|id| RegistrationError::DuplicateState { id })
}

/// Registers the debug toolbar group of the main toolbar.
fn register_toolbar(app: &mut App, service: &Entity<ConfigurationService>) -> Result<(), RegistrationError> {
    let shown = service.clone();
    register_toolbar_group(
        app,
        ToolbarGroup { id: "build.debug", place: GroupPlace::new(400), items: Rc::new(move |drawn_app: &App| toolbar_items(&shown, drawn_app)) },
    )?;
    register_session_boxes(app, service)
}

/// Returns the controls of the debug toolbar group, left to right (BUILDCONFIG-001, STARTBAR-001).
fn toolbar_items(service: &Entity<ConfigurationService>, app: &App) -> Vec<ToolbarItem> {
    let state = service.read(app);
    let metrics = ActiveTheme::of(app).metrics;
    let model = state.model.as_ref();
    let configuration_text = model.map_or_else(String::new, |model| model.active_configuration.clone());
    let platform_text = model.map_or_else(String::new, |model| model.active_platform.clone());
    let is_configuration_open = state.open_list == Some(ToolbarListKind::Configuration);
    let is_platform_open = state.open_list == Some(ToolbarListKind::Platform);
    let is_start_open = state.open_list == Some(ToolbarListKind::Start);
    let is_linked_open = state.open_list == Some(ToolbarListKind::LinkedBrowsers);
    let configuration_box = ToolbarDropDownBox::new(SET_CONFIGURATION, configuration_text, "Solution Configurations", metrics.configuration_box_width)
        .open_when(is_configuration_open)
        .opening(Rc::clone(&state.bounds.configuration), open_list_command(CONFIGURATION_LIST));
    let platform_box = ToolbarDropDownBox::new(SET_PLATFORM, platform_text, "Solution Platforms", metrics.platform_box_width)
        .open_when(is_platform_open)
        .with_left_margin(metrics.debug_toolbar_box_gap)
        .opening(Rc::clone(&state.bounds.platform), open_list_command(PLATFORM_LIST));
    let mut startup_item = ToolbarButton::new(SELECT_STARTUP_ITEM, "gear", "Startup Item")
        .with_text_maximum_width(metrics.startup_item_label_maximum_width)
        .with_drop_down_command(SELECT_STARTUP_ITEM)
        .drop_down_open(state.open_list == Some(ToolbarListKind::StartupItem))
        .with_row_height()
        .with_left_margin(metrics.debug_toolbar_box_gap)
        .recording_bounds(Rc::clone(&state.bounds.startup));
    if let Some(text) = state.startup_item_text(app) {
        startup_item = startup_item.with_text(text);
    }
    let start_rows = start_list_menu_rows(state, app);
    let start_label = CommandDispatcher::label(app, START);
    let start = ToolbarButton::new(START, "start", start_tooltip(state, app, format!("{start_label} (F5)")))
        .with_text(start_label)
        .with_drop_down_menu(START_LIST, start_rows)
        .drop_down_open(is_start_open)
        .with_row_height()
        .recording_bounds(Rc::clone(&state.bounds.start));
    let start_without_debugging =
        ToolbarButton::new(START_WITHOUT_DEBUGGING, "start-without-debugging", start_tooltip(state, app, "Start Without Debugging (Ctrl+F5)".to_owned()))
            .with_row_height()
            .recording_bounds(Rc::clone(&state.bounds.start_without_debugging));
    let hot_reload = ToolbarButton::new(HOT_RELOAD, "hot-reload", "Hot Reload (Alt+F10)")
        .with_disabled_icon("hot-reload-disabled")
        .with_drop_down_command(HOT_RELOAD)
        .with_row_height()
        .recording_bounds(Rc::clone(&state.bounds.hot_reload));
    let linked_rows = linked_browsers_menu_rows(state);
    let linked_browsers = ToolbarButton::new(REFRESH_LINKED_BROWSERS, "refresh", linked_browsers_tooltip(&state.start_settings))
        .with_tooltip_line_height(metrics.tooltip_line_height)
        .with_drop_down_menu(LINKED_BROWSERS_LIST, linked_rows)
        .drop_down_open(is_linked_open)
        .with_row_height()
        .recording_bounds(Rc::clone(&state.bounds.linked_browsers));
    vec![
        ToolbarItem::DropDownBox(configuration_box),
        ToolbarItem::DropDownBox(platform_box),
        ToolbarItem::Button(startup_item),
        ToolbarItem::Button(start),
        ToolbarItem::Button(start_without_debugging),
        ToolbarItem::Button(hot_reload),
        ToolbarItem::Button(linked_browsers),
    ]
}

/// Returns the tooltip of a button that starts: `usual`, or why it is disabled when the chosen launch profile starts nothing (REFS-046).
fn start_tooltip(state: &ConfigurationService, app: &App, usual: String) -> String {
    state.startup_problem(app).unwrap_or(usual)
}

/// Returns the opener of the list of a box, which runs `command`.
pub(crate) fn open_list_command(command: CommandId) -> impl Fn(&mut gpui::Window, &mut App) + 'static {
    move |_, app| {
        let outcome = CommandDispatcher::run(command, &CommandArguments::default(), app);
        tracing::debug!(%command, ?outcome, "debug toolbar list clicked");
    }
}

/// Returns the tooltip of the linked browsers button, of two lines (STARTBAR-005).
fn linked_browsers_tooltip(settings: &StartSettings) -> SharedString {
    let state = if settings.is_linked_browsers_enabled { "Enabled" } else { "Disabled" };
    let hint = if settings.is_linked_browsers_enabled {
        "Open or refresh your project in a browser to refresh the linked browsers."
    } else {
        "Turn Linked Browsers on, then open or refresh your project in a browser to connect."
    };
    format!("Linked Browsers - {state}\n{hint}").into()
}

/// Returns the rows of Start's list as the menu state lists them (STARTBAR-021, DEBUGRUN-012).
fn start_list_menu_rows(state: &ConfigurationService, app: &App) -> Vec<MenuItem> {
    let mut rows = vec![MenuItem::Command(START), MenuItem::Separator];
    if state.has_web_project(app) {
        rows.push(MenuItem::CommandRow(MenuCommandRow::new(SELECT_WEB_BROWSER).with_label("Web Browser")));
        rows.push(MenuItem::CommandRow(MenuCommandRow::new(TOGGLE_SCRIPT_DEBUGGING).with_label("Script Debugging")));
    }
    if DebugService::phase(app).is_session() {
        rows.push(MenuItem::Command(DEBUG_PROPERTIES));
    }
    rows.push(MenuItem::Command(CONFIGURE_STARTUP_PROJECTS));
    rows
}

/// Returns the rows of the linked browsers list as the menu state lists them (STARTBAR-031).
fn linked_browsers_menu_rows(state: &ConfigurationService) -> Vec<MenuItem> {
    let is_enabled = state.start_settings.is_linked_browsers_enabled;
    let refresh = MenuCommandRow::new(REFRESH_LINKED_BROWSERS).with_label("Refresh Linked Browsers").available_when(is_enabled);
    let toggle_label = if is_enabled { "Disable Linked Browsers" } else { "Enable Linked Browsers" };
    let mut css =
        MenuCommandRow::new(TOGGLE_CSS_HOT_RELOAD).with_label("Enable CSS Hot Reload").with_check_mark(state.start_settings.is_css_hot_reload_enabled);
    css = css.available_when(is_enabled);
    vec![
        MenuItem::CommandRow(refresh),
        MenuItem::Separator,
        MenuItem::CommandRow(MenuCommandRow::new(OPEN_LINKED_BROWSERS_DASHBOARD)),
        MenuItem::CommandRow(MenuCommandRow::new(TOGGLE_LINKED_BROWSERS).with_own_label(toggle_label.to_owned())),
        MenuItem::CommandRow(css),
    ]
}

/// Returns a handler that runs `work` on the service entity.
fn handler<F>(service: &Entity<ConfigurationService>, work: F) -> CommandHandler
where
    F: Fn(&mut ConfigurationService, &CommandArguments, &mut Context<'_, ConfigurationService>) -> Result<(), String> + 'static,
{
    let entity = service.clone();
    Rc::new(move |arguments, handler_app| ConfigurationService::update_command(&entity, handler_app, |this, context| work(this, arguments, context)))
}

/// Returns the id of the grid column that `text` names, or why it names none.
fn grid_column(text: &str) -> Result<&'static str, String> {
    let lower = text.trim().to_ascii_lowercase();
    GRID_COLUMNS
        .iter()
        .find(|known| **known == lower)
        .copied()
        .ok_or_else(|| format!("\"{text}\" is not a column; write project, configuration, platform, build or deploy."))
}

/// Parses a boolean command argument.
pub(crate) fn parse_bool(text: &str) -> Result<bool, String> {
    match text.trim().to_ascii_lowercase().as_str() {
        "true" => Ok(true),
        "false" => Ok(false),
        _ => Err(format!("\"{text}\" is neither true nor false.")),
    }
}

impl ConfigurationService {
    /// Asks the user before removing a configuration or platform (BUILDCONFIG-046), and removes it when the answer is Remove.
    fn ask_removal(&mut self, request: RemovalRequest, context: &mut Context<'_, Self>) -> Result<(), String> {
        let Some(model) = &self.model else { return Err("There is no open solution.".to_owned()) };
        let mut trial = model.clone();
        remove_requested(&mut trial, &request)?;
        // An agent gets no question about what it may not do (BUILDCONFIG-065).
        check_change(&FileAccess::now(context), &self.project_destinations, model, &trial)?;
        let entity = context.entity();
        let origin = CommandDispatcher::origin(context);
        let title = match request.kind {
            EditKind::Configurations => "Remove Configuration",
            EditKind::Platforms => "Remove Platform",
        };
        let kind_word = match request.kind {
            EditKind::Configurations => "configuration",
            EditKind::Platforms => "platform",
        };
        let owner = match &request.target {
            None => "the solution".to_owned(),
            Some(path) => model.project(path).map_or_else(|| path.display().to_string(), |project| project.name.clone()),
        };
        let text = format!("Remove the {kind_word} \"{}\" from {owner}? Project settings that use it can be lost.", request.name);
        let question = Question {
            kind: if is_other_pair(model, &trial) { REMOVE_ACTIVE_NAME_KIND } else { REMOVE_NAME_KIND },
            origin,
            title: title.into(),
            text: text.into(),
            items: vec![QuestionItem::new(format!("{kind_word}: {}", request.name))],
            note: None,
            labels: vec![("remove", "Remove".into()), ("cancel", "Cancel".into())],
        };
        let (checking_entity, checked_request) = (entity.clone(), request.clone());
        let check = move |answer, check_app: &mut App| {
            if answer == REMOVE_ANSWER.id { checking_entity.read(check_app).check_removal(&checked_request, check_app) } else { Ok(()) }
        };
        let answered = move |answer, answer_app: &mut App| {
            if answer == REMOVE_ANSWER.id
                && let Err(reason) = Self::update_command(&entity, answer_app, |this, removal_context| this.remove_now(&request, removal_context))
            {
                StatusMessage::set(answer_app, reason);
            }
        };
        QuestionService::ask_with_check(context, question, check, answered).map(drop).map_err(|error| error.to_string())
    }

    /// Checks that Remove can be answered now, so that the question stays open otherwise: no build runs and nothing is debugged (BUILD-031), and whoever counts
    /// as answering may change the files that hold what `request` names (BUILDCONFIG-066). What can no longer be removed is no matter for this check: carrying
    /// out the answer finds that.
    ///
    /// # Errors
    ///
    /// Returns what goes on, or which files are not the agent's to change and why.
    fn check_removal(&self, request: &RemovalRequest, app: &App) -> Result<(), String> {
        let Some(model) = &self.model else { return Ok(()) };
        self.check_may_change(app)?;
        let mut trial = model.clone();
        if remove_requested(&mut trial, request).is_err() {
            return Ok(());
        }
        check_change(&FileAccess::now(app), &self.project_destinations, model, &trial)?;
        // The name can have become the active one while the question was open.
        check_pair_change(model, &trial, app)
    }

    /// Removes a configuration or platform after the question was answered Remove. The access is checked here as well, since the facts can change while a
    /// question is open (QUESTION-022).
    fn remove_now(&mut self, request: &RemovalRequest, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.change_model(context, |model| remove_requested(model, request))?;
        self.normalize_edit();
        Ok(())
    }
}

/// Takes out of `model` the configuration or platform that `request` names.
fn remove_requested(model: &mut ConfigurationModel, request: &RemovalRequest) -> Result<(), String> {
    match request.kind {
        EditKind::Configurations => model.remove_configuration(request.target.as_deref(), &request.name, request.remove_from_projects),
        EditKind::Platforms => model.remove_platform(request.target.as_deref(), &request.name, request.remove_from_projects),
    }
}

#[cfg(test)]
#[path = "../tests/unit/configuration_service.rs"]
mod tests;
