//! The [`Command`] type.

use crate::{AgentAccess, CommandArguments, CommandAvailability, CommandError, CommandId, CommandParameter};

/// A user action that menus, toolbars and keybindings can run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Command {
    /// The command's stable identifier.
    pub id: CommandId,
    /// The label menus show, such as `Project/Solution...`.
    pub label: &'static str,
    /// The label wherever the command does not stand in a submenu that says the rest, for a command whose own label is shorter: `Add Project Reference...` for
    /// `Project Reference...` in the submenu Add. `None` for a command that has one label.
    pub long_label: Option<&'static str>,
    /// The keyboard shortcut menus show next to the label, such as `Ctrl+Shift+O`. It is also the key binding that
    /// runs the command (see [`crate::shortcut_keystrokes`]).
    pub shortcut: Option<&'static str>,
    /// More keyboard shortcuts that run the command, where [`Command::shortcut`] works; no menu shows them.
    pub more_shortcuts: &'static [&'static str],
    /// Where the shortcuts work: `None` everywhere, or the key context of the view that must hold the focus, such as
    /// `SolutionExplorer`.
    pub shortcut_context: Option<&'static str>,
    /// Another key context where the shortcuts work, with the same right to them as in [`Command::shortcut_context`]: that of views which have the same thing
    /// as the one there, such as the completion list outside the editor. `None` for a command that has one place or works everywhere.
    pub further_context: Option<&'static str>,
    /// Where the command has the first right to its shortcuts when other commands have them too: the key context of the views it belongs to, while one of
    /// these or something in them holds the focus. Elsewhere it comes after the others. `None` for a command that belongs to no view.
    pub preferred_context: Option<&'static str>,
    /// The inputs the command takes when an agent or a test runs it. A user gives them by where they click.
    pub parameters: &'static [CommandParameter],
    /// The inputs that only Rustide's own features give when they run the command, such as Quick Find when it searches in files. Automation neither offers
    /// them to AI agents nor takes them from one, so they can say what an agent has no say in (AGENTS.md rule 63).
    pub feature_parameters: &'static [CommandParameter],
    /// The name of the icon menus show next to the label, such as `folder-open`.
    pub icon: Option<&'static str>,
    /// Whether the command does something yet.
    pub availability: CommandAvailability,
    /// A sentence that says why the command does nothing yet, which whoever runs it is told. `None` for a command that works, and for one that nobody has
    /// built yet without a cause worth telling.
    pub obstacle: Option<&'static str>,
    /// Whether AI agents may run the command. People always may.
    pub agent_access: AgentAccess,
    /// Sentences that tell an agent where it reads how the command's work ended, for a command whose work goes on after it has returned
    /// ([`crate::CommandOutcome::Started`]). `None` for a command that says so itself, or has no such work.
    pub result_note: Option<&'static str>,
}

impl Command {
    /// Creates an available command with no shortcut and no icon, which agents may run.
    pub const fn new(id: CommandId, label: &'static str) -> Self {
        Self {
            id,
            label,
            long_label: None,
            shortcut: None,
            more_shortcuts: &[],
            shortcut_context: None,
            further_context: None,
            preferred_context: None,
            parameters: &[],
            feature_parameters: &[],
            icon: None,
            availability: CommandAvailability::Available,
            obstacle: None,
            agent_access: AgentAccess::Harmless,
            result_note: None,
        }
    }

    /// Returns the command with the label `long_label` wherever it does not stand in a submenu.
    #[must_use]
    pub const fn with_long_label(mut self, long_label: &'static str) -> Self {
        self.long_label = Some(long_label);
        self
    }

