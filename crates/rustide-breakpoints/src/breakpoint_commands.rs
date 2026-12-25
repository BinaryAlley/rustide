//! The commands for the breakpoints of one line (BREAKPOINT-002, BREAKPOINT-020, BREAKPOINT-050, BREAKPOINT-053), and those for the later parts of a
//! breakpoint, which do nothing yet.

use std::rc::Rc;

use gpui::{App, Entity};
use rustide_commands::{AgentAccess, AgentPermission, Command, CommandArguments, CommandId};
use rustide_user_interface::{BreakpointId, BreakpointService, CommandDispatcher, DocumentWell, ListedBreakpoint, RUN_PROGRAMS, RegistrationError};

use crate::{
    breakpoint_target::{BreakpointTarget, PLACE_PARAMETERS},
    statement_search::find_statement,
    window_commands::BREAKPOINTS_KEY_CONTEXT,
};

/// Sets a breakpoint on a line, or removes the ones there.
pub(crate) const TOGGLE: CommandId = CommandId::new("debug.toggle-breakpoint");
/// Sets a breakpoint on a line.
const SET: CommandId = CommandId::new("debug.set-breakpoint");
/// Removes the breakpoints of a line.
pub(crate) const REMOVE: CommandId = CommandId::new("debug.remove-breakpoint");
/// Switches the breakpoints of a line on.
const ENABLE: CommandId = CommandId::new("debug.enable-breakpoint");
/// Switches the breakpoints of a line off.
const DISABLE: CommandId = CommandId::new("debug.disable-breakpoint");
/// Switches the breakpoints of a line off, or on when all of them are off.
pub(crate) const SWITCH: CommandId = CommandId::new("debug.switch-breakpoint");
/// Opens the settings of a breakpoint; it does nothing yet (BREAKPOINT-030).
pub(crate) const SETTINGS: CommandId = CommandId::new("debug.breakpoint-settings");
/// Opens the conditions of a breakpoint; it does nothing yet (BREAKPOINT-030).
pub(crate) const CONDITIONS: CommandId = CommandId::new("debug.breakpoint-conditions");
/// Opens the actions of a breakpoint; it does nothing yet (BREAKPOINT-030).
pub(crate) const ACTIONS: CommandId = CommandId::new("debug.breakpoint-actions");
/// Changes the labels of the breakpoints of a line (BREAKPOINT-069).
pub(crate) const LABELS: CommandId = CommandId::new("debug.edit-breakpoint-labels");
/// Puts the breakpoints of a line into a new group (BREAKPOINT-068).
pub(crate) const NEW_GROUP: CommandId = CommandId::new("debug.add-to-new-breakpoint-group");
/// Puts the breakpoints of a line into a group, or into none (BREAKPOINT-068).
pub(crate) const ADD_TO_GROUP: CommandId = CommandId::new("debug.add-to-breakpoint-group");
/// Writes the breakpoints of a line to a file (BREAKPOINT-071).
pub(crate) const EXPORT: CommandId = CommandId::new("debug.export-breakpoint");

/// The commands that do nothing yet.
const LATER_COMMANDS: [Command; 3] = [
    Command::new(SETTINGS, "Settings").with_shortcut("F2").with_shortcut_context(BREAKPOINTS_KEY_CONTEXT),
    Command::new(CONDITIONS, "Conditions...").with_shortcut("Alt+F9, C"),
    Command::new(ACTIONS, "Actions..."),
];

/// What an agent needs to switch a breakpoint on (BREAKPOINT-088).
pub(crate) const SWITCHES_ON: AgentAccess =
    AgentAccess::DependsOnState { explanation: "It needs the permission Run Programs to enable a breakpoint that has an expression or a message." };

/// What a command does with the breakpoints that begin on a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Change {
    /// Removes them.
    Remove,
    /// Switches them on.
    Enable,
    /// Switches them off.
    Disable,
    /// Switches them off, or on when all of them are off.
    Switch,
}

/// What the commands work on.
#[derive(Debug, Clone)]
struct BreakpointCommands {
    /// The breakpoints.
    service: Entity<BreakpointService>,
    /// The open documents.
    documents: Entity<DocumentWell>,
}

impl BreakpointCommands {
    /// Sets a breakpoint on the line that `arguments` name.
    ///
    /// # Errors
    ///
    /// Returns why there is no such line, or that the file can have no breakpoints.
    fn set(&self, arguments: &CommandArguments, app: &mut App) -> Result<(), String> {
        let target = BreakpointTarget::of(arguments, &self.documents, app)?;
        let service = self.service.clone();
        find_statement(target, &self.documents, app, move |found, found_app| {
            service.update(found_app, |this, context| this.set(&found.path, found.statement, context));
        })
    }

    /// Removes the breakpoints on the line that `arguments` name, or sets one there when there is none. At the caret it is about the statement that the caret
    /// is in.
    ///
    /// # Errors
    ///
    /// Returns why there is no such line, or that the file can have no breakpoints.
    fn toggle(&self, arguments: &CommandArguments, app: &mut App) -> Result<(), String> {
        let target = BreakpointTarget::of(arguments, &self.documents, app)?;
        let service = self.service.read(app);
        let there: Vec<BreakpointId> = if target.caret.is_some() {
            target.breakpoint_at_caret(service).into_iter().collect()
        } else {
            target.breakpoints(service).iter().map(|listed| listed.id).collect()
        };
        if !there.is_empty() {
            self.service.update(app, |this, context| this.remove(&there, context));
            return Ok(());
        }
        let toggled = self.service.clone();
        find_statement(target, &self.documents, app, move |found, found_app| {
            toggled.update(found_app, |this, context| {
                let known = this.in_file(&found.path).find(|listed| listed.breakpoint.statement.start == found.statement.start).map(|listed| listed.id);
                if let Some(id) = known {
                    this.remove(&[id], context);
                } else {
                    this.set(&found.path, found.statement, context);
                }
            });
        })
    }

