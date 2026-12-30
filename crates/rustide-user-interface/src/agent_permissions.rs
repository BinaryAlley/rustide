//! The [`AgentPermissions`] type, and the permissions that commands of several features need when an AI agent runs them (ADR 0006, MCPOPTIONS-022).

use std::{collections::BTreeSet, path::Path};

use async_channel::Receiver;
use gpui::{App, Global, Task};
use rustide_commands::{AgentAccess, AgentPermission, CommandError, CommandOrigin, Guarded, ReadingNeeds};
use rustide_workspace::SettingsFile;
use serde_json::{Value, json};

use crate::{
    AgentPermissionEntry, CommandDispatcher, FileAccess, GroupPlace, QuestionService, Setting, SettingsRegistry, agent_refusal,
    command_dispatcher::check_permissions,
    file_access::{WITHHELD_OUTSIDE, WITHHELD_TEXT},
    text_part::WITHHELD_SEARCH,
};

/// The main switch: whether AI agents can work in Rustide at all (MCPOPTIONS-011).
pub(crate) const MCP_ENABLED: Setting<bool> = Setting {
    name: "mcp.enabled",
    default: false,
    description: "Whether AI agents can work in Rustide through MCP. While this is off, every permission for agents is off too.",
};

/// What the name of each permission's setting begins with. Only settings with such a name are closed to agents (MCPOPTIONS-051).
const SETTING_PREFIX: &str = "mcp.allow-";

/// The groups of the page Dangerous Actions that Rustide has itself, in their order (MCPOPTIONS-022). Others follow, sorted by name.
const GROUPS: [&str; 4] = ["Your Files", "Git", "Programs", "Rustide"];

/// Throwing away work that is not saved or not committed.
pub const DISCARD_UNSAVED_WORK: AgentPermission = AgentPermission {
    name: "Discard Unsaved Work",
    description: "Agents may throw away work that is not saved or not committed: close documents without saving them, undo changes to files, delete stashes, and clear text such as the build output. Nothing brings it back.",
};

/// Deleting and replacing files, and throwing away what documents keep nowhere else, such as snapshots of memory (MEMPROF-142).
pub const DELETE_FILES: AgentPermission = AgentPermission {
    name: "Delete Files",
    description: "Agents may delete files and folders, replace a file with another one, remove projects and build configurations, and throw away snapshots of the memory of programs. Rustide cannot bring them back.",
};

/// Renaming and moving files.
pub const RENAME_AND_MOVE_FILES: AgentPermission = AgentPermission {
    name: "Rename and Move Files",
    description: "Agents may rename and move files, folders and projects, and take files out of a project. Nothing is deleted, but Rustide cannot undo it, and code that uses the old names may stop working.",
};

/// Changing files that are not open.
pub const CHANGE_CLOSED_FILES: AgentPermission = AgentPermission {
    name: "Change Closed Files",
    description: "Agents may replace text in files that are not open, many at once, without showing them to you. Rustide can take this back only until it is closed.",
};

/// Sending something to a server.
pub const PUSH: AgentPermission = AgentPermission {
    name: "Push",
    description: "Agents may send commits, branches and tags to a server, and replace or delete what is there. Other people can see it at once, and you may not be able to take it back.",
};

/// Opening a solution, project, folder or workspace, which can run commands that it names, and closing one, which an agent could not open again.
pub const OPEN_SOLUTIONS: AgentPermission = AgentPermission {
    name: "Open Solutions",
    description: "Agents may open and close solutions, projects and folders, also ones you have never seen. A solution decides what runs on this computer when it is opened, built or started. Switch this on only if you trust the folders your agents may use.",
};

/// Starting programs, which includes building and testing, and acting on running ones, as the Memory Profiler does (MEMPROF-142).
pub const RUN_PROGRAMS: AgentPermission = AgentPermission {
    name: "Run Programs",
    description: "Agents may build, run, test and debug, install packages, open a terminal and open web addresses. They may also attach to your running programs, take snapshots of their memory and make them collect garbage, which stops them for a while, and end them. A program can do everything you can do on this computer, even what the other switches on this page forbid. Switch this on only if you trust the agent and the solution.",
};

/// Reading what a debugged program writes (DEBUGRUN-082), which programs run, and what is in their memory (MEMPROF-143).
pub const READ_PROGRAM_OUTPUT: AgentPermission = AgentPermission {
    name: "Read Program Output",
    description: "Agents may read what a program writes while it is debugged, which programs run on this computer, and which types and objects are in the memory of a program. That can hold passwords and other private text, and tells what you work on.",
};

