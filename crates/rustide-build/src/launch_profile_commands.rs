//! The commands and the state of the startup choice and the launch profiles (REFS-058 to REFS-060, REFS-065).

use std::{path::Path, rc::Rc};

use gpui::{App, Context, Entity};
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandId, CommandParameter, ParameterKind, PermissionNeed};
use rustide_platform::is_same_path;
use rustide_user_interface::{CommandDispatcher, DELETE_FILES, RUN_PROGRAMS, RegistrationError, StatePart, StateRegistry};
use rustide_workspace::{LaunchAction, LaunchProfile, LaunchProfileChange, LaunchProfileKey, LaunchProject, StartupChoice};
use serde_json::{Value, json};

use crate::{
    build_menu::RUNS_PROGRAMS,
    configuration_service::{ConfigurationService, parse_bool},
    startup_candidate::StartupCandidate,
};

/// Says which of the three ways to say what is started is on.
const SET_STARTUP_CHOICE: CommandId = CommandId::new("debug.set-startup-choice");
/// Makes a launch profile the startup item.
pub(crate) const SELECT_LAUNCH_PROFILE: CommandId = CommandId::new("debug.select-launch-profile");
/// Adds a launch profile.
const NEW_LAUNCH_PROFILE: CommandId = CommandId::new("debug.new-launch-profile");
/// Adds a copy of a launch profile.
const COPY_LAUNCH_PROFILE: CommandId = CommandId::new("debug.copy-launch-profile");
/// Renames a launch profile.
const RENAME_LAUNCH_PROFILE: CommandId = CommandId::new("debug.rename-launch-profile");
/// Deletes a launch profile.
const DELETE_LAUNCH_PROFILE: CommandId = CommandId::new("debug.delete-launch-profile");
/// Moves a launch profile to the file that is shared, or out of it.
const SHARE_LAUNCH_PROFILE: CommandId = CommandId::new("debug.share-launch-profile");
/// Says how a launch profile starts a project.
const SET_LAUNCH_ACTION: CommandId = CommandId::new("debug.set-launch-action");
/// Changes the order in which a launch profile starts its projects.
const MOVE_LAUNCH_PROJECT: CommandId = CommandId::new("debug.move-launch-project");

/// The argument that names a profile.
pub(crate) const PROFILE_ARGUMENT: &str = "profile";
/// The argument that says in which file a profile is.
pub(crate) const SHARED_ARGUMENT: &str = "shared";

/// The word for the project of the current selection.
pub(crate) const CURRENT_SELECTION: &str = "current-selection";
/// The word for a single startup project.
pub(crate) const SINGLE: &str = "single";
/// The word for a launch profile.
pub(crate) const MULTIPLE: &str = "multiple";

/// The words for how a profile starts a project.
pub(crate) const ACTIONS: [(&str, Option<LaunchAction>); 3] =
    [("none", None), ("start", Some(LaunchAction::Start)), ("start-without-debugging", Some(LaunchAction::StartWithoutDebugging))];

/// What an agent needs to delete a profile.
const DELETES_PROFILES: AgentAccess = AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&RUN_PROGRAMS), PermissionNeed::Always(&DELETE_FILES)]);

/// Returns a parameter that is a text.
pub(crate) const fn text_parameter(name: &'static str, description: &'static str, is_required: bool) -> CommandParameter {
    CommandParameter { name, description, kind: ParameterKind::Text, is_required }
}

/// The parameter that names a profile.
pub(crate) const PROFILE: CommandParameter = text_parameter(PROFILE_ARGUMENT, "The name of the launch profile.", true);
/// The parameter that says in which file a profile is.
pub(crate) const SHARED: CommandParameter = text_parameter(
    SHARED_ARGUMENT,
    "true for the profile in the shared file, false for the one in the user's own; needed only when both have the name.",
    false,
);
/// The parameter that names one of the three ways to say what is started.
pub(crate) const CHOICE_PARAMETERS: &[CommandParameter] = &[text_parameter(
    "choice",
    "current-selection for the project of the item selected in Solution Explorer, single for the startup project, multiple for a launch profile.",
    true,
)];
/// The parameter that names a project.
pub(crate) const PROJECT: CommandParameter =
    CommandParameter { name: "project", description: "The absolute path of the project file.", kind: ParameterKind::Path, is_required: true };

