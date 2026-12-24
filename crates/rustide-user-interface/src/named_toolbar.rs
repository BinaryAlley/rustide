//! The [`NamedToolbar`] type.

use std::{fmt, rc::Rc};

use gpui::{App, Global};
use rustide_commands::{Command, CommandId};

use crate::{CommandDispatcher, RegistrationError, shown_toolbars::ShownToolbars};

/// Says whether a toolbar has anything to show now, or returns why not, as a sentence.
pub type ToolbarPresence = Rc<dyn Fn(&App) -> Result<(), String>>;

/// The toolbar Standard, which has all controls of the toolbar row that no other toolbar has.
pub(crate) const STANDARD_TOOLBAR: CommandId = CommandId::new("view.toolbar-standard");

/// A part of the toolbar row with a name, which the user shows and hides with a command (MENUBAR-054).
///
/// This is an extension point. Its contract:
///
/// - **What a feature gives:** a command without a handler, whose label is the name of the toolbar, the groups of the toolbar row that make it up, and what
///   says whether it is there.
/// - **What it gets in return:** the command shows and hides the toolbar. View > Toolbars and the menu of the toolbar row have a row for it, in the
///   alphabetical order of the names, with a check mark while it is shown. Hidden groups are neither drawn nor in the state `shell.toolbar`. Which toolbars are
///   hidden is kept with the window layout under the identifier of the command, which therefore never changes; Reset Window Layout shows them all.
/// - **What it may rely on:** while the toolbar is hidden its groups are not asked for their buttons. The commands of the buttons work all the same.
///
/// Groups that no toolbar names belong to the toolbar Standard, so a feature that only adds buttons there needs none of this.
#[derive(Clone)]
pub struct NamedToolbar {
    /// The command that shows and hides the toolbar.
    pub command: Command,
    /// The identifiers of the toolbar groups ([`crate::ToolbarGroup::id`]) that make up the toolbar.
    pub groups: &'static [&'static str],
    /// Says whether the toolbar is there. While it is not, its row is disabled and has no check mark, and the command fails with the reason. It is asked when
    /// a menu opens and answers from memory only. `None` for a toolbar that is always there.
    pub presence: Option<ToolbarPresence>,
}

impl fmt::Debug for NamedToolbar {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("NamedToolbar").field("command", &self.command).field("groups", &self.groups).finish_non_exhaustive()
    }
}

impl NamedToolbar {
    /// Returns the registered toolbars, in the order they were registered in.
    pub(crate) fn all(app: &App) -> &[Self] {
        app.try_global::<NamedToolbars>().map_or(&[], |toolbars| toolbars.0.as_slice())
    }

    /// Returns whether the toolbar is there and not hidden.
    pub(crate) fn is_shown(&self, app: &App) -> bool {
        ShownToolbars::is_shown(app, self.command.id) && self.presence.as_ref().is_none_or(|presence| presence(app).is_ok())
    }

    /// Returns whether the toolbar that the toolbar group `group` belongs to is not hidden.
    pub(crate) fn is_group_shown(app: &App, group: &str) -> bool {
        let owner = Self::all(app).iter().find(|toolbar| toolbar.groups.contains(&group));
        ShownToolbars::is_shown(app, owner.map_or(STANDARD_TOOLBAR, |toolbar| toolbar.command.id))
    }
}

/// The registered toolbars.
#[derive(Debug, Default)]
struct NamedToolbars(Vec<NamedToolbar>);

impl Global for NamedToolbars {}

/// Adds `toolbar` to those that the user can show and hide, with its command. [`NamedToolbar`] has the contract.
///
/// # Errors
///
/// Returns a [`RegistrationError`] when its command is registered already; nothing changes then.
pub fn register_named_toolbar(app: &mut App, toolbar: NamedToolbar) -> Result<(), RegistrationError> {
    let id = toolbar.command.id;
    CommandDispatcher::register(
        app,
        toolbar.command.clone(),
        Some(Rc::new(move |_, handler_app| {
            ShownToolbars::toggle(handler_app, id);
            Ok(())
        })),
    )?;
    if let Some(presence) = toolbar.presence.clone() {
        CommandDispatcher::set_run_check(app, id, Rc::clone(&presence));
        CommandDispatcher::set_enablement(app, id, Rc::new(move |enabled_app| presence(enabled_app).is_ok()));
    }
    app.default_global::<NamedToolbars>().0.push(toolbar);
    Ok(())
}

#[cfg(test)]
#[path = "../tests/unit/named_toolbar.rs"]
mod tests;