/// Reading the values of fields, the texts of strings and the elements of arrays in the memory of a program, and what is worked out from them (MEMPROF-144).
pub const READ_PROGRAM_MEMORY: AgentPermission = AgentPermission {
    name: "Read Program Memory",
    description: "Agents may read the texts and values that a snapshot with contents holds of the memory of a program, and save them to a file. That can be anything the program works with, such as passwords, keys and the data of people.",
};

/// Closing the program the user works in.
pub const EXIT_RUSTIDE: AgentPermission = AgentPermission {
    name: "Exit Rustide",
    description: "Agents may close Rustide while you are working in it. This also stops what is still running, such as a build.",
};

/// Bringing what is on the clipboard into Rustide (MCPOPTIONS-060).
pub const READ_THE_CLIPBOARD: AgentPermission = AgentPermission {
    name: "Read the Clipboard",
    description: "Agents may read and paste what you copied, also in other programs. That can be private, such as a password.",
};

/// The permissions that Rustide has itself, with their places on the page. One whose description grows gets a setting with a new name, so that it is off for
/// everyone until the user switches it on again. The old name must never be used again (MCPOPTIONS-037).
const ENTRIES: [AgentPermissionEntry; 11] = [
    entry(DISCARD_UNSAVED_WORK, "Your Files", 100, "mcp.allow-discard-unsaved-work", "throw away work you have not saved or committed"),
    entry(DELETE_FILES, "Your Files", 200, "mcp.allow-delete-files-and-snapshots", "delete and replace files and projects, and throw away memory snapshots"),
    entry(RENAME_AND_MOVE_FILES, "Your Files", 300, "mcp.allow-rename-and-move-files", "rename and move files and projects"),
    entry(CHANGE_CLOSED_FILES, "Your Files", 400, "mcp.allow-change-closed-files", "replace text in many files that are not open"),
    entry(PUSH, "Git", 200, "mcp.allow-push", "send your work to a server, where others see it, and delete what is there"),
    entry(OPEN_SOLUTIONS, "Programs", 100, "mcp.allow-open-solutions", "open and close solutions, which can run programs on this computer"),
    entry(RUN_PROGRAMS, "Programs", 200, "mcp.allow-run-and-profile-programs", "run any program on this computer, with everything you are allowed to do"),
    entry(
        READ_PROGRAM_OUTPUT,
        "Programs",
        300,
        "mcp.allow-read-program-contents",
        "read what a debugged program writes, such as a password, which programs run, and what is in their memory",
    ),
    entry(
        READ_PROGRAM_MEMORY,
        "Programs",
        400,
        "mcp.allow-read-program-memory",
        "read the texts and values in the memory of a program, such as passwords and the data of people",
    ),
    entry(EXIT_RUSTIDE, "Rustide", 100, "mcp.allow-exit-rustide", "close Rustide while you are working"),
    entry(READ_THE_CLIPBOARD, "Rustide", 200, "mcp.allow-read-the-clipboard", "read what you copied, also in other programs, such as a password"),
];

/// The permissions for AI agents: the one list of them, and which of them are on (ADR 0006).
///
/// This is the extension point for permissions. Its contract:
///
/// - A feature with a danger that no registered permission covers registers one of its own, once, at start-up ([`AgentPermissions::register`]), and its
///   commands name it in their [`AgentAccess`]. It gets a check box on the page Dangerous Actions of the options window, off at first and in the
///   not-implemented red until a command that works needs it, and a line with its risk in the question of Enable All.
/// - A feature that keeps something from being read by agents while a permission of its own is off, such as a part of a state it registers, says so once with
///   [`AgentPermissions::need_for_reading`]. The permission then counts as needed, so that the user can switch it on, although no command names it. An output
///   of the Output window needs none of this: it names its permission when it is registered ([`crate::OutputService::register_sensitive`]).
/// - What such a feature takes out of the sensitive thing, and what it makes of it, goes on as a [`Guarded`] value, which carries what an agent needs to read
///   it. A state or an answer tells it with [`AgentPermissions::read`], and a message, a title or the argument of a command takes it over as it is
///   ([`crate::StatusMessage::set_guarded`], [`crate::DockingService::set_guarded_title`], [`rustide_commands::CommandArguments::with_guarded`]).
/// - Only the user switches a permission on or off, in the options window or in the settings file. No function offers it to a feature (MCPOPTIONS-050).
/// - [`CommandDispatcher::run`] checks the permissions of every command that an agent is behind. A feature checks nothing itself.
///
/// Until the settings file was read, and while MCP is off, every permission is off.
#[derive(Debug, Default)]
pub struct AgentPermissions {
    /// What is registered, in the order of the page.
    entries: Vec<AgentPermissionEntry>,
    /// The names of the permissions that keep something from being read while they are off (MCPOPTIONS-025).
    needed_for_reading: BTreeSet<&'static str>,
    /// The names of the permissions that a test has on instead of the user's.
    #[cfg(any(test, feature = "fixtures"))]
    given: Option<BTreeSet<&'static str>>,
}