/// The commands that change profiles, each with its label, its parameters and what makes the change of its arguments.
const CHANGES: [(CommandId, &str, &[CommandParameter], ChangeMaker); 7] = [
    (
        NEW_LAUNCH_PROFILE,
        "New Launch Profile",
        &[
            text_parameter("name", "The name of the new profile; left out for \"New Profile\" with a number if that is taken.", false),
            text_parameter(SHARED_ARGUMENT, "true to put it into the file that is shared with others; false or left out for the user's own.", false),
        ],
        |_, arguments, _| {
            Ok(LaunchProfileChange::Create { name: arguments.get("name").map(str::to_owned), is_shared: shared_in(arguments)?.unwrap_or_default() })
        },
    ),
    (
        COPY_LAUNCH_PROFILE,
        "Copy Launch Profile",
        &[PROFILE, SHARED, text_parameter("name", "The name of the copy; left out for the name of the original with a number.", false)],
        |service, arguments, app| {
            Ok(LaunchProfileChange::Copy { profile: service.profile_in(arguments, app)?, name: arguments.get("name").map(str::to_owned) })
        },
    ),
    (RENAME_LAUNCH_PROFILE, "Rename Launch Profile", &[PROFILE, SHARED, text_parameter("newName", "The new name.", true)], |service, arguments, app| {
        Ok(LaunchProfileChange::Rename { profile: service.profile_in(arguments, app)?, new_name: required(arguments, "newName")?.to_owned() })
    }),
    (DELETE_LAUNCH_PROFILE, "Delete Launch Profile", &[PROFILE, SHARED], |service, arguments, app| {
        Ok(LaunchProfileChange::Delete { profile: service.profile_in(arguments, app)? })
    }),
    (
        SHARE_LAUNCH_PROFILE,
        "Share Launch Profile",
        &[PROFILE, text_parameter("isShared", "true to put it into the file that is shared with others, false for the user's own.", true)],
        |service, arguments, app| {
            let is_shared = parse_bool(required(arguments, "isShared")?)?;
            // Of two with the name, the one that is still in the other file is meant.
            let name = required(arguments, PROFILE_ARGUMENT)?;
            let profiles = service.profiles.read(app);
            let found = profiles.resolve(name, Some(!is_shared)).or_else(|_| profiles.resolve(name, None))?;
            Ok(LaunchProfileChange::Share { profile: found.key.clone(), is_shared })
        },
    ),
    (
        SET_LAUNCH_ACTION,
        "Set Launch Action",
        &[PROFILE, SHARED, PROJECT, text_parameter("action", "none, start (with the debugger) or start-without-debugging.", true)],
        |service, arguments, app| {
            let profile = service.profile_in(arguments, app)?;
            let action = action_in(arguments)?;
            Ok(LaunchProfileChange::SetAction { profile, project: service.project_in(arguments)?.path.clone(), action })
        },
    ),
    (
        MOVE_LAUNCH_PROJECT,
        "Move Launch Project",
        &[PROFILE, SHARED, PROJECT, text_parameter("position", "The place of the project in the order of starting, the first being 1.", true)],
        |service, arguments, app| {
            let profile = service.profile_in(arguments, app)?;
            let written = required(arguments, "position")?;
            let position = written.trim().parse().map_err(|_| format!("\"{written}\" is no position; write a number, the first being 1."))?;
            Ok(LaunchProfileChange::Move { profile, project: service.project_in(arguments)?.path.clone(), position })
        },
    ),
];

/// Makes the change that a command stands for of its arguments, or says as a sentence why there is none.
type ChangeMaker = fn(&ConfigurationService, &CommandArguments, &App) -> Result<LaunchProfileChange, String>;