    /// Returns what the command is called on its own: its long label when it has one.
    pub const fn full_label(&self) -> &'static str {
        match self.long_label {
            Some(long_label) => long_label,
            None => self.label,
        }
    }

    /// Returns the command with the keyboard shortcut `shortcut`.
    #[must_use]
    pub const fn with_shortcut(mut self, shortcut: &'static str) -> Self {
        self.shortcut = Some(shortcut);
        self
    }

    /// Returns the command with `shortcuts` running it too, besides the one menus show.
    #[must_use]
    pub const fn with_more_shortcuts(mut self, shortcuts: &'static [&'static str]) -> Self {
        self.more_shortcuts = shortcuts;
        self
    }

    /// Returns the command whose shortcuts work only while a view with the key context `context` holds the focus.
    #[must_use]
    pub const fn with_shortcut_context(mut self, context: &'static str) -> Self {
        self.shortcut_context = Some(context);
        self
    }

    /// Returns the command whose shortcuts also work while a view with the key context `context` holds the focus, besides [`Command::shortcut_context`].
    #[must_use]
    pub const fn with_further_context(mut self, context: &'static str) -> Self {
        self.further_context = Some(context);
        self
    }

    /// Returns the command that has the first right to its shortcuts while a view with the key context `context` holds the focus, and the last one elsewhere.
    #[must_use]
    pub const fn with_preferred_context(mut self, context: &'static str) -> Self {
        self.preferred_context = Some(context);
        self
    }

    /// Returns the command taking `parameters`.
    #[must_use]
    pub const fn with_parameters(mut self, parameters: &'static [CommandParameter]) -> Self {
        self.parameters = parameters;
        self
    }

    /// Returns the command taking `parameters` from Rustide's own features too.
    #[must_use]
    pub const fn with_feature_parameters(mut self, parameters: &'static [CommandParameter]) -> Self {
        self.feature_parameters = parameters;
        self
    }

    /// Checks that `arguments` give every required parameter and nothing the command does not take.
    ///
    /// # Errors
    ///
    /// Returns [`CommandError::UnknownArgument`] for an argument no parameter names, and
    /// [`CommandError::MissingArgument`] for a required parameter without an argument.
    pub fn check_arguments(&self, arguments: &CommandArguments) -> Result<(), CommandError> {
        let taken = || self.parameters.iter().chain(self.feature_parameters);
        if let Some(name) = arguments.names().find(|name| !taken().any(|parameter| parameter.name == *name)) {
            return Err(CommandError::UnknownArgument { id: self.id, name: name.to_owned() });
        }
        match taken().find(|parameter| parameter.is_required && arguments.guarded(parameter.name).is_none()) {
            Some(parameter) => Err(CommandError::MissingArgument { id: self.id, name: parameter.name }),
            None => Ok(()),
        }
    }

    /// Returns the command with the icon named `icon`.
    #[must_use]
    pub const fn with_icon(mut self, icon: &'static str) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Returns the command that agents may run only as `agent_access` says.
    #[must_use]
    pub const fn with_agent_access(mut self, agent_access: AgentAccess) -> Self {
        self.agent_access = agent_access;
        self
    }

    /// Returns the command that tells agents with the sentences `result_note` where they read how its work ended.
    #[must_use]
    pub const fn with_result_note(mut self, result_note: &'static str) -> Self {
        self.result_note = Some(result_note);
        self
    }

    /// Returns the command marked as not implemented yet.
    #[must_use]
    pub const fn not_implemented(mut self) -> Self {
        self.availability = CommandAvailability::NotImplemented;
        self
    }

    /// Returns the command that tells whoever runs it with the sentence `obstacle` why it does nothing yet, for one that is [`Command::not_implemented`].
    #[must_use]
    pub const fn with_obstacle(mut self, obstacle: &'static str) -> Self {
        self.obstacle = Some(obstacle);
        self
    }

    /// Returns the command marked as doing something only when it is given an argument for the parameter called `parameter`, and nothing yet without it.
    #[must_use]
    pub const fn implemented_only_with(mut self, parameter: &'static str) -> Self {
        self.availability = CommandAvailability::OnlyWith(parameter);
        self
    }

    /// Returns whether running the command with `arguments` does something yet.
    pub fn is_implemented_with(&self, arguments: &CommandArguments) -> bool {
        match self.availability {
            CommandAvailability::Available => true,
            CommandAvailability::NotImplemented => false,
            CommandAvailability::OnlyWith(parameter) => arguments.guarded(parameter).is_some(),
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/command.rs"]
mod tests;