impl Global for AgentPermissions {}

impl AgentPermissions {
    /// Registers the permission of `entry` and its setting.
    ///
    /// # Errors
    ///
    /// Returns [`CommandError::DuplicatePermission`] when a permission with the same name or the same setting is registered already, and
    /// [`CommandError::UnprotectedPermission`] when its setting has a name that does not keep agents from it.
    pub fn register(app: &mut App, entry: AgentPermissionEntry) -> Result<(), CommandError> {
        if !entry.setting.starts_with(SETTING_PREFIX) {
            return Err(CommandError::UnprotectedPermission { name: entry.permission.name, setting: entry.setting });
        }
        let setting = Setting { name: entry.setting, default: false, description: entry.permission.description };
        let name = entry.permission.name;
        SettingsRegistry::register_for_agents(app, &setting).map_err(|_| CommandError::DuplicatePermission { name })?;
        CommandDispatcher::add_permission(app, entry.permission)?;
        let entries = &mut app.default_global::<Self>().entries;
        entries.push(entry);
        let place_of = |group: &str| GROUPS.iter().position(|known| *known == group).unwrap_or(GROUPS.len());
        entries.sort_by_key(|registered| (place_of(registered.group), registered.group, registered.place, registered.permission.name));
        Ok(())
    }

    /// Says that something agents could read is kept from them while `permission` is off, so that the permission is needed although no command names it
    /// (MCPOPTIONS-025). What is kept back, and that it is, is the feature's own to do: it asks [`Self::is_on`] whenever an agent reads.
    pub fn need_for_reading(app: &mut App, permission: &AgentPermission) {
        app.default_global::<Self>().needed_for_reading.insert(permission.name);
    }

    /// Returns whether MCP is on: the user has switched it on, and no other Rustide has switched it off since.
    pub fn is_mcp_on(app: &App) -> bool {
        SettingsRegistry::get(app, &MCP_ENABLED)
    }

    /// Returns whether the settings file in `folder` says that MCP is on, for a program that has no settings of its own yet. This reads the file on the calling
    /// thread.
    pub fn is_mcp_on_in_folder(folder: &Path) -> bool {
        let file = SettingsFile::new(folder);
        // The last choice counts, also when its save was cut off (FILECMD-042).
        if let Err(error) = file.finish_saves() {
            tracing::warn!(%error, "nobody knows what the last choices of the user were");
        }
        file.peek().is_some_and(|values| values.get(MCP_ENABLED.name) == Some(&Value::Bool(true)))
    }

    /// Returns whether agents may do what `permission` covers.
    pub fn is_on(app: &App, permission: &AgentPermission) -> bool {
        Self::names_on(app).contains(permission.name)
    }