impl ConfigurationService {
    /// Returns the launch profile that is started, if one is chosen and there (REFS-058).
    pub(crate) fn chosen_profile<'app>(&self, app: &'app App) -> Option<&'app LaunchProfile> {
        match &self.startup.choice {
            StartupChoice::Profile(key) => self.model.as_ref().and_then(|_| self.profiles.read(app).find(key)),
            StartupChoice::Single | StartupChoice::CurrentSelection => None,
        }
    }

    /// Returns the projects that `profile` starts and the solution has, in the order of starting (REFS-047).
    pub(crate) fn projects_of<'service>(&'service self, profile: &LaunchProfile) -> Vec<(&'service StartupCandidate, LaunchAction)> {
        profile.projects.iter().filter_map(|project| self.candidate_at(&project.path).map(|candidate| (candidate, project.action))).collect()
    }

    /// Returns why the chosen profile cannot be started at all, as a sentence, if so (REFS-046).
    pub(crate) fn startup_problem(&self, app: &App) -> Option<String> {
        let profile = self.chosen_profile(app).filter(|profile| self.projects_of(profile).is_empty())?;
        Some(format!("The launch profile \"{}\" has no action for any project of the solution, so it starts nothing.", profile.key.name))
    }

    /// Returns the profile that `arguments` name.
    ///
    /// # Errors
    ///
    /// Returns, as a sentence, why none is named.
    fn profile_in(&self, arguments: &CommandArguments, app: &App) -> Result<LaunchProfileKey, String> {
        let found = self.profiles.read(app).resolve(required(arguments, PROFILE_ARGUMENT)?, shared_in(arguments)?)?;
        Ok(found.key.clone())
    }

    /// Returns the project of the solution that `arguments` name.
    ///
    /// # Errors
    ///
    /// Returns, as a sentence, that there is none.
    fn project_in(&self, arguments: &CommandArguments) -> Result<&StartupCandidate, String> {
        let path = required(arguments, "project")?;
        self.candidate_at(Path::new(path)).ok_or_else(|| format!("The open solution has no project at {path}."))
    }

    /// Checks that what is started can be changed now (REFS-059).
    ///
    /// # Errors
    ///
    /// Returns, as a sentence, why not.
    pub(crate) fn check_may_change_startup(&self, app: &App) -> Result<(), String> {
        if self.model.is_none() {
            return Err("There is no open solution.".to_owned());
        }
        if !self.can_use_debug_toolbar(app) {
            return Err("What is started cannot be changed while a build runs or a program is debugged.".to_owned());
        }
        Ok(())
    }

    /// Makes the choice that `arguments` name, and returns the number of the change if a profile is made for it (REFS-043).
    ///
    /// # Errors
    ///
    /// Returns, as a sentence, why it is not made.
    fn set_startup_choice(&mut self, arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<Option<u64>, String> {
        self.check_may_change_startup(context)?;
        match required(arguments, "choice")? {
            SINGLE => self.choose(StartupChoice::Single),
            CURRENT_SELECTION => self.choose(StartupChoice::CurrentSelection),
            MULTIPLE => {
                let profiles = self.profiles.read(context);
                let last = self.startup.last_profile.as_ref().and_then(|key| profiles.find(key));
                let Some(key) = last.or_else(|| profiles.choosable().next()).map(|profile| profile.key.clone()) else {
                    let change = LaunchProfileChange::Create { name: None, is_shared: false };
                    let number = self.profiles.update(context, |service, service_context| service.request(change, service_context))?;
                    self.startup.awaited = Some(number);
                    return Ok(Some(number));
                };
                self.choose(StartupChoice::Profile(key));
            }
            other => return Err(format!("\"{other}\" is no startup choice; write {CURRENT_SELECTION}, {SINGLE} or {MULTIPLE}.")),
        }
        Ok(None)
    }

    /// Returns the state `debug.launch-profiles` with the part `part` of the profiles (REFS-060).
    fn launch_profiles_state(&self, part: StatePart, app: &App) -> Value {
        let service = self.profiles.read(app);
        let chosen = self.chosen_profile(app).map(|profile| &profile.key);
        let choice = match &self.startup.choice {
            StartupChoice::Single => SINGLE,
            StartupChoice::CurrentSelection => CURRENT_SELECTION,
            StartupChoice::Profile(_) => MULTIPLE,
        };
        let listed = part.read_items(service.all().skip(part.start()).map(|profile| {
            json!({
                "name": profile.key.name,
                "isShared": profile.key.is_shared,
                "isDuplicate": profile.is_duplicate,
                "isChosen": !profile.is_duplicate && chosen == Some(&profile.key),
                "projects": profile.projects.iter().map(|project| self.launch_project_state(project)).collect::<Vec<Value>>(),
            })
        }));
        json!({
            "choice": choice,
            "chosenProfile": chosen.map(|key| json!({ "name": key.name, "isShared": key.is_shared })),
            "problem": self.startup_problem(app),
            "fileProblems": service.problems(),
            "changes": service.changes_state(),
            "profileCount": service.all().count(),
            "firstProfile": part.start(),
            "profiles": listed,
        })
    }

    /// Returns `project` of a profile as state.
    fn launch_project_state(&self, project: &LaunchProject) -> Value {
        let candidate = self.candidate_at(&project.path);
        let name = candidate.map_or_else(|| project.path.file_stem().unwrap_or_default().to_string_lossy().into_owned(), |known| known.name.clone());
        let action = ACTIONS.into_iter().find(|(_, action)| *action == Some(project.action)).map(|(word, _)| word);
        json!({ "path": project.path.to_string_lossy(), "name": name, "action": action, "isInSolution": candidate.is_some() })
    }

    /// Returns the project of the solution at `path`.
    pub(crate) fn candidate_at(&self, path: &Path) -> Option<&StartupCandidate> {
        self.startup_candidates.iter().find(|candidate| is_same_path(&candidate.path, path))
    }
}