    /// Does `change` with the breakpoints on the line that `arguments` name.
    ///
    /// # Errors
    ///
    /// Returns why there is no such line, or that no breakpoint begins on it.
    fn change(&self, change: Change, arguments: &CommandArguments, app: &mut App) -> Result<(), String> {
        let target = BreakpointTarget::of(arguments, &self.documents, app)?;
        let ids = target.required_breakpoints(self.service.read(app))?;
        let there = target.breakpoints(self.service.read(app));
        let is_any_enabled = there.iter().any(|listed| listed.breakpoint.is_enabled);
        self.service.update(app, |this, context| match change {
            Change::Remove => this.remove(&ids, context),
            Change::Enable => this.set_enabled(&ids, true, context),
            Change::Disable => this.set_enabled(&ids, false, context),
            Change::Switch => this.set_enabled(&ids, !is_any_enabled, context),
        });
        Ok(())
    }

    /// Returns the permissions that an agent needs to do `change` with the breakpoints on the line that `arguments` name: one that has an expression or a
    /// message runs code of the program once it is on (BREAKPOINT-088). A line that the agent may not use needs none here, since the command refuses it.
    fn needs(&self, change: Change, arguments: &CommandArguments, app: &App) -> Vec<&'static AgentPermission> {
        let Ok(target) = BreakpointTarget::of(arguments, &self.documents, app) else { return Vec::new() };
        let there = target.breakpoints(self.service.read(app));
        let does_switch_on = match change {
            Change::Remove | Change::Disable => false,
            Change::Enable => true,
            Change::Switch => !there.iter().any(|listed| listed.breakpoint.is_enabled),
        };
        if does_switch_on { needed_to_switch_on(there) } else { Vec::new() }
    }
}

/// Returns the permissions that an agent needs to switch `breakpoints` on: one of them that is off and has an expression or a message runs code of the program
/// from then on (BREAKPOINT-088). Every command that switches some on for an agent asks here, unless it always needs the permission.
pub(crate) fn needed_to_switch_on<'listed>(breakpoints: impl IntoIterator<Item = &'listed ListedBreakpoint>) -> Vec<&'static AgentPermission> {
    let runs_code = breakpoints.into_iter().any(|listed| !listed.breakpoint.is_enabled && listed.breakpoint.settings.runs_code());
    if runs_code { vec![&RUN_PROGRAMS] } else { Vec::new() }
}

/// Registers the commands for the breakpoints of `service`, which without arguments act at the caret of the active one of `documents`.
///
/// # Errors
///
/// Returns a [`RegistrationError`] when one of them is registered already.
pub(crate) fn register_breakpoint_commands(
    app: &mut App,
    service: &Entity<BreakpointService>,
    documents: &Entity<DocumentWell>,
) -> Result<(), RegistrationError> {
    for command in LATER_COMMANDS {
        CommandDispatcher::register_placeholder(app, command)?;
    }
    let commands = BreakpointCommands { service: service.clone(), documents: documents.clone() };
    let toggling = commands.clone();
    let toggle = Command::new(TOGGLE, "Toggle Breakpoint").with_shortcut("F9").with_parameters(PLACE_PARAMETERS);
    CommandDispatcher::register(app, toggle, Some(Rc::new(move |arguments, run_app| toggling.toggle(arguments, run_app))))?;
    let setting = commands.clone();
    let set = Command::new(SET, "Set Breakpoint").with_parameters(PLACE_PARAMETERS);
    CommandDispatcher::register(app, set, Some(Rc::new(move |arguments, run_app| setting.set(arguments, run_app))))?;
    let shown = documents.clone();
    // In a document that is closed to an agent the command says so when it runs.
    CommandDispatcher::set_enablement(app, TOGGLE, Rc::new(move |asked_app| !matches!(BreakpointTarget::at_caret(&shown, asked_app), Ok(None))));
    let changing = [
        (Command::new(REMOVE, "Delete Breakpoint").with_icon("delete-breakpoint"), Change::Remove),
        (Command::new(ENABLE, "Enable Breakpoint").with_icon("switch-breakpoint"), Change::Enable),
        (Command::new(DISABLE, "Disable Breakpoint").with_icon("switch-breakpoint"), Change::Disable),
        (Command::new(SWITCH, "Enable or Disable Breakpoint").with_icon("switch-breakpoint").with_shortcut("Ctrl+F9"), Change::Switch),
    ];
    for (command, change) in changing {
        let changed = commands.clone();
        let handler = Rc::new(move |arguments: &CommandArguments, run_app: &mut App| changed.change(change, arguments, run_app));
        let id = command.id;
        let access = match change {
            Change::Remove | Change::Disable => AgentAccess::Harmless,
            Change::Enable | Change::Switch => SWITCHES_ON,
        };
        CommandDispatcher::register(app, command.with_parameters(PLACE_PARAMETERS).with_agent_access(access), Some(handler))?;
        let asked = commands.clone();
        CommandDispatcher::set_agent_needs(app, id, Rc::new(move |arguments, asked_app| Ok(asked.needs(change, arguments, asked_app))));
    }
    Ok(())
}