    /// Checks whether something that waited since an agent asked for it may still begin: MCP is on, and so are the permissions `needs`, which it needs now. A
    /// feature asks this right before what waited begins, because [`CommandDispatcher::run`] checked the moment of the command only (MCPOPTIONS-041).
    ///
    /// Everything that checks an agent again comes here, also through [`Self::check_going_on`] and [`crate::Evaluations::clear`], so the reason is the same
    /// everywhere.
    ///
    /// # Errors
    ///
    /// Returns what the agent is told. It names only the permissions that are missing, and none when it is MCP itself that is off (MCPOPTIONS-043).
    pub fn check_waiting(app: &App, needs: &[&'static AgentPermission]) -> Result<(), String> {
        if Self::is_everything_off(app) {
            return Err(agent_refusal("MCP was switched off meanwhile."));
        }
        check_permissions(needs, &Self::names_on(app))
    }

    /// Checks whether something may go on now that needs `needs` of an agent, for whoever is behind what runs right now. Only an agent may not, and it is told
    /// what [`Self::check_waiting`] says, so a person is never affected.
    ///
    /// # Errors
    ///
    /// Returns what the agent is told.
    pub fn check_going_on(app: &App, needs: &[&'static AgentPermission]) -> Result<(), String> {
        Self::check_going_on_for(app, CommandDispatcher::origin(app), needs)
    }

    /// Does what [`Self::check_going_on`] does for `origin`, who asked for something that has waited since.
    ///
    /// # Errors
    ///
    /// Returns what the agent is told.
    pub fn check_going_on_for(app: &App, origin: CommandOrigin, needs: &[&'static AgentPermission]) -> Result<(), String> {
        if matches!(origin, CommandOrigin::Agent(_)) { Self::check_waiting(app, needs) } else { Ok(()) }
    }

    /// Checks whether whoever asks right now may read what is kept from agents while `permission` is off. Only an agent may not, so a person is never affected.
    /// The answer holds for this moment only: it is asked again at each read.
    ///
    /// # Errors
    ///
    /// Returns what an agent gets in place of what is kept from it. It names the permission.
    pub fn check_reading(app: &App, permission: &AgentPermission) -> Result<(), String> {
        let is_for_an_agent = matches!(CommandDispatcher::origin(app), CommandOrigin::Agent(_));
        if is_for_an_agent && !Self::is_on(app, permission) {
            return Err(format!("Withheld from AI agents. The user can allow it with {} in Tools > Options > MCP > Dangerous Actions.", permission.name));
        }
        Ok(())
    }

    /// Checks whether whoever asks right now may read what needs `needs`, all of them ([`Self::check_reading`]).
    ///
    /// # Errors
    ///
    /// Returns what an agent gets in place of it. It names a permission that is off, unless the thing comes from a file in a folder that is closed to agents,
    /// or from a text in which agents cannot search, which no permission opens (MCPOPTIONS-054, COMPARE-105), or tells something of a file that this agent may
    /// not use (NUGET-100).
    pub fn check_needs(app: &App, needs: &ReadingNeeds) -> Result<(), String> {
        if matches!(CommandDispatcher::origin(app), CommandOrigin::Agent(_)) {
            if needs.is_of_closed_file() {
                return Err(WITHHELD_TEXT.to_owned());
            }
            if needs.is_of_closed_search() {
                return Err(WITHHELD_SEARCH.to_owned());
            }
            let access = FileAccess::now(app);
            if needs.files().any(|file| access.check(file, None).is_err()) {
                return Err(WITHHELD_OUTSIDE.to_owned());
            }
        }
        needs.permissions().try_for_each(|permission| Self::check_reading(app, permission))
    }

    /// Returns `guarded` as a plain value, if whoever asks right now may read it. What it returns is told at once and not kept.
    ///
    /// # Errors
    ///
    /// Returns what an agent gets in place of it. It names a permission that is off.
    pub fn read<'value, T>(app: &App, guarded: &'value Guarded<T>) -> Result<&'value T, String> {
        Self::check_needs(app, guarded.needs()).map(|()| guarded.unguarded())
    }

    /// Returns the names of all permissions that are on.
    pub fn names_on(app: &App) -> BTreeSet<&'static str> {
        #[cfg(any(test, feature = "fixtures"))]
        if let Some(given) = app.try_global::<Self>().and_then(|permissions| permissions.given.clone()) {
            return given;
        }
        Self::entries(app).iter().filter(|entry| Self::is_entry_on(app, entry)).map(|entry| entry.permission.name).collect()
    }

    /// Looks into the settings file, in the background, whether MCP or a permission was switched off there, and follows it. Whoever answers an agent waits for
    /// the returned task before it runs a command or reads a state. There is nothing to wait for while everything is off (MCPOPTIONS-044).
    pub fn follow_settings_file(app: &mut App) -> Task<()> {
        if SettingsRegistry::is_loading(app) || Self::is_mcp_on(app) { SettingsRegistry::follow_file_for_agents(app) } else { Task::ready(()) }
    }