/// Returns the argument `name`.
///
/// # Errors
///
/// Returns, as a sentence, that it is missing.
pub(crate) fn required<'arguments>(arguments: &'arguments CommandArguments, name: &str) -> Result<&'arguments str, String> {
    arguments.get(name).ok_or_else(|| format!("The argument \"{name}\" is missing."))
}

/// Returns what the arguments say about the file of a profile, if they do.
///
/// # Errors
///
/// Returns, as a sentence, that it is neither true nor false.
pub(crate) fn shared_in(arguments: &CommandArguments) -> Result<Option<bool>, String> {
    arguments.get(SHARED_ARGUMENT).map(parse_bool).transpose()
}

/// Returns the action that the arguments name, or `None` when they say that the project is not started.
///
/// # Errors
///
/// Returns, as a sentence, that they name none.
pub(crate) fn action_in(arguments: &CommandArguments) -> Result<Option<LaunchAction>, String> {
    let word = required(arguments, "action")?;
    let action = ACTIONS.into_iter().find(|(known, _)| *known == word).map(|(_, action)| action);
    action.ok_or_else(|| format!("\"{word}\" is no action; write none, start or start-without-debugging."))
}

/// Adds the commands of the startup choice and the launch profiles, and their state, to `app`, for what `service` starts.
///
/// # Errors
///
/// Returns a [`RegistrationError`] when one of them is registered already.
pub(crate) fn register_launch_profiles(app: &mut App, service: &Entity<ConfigurationService>) -> Result<(), RegistrationError> {
    let choosing = service.clone();
    let choice = Command::new(SET_STARTUP_CHOICE, "Set Startup Choice").with_parameters(CHOICE_PARAMETERS).with_agent_access(RUNS_PROGRAMS);
    CommandDispatcher::register_maybe_starting(
        app,
        choice,
        Rc::new(move |arguments, handler_app| {
            choosing.update(handler_app, |this, context| {
                let number = this.set_startup_choice(arguments, context);
                ConfigurationService::show_startup_change(context);
                number
            })
        }),
    )?;
    let selecting = service.clone();
    CommandDispatcher::register(
        app,
        Command::new(SELECT_LAUNCH_PROFILE, "Select Launch Profile").with_parameters(&[PROFILE, SHARED]).with_agent_access(RUNS_PROGRAMS),
        Some(Rc::new(move |arguments, handler_app| {
            selecting.update(handler_app, |this, context| {
                this.check_may_change_startup(context)?;
                let key = this.profile_in(arguments, context)?;
                this.choose(StartupChoice::Profile(key));
                ConfigurationService::show_startup_change(context);
                Ok(())
            })
        })),
    )?;
    for (id, label, parameters, make_change) in CHANGES {
        let changing = service.clone();
        let access = if id == DELETE_LAUNCH_PROFILE { DELETES_PROFILES } else { RUNS_PROGRAMS };
        CommandDispatcher::register_starting(
            app,
            Command::new(id, label).with_parameters(parameters).with_agent_access(access),
            Rc::new(move |arguments, handler_app| {
                let (change, profiles) = {
                    let of_command = changing.read(handler_app);
                    of_command.check_may_change_startup(handler_app)?;
                    (make_change(of_command, arguments, handler_app)?, of_command.profiles.clone())
                };
                profiles.update(handler_app, |profile_service, context| profile_service.request(change, context))
            }),
        )?;
    }
    let ids = CHANGES.iter().map(|(id, ..)| *id).chain([SET_STARTUP_CHOICE, SELECT_LAUNCH_PROFILE]);
    for id in ids {
        let enabling = service.clone();
        CommandDispatcher::set_enablement(app, id, Rc::new(move |enabled_app| enabling.read(enabled_app).can_use_debug_toolbar(enabled_app)));
    }
    let told = service.clone();
    StateRegistry::register_long(
        app,
        "debug.launch-profiles",
        "What Start starts and the launch profiles of the open solution: the startup choice (current-selection, single or multiple); the chosen profile, or null when none is started; why it cannot be started, or null; a sentence for each of the two files that cannot be read; the last 20 changes, the newest first, each with its number, its state (writing, succeeded or failed) and the reason of a failure; and the profiles, those of the shared file first (those from firstProfile on out of profileCount), each with its name, whether it is shared, whether it is a duplicate that nothing can choose, whether it is the chosen one, and its projects in the order of starting with path, name, action (start or start-without-debugging) and whether the solution has them.",
        Rc::new(move |reader_app, part| told.read(reader_app).launch_profiles_state(part, reader_app)),
    )
    .map_err(|id| RegistrationError::DuplicateState { id })
}
