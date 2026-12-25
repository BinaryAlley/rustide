//! The [`ListUsedLast`] type.

use std::collections::HashMap;

use gpui::{App, Global};
use rustide_commands::CommandId;

/// The list of places whose shortcuts for the next and the previous place work, among several lists that have the same ones: the one that was used last
/// (FINDFILES-035, FINDREF-015).
///
/// Its contract: a feature with such a list names it and its commands once ([`Self::share_keys`]), says whenever the list is used, as when it gets new places
/// or is clicked ([`Self::use_list`]), and when it is gone ([`Self::leave`]). In return its commands get the keys only while its list is the one that was used
/// last, or while none was. The commands themselves always act on their own list, whoever runs them in another way.
#[derive(Debug, Default)]
pub struct ListUsedLast {
    /// The list, or `None` while none was used.
    list: Option<&'static str>,
    /// The commands that share keys with those of other lists, each with its list.
    commands: HashMap<CommandId, &'static str>,
}

impl Global for ListUsedLast {}

impl ListUsedLast {
    /// Lets the shortcuts of `commands` work only for the list `list`.
    pub fn share_keys(app: &mut App, list: &'static str, commands: impl IntoIterator<Item = CommandId>) {
        app.default_global::<Self>().commands.extend(commands.into_iter().map(|command| (command, list)));
    }

    /// Makes `list` the one that was used last.
    pub fn use_list(app: &mut App, list: &'static str) {
        app.default_global::<Self>().list = Some(list);
    }

    /// Says that `list` is gone. When it was the one that was used last, no list is.
    pub fn leave(app: &mut App, list: &'static str) {
        let used = app.default_global::<Self>();
        if used.list == Some(list) {
            used.list = None;
        }
    }

    /// Returns whether a shortcut of `command` runs it: its list was used last, no list was, or it shares its keys with none.
    pub(crate) fn takes_keys(app: &App, command: CommandId) -> bool {
        let Some(used) = app.try_global::<Self>() else { return true };
        used.commands.get(&command).is_none_or(|list| used.list.is_none_or(|last| last == *list))
    }
}

#[cfg(test)]
#[path = "../tests/unit/list_used_last.rs"]
mod tests;