    /// Returns a channel that receives something whenever a setting has changed, for a task that waits until [`Self::is_mcp_on`] returns something else.
    /// Several changes in a row can arrive as one.
    pub fn changes(app: &mut App) -> Receiver<()> {
        // One waiting message is enough, because whoever receives it looks at what is in force then.
        let (sender, receiver) = async_channel::bounded(1);
        app.observe_global::<SettingsRegistry>(move |_| {
            if sender.try_send(()).is_err() {
                tracing::trace!("somebody is going to look at the switch for agents already");
            }
        })
        .detach();
        receiver
    }

    /// Returns every registered permission, in the order of the page.
    pub(crate) fn entries(app: &App) -> &[AgentPermissionEntry] {
        app.try_global::<Self>().map_or(&[], |permissions| &permissions.entries)
    }

    /// Returns the names of the permissions that something in Rustide needs: a command that works, an answer to a question, or what is kept from being read
    /// ([`Self::need_for_reading`]; MCPOPTIONS-025).
    pub(crate) fn needed_names(app: &App) -> BTreeSet<&'static str> {
        let by_commands = CommandDispatcher::commands(app).into_iter().filter(|command| CommandDispatcher::is_implemented(app, command.id));
        let of_command = |access: AgentAccess| match access {
            AgentAccess::NeedsPermissions(needs) => needs,
            AgentAccess::Harmless | AgentAccess::DependsOnState { .. } | AgentAccess::UserOnly { .. } => &[],
        };
        let by_questions = QuestionService::kinds(app).into_iter().flat_map(|kind| kind.answers).flat_map(|answer| answer.permissions);
        by_commands
            .flat_map(|command| of_command(command.agent_access))
            .map(|need| need.permission().name)
            .chain(by_questions.map(|permission| permission.name))
            .chain(app.try_global::<Self>().into_iter().flat_map(|permissions| permissions.needed_for_reading.iter().copied()))
            .collect()
    }

    /// Returns the value of the state `mcp.permissions` (MCPOPTIONS-056).
    pub(crate) fn state(app: &App) -> Value {
        let (on, needed) = (Self::names_on(app), Self::needed_names(app));
        let describe = |entry: &AgentPermissionEntry| {
            json!({
                "name": entry.permission.name,
                "group": entry.group,
                "description": entry.permission.description,
                "isOn": on.contains(entry.permission.name),
                "isImplemented": needed.contains(entry.permission.name),
            })
        };
        Value::Array(Self::entries(app).iter().map(describe).collect())
    }

    /// Has exactly the permissions called `names` on from now on, or with `None` again those that the user has switched on. Returns what it was before.
    #[cfg(any(test, feature = "fixtures"))]
    pub(crate) fn give(app: &mut App, names: Option<BTreeSet<&'static str>>) -> Option<BTreeSet<&'static str>> {
        let permissions = app.default_global::<Self>();
        let before = permissions.given.take();
        permissions.given = names;
        before
    }

    /// Returns whether it is MCP itself that is off. Permissions that a test gives stand for those of a user who has it on.
    fn is_everything_off(app: &App) -> bool {
        #[cfg(any(test, feature = "fixtures"))]
        if app.try_global::<Self>().is_some_and(|permissions| permissions.given.is_some()) {
            return false;
        }
        !Self::is_mcp_on(app)
    }

    /// Returns whether the permission of `entry` is in force.
    fn is_entry_on(app: &App, entry: &AgentPermissionEntry) -> bool {
        SettingsRegistry::value_in_force(app, entry.setting) == Some(Value::Bool(true))
    }
}

/// Registers the main switch and the permissions of this file.
///
/// # Errors
///
/// Returns the error of [`AgentPermissions::register`].
pub(crate) fn register_agent_permissions(app: &mut App) -> Result<(), CommandError> {
    SettingsRegistry::register_for_agents(app, &MCP_ENABLED).map_err(|name| CommandError::DuplicatePermission { name })?;
    ENTRIES.into_iter().try_for_each(|entry| AgentPermissions::register(app, entry))
}

/// Returns the entry of `permission` at `place` in `group`, whose setting is `setting` and whose risk is `risk`.
const fn entry(permission: AgentPermission, group: &'static str, place: u32, setting: &'static str, risk: &'static str) -> AgentPermissionEntry {
    AgentPermissionEntry { permission, group, place: GroupPlace::new(place), setting, risk }
}

#[cfg(test)]
#[path = "../tests/unit/agent_permissions.rs"]
mod tests;
