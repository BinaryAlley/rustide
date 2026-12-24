//! The [`ListedGroup`], [`ListedType`] and [`ExceptionFlags`] types.

use rustide_debug_adapter::{ExceptionBreaks, ExceptionSelection};
use rustide_user_interface::CheckState;

use crate::{exception_group::ExceptionGroup, exception_target::ExceptionTarget, type_name::TypeName};

/// What the user chose for some exceptions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct ExceptionFlags {
    /// Whether the program pauses where one is thrown (DEBUGRUN-065).
    pub(crate) breaks: bool,
    /// Whether it goes on when code of the user does not handle one but other code does (DEBUGRUN-067).
    pub(crate) continues: bool,
}

/// A type in the list of a group.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ListedType {
    /// Its full name.
    pub(crate) name: TypeName,
    /// What the user chose for it.
    pub(crate) flags: ExceptionFlags,
    /// Whether the user added it.
    pub(crate) is_added: bool,
}

/// A group with its list as the user has it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ListedGroup {
    /// The group.
    pub(crate) group: &'static ExceptionGroup,
    /// What the user chose for the types that are not in the list.
    pub(crate) others: ExceptionFlags,
    /// The types in the list, in alphabetical order.
    pub(crate) types: Vec<ListedType>,
}

impl ListedGroup {
    /// Returns whether the flag that `read` returns is on for all of the group, for some of it or for none.
    pub(crate) fn state_of(&self, read: fn(ExceptionFlags) -> bool) -> CheckState {
        let chosen = self.types.iter().filter(|listed| read(listed.flags)).count().saturating_add(usize::from(read(self.others)));
        CheckState::of(chosen, self.types.len().saturating_add(1))
    }

    /// Returns what the user chose for `target`, or `None` when that is a type which is not in the list. For the whole group a flag is on when it is on for
    /// all.
    pub(crate) fn flags_of(&self, target: &ExceptionTarget) -> Option<ExceptionFlags> {
        match target {
            ExceptionTarget::Group(_) => {
                let is_on = |read| self.state_of(read) == CheckState::Checked;
                Some(ExceptionFlags { breaks: is_on(|flags| flags.breaks), continues: is_on(|flags| flags.continues) })
            }
            ExceptionTarget::Others(_) => Some(self.others),
            ExceptionTarget::Type(_, name) => self.types.iter().find(|listed| listed.name == *name).map(|listed| listed.flags),
        }
    }

    /// Returns at which exceptions of the group the debugger pauses (DEBUGRUN-065, DEBUGRUN-067).
    pub(crate) fn breaks(&self) -> ExceptionBreaks {
        ExceptionBreaks {
            thrown: self.selection(|flags| flags.breaks),
            // It pauses at these unless the user says otherwise.
            unhandled_by_user: self.selection(|flags| !flags.continues),
        }
    }

    /// Returns the types for which `is_meant` holds.
    fn selection(&self, is_meant: fn(ExceptionFlags) -> bool) -> ExceptionSelection {
        let others = is_meant(self.others);
        // The types that are named are those which are not as the ones that are not in the list.
        let named: Vec<String> = self.types.iter().filter(|listed| is_meant(listed.flags) != others).map(|listed| listed.name.to_string()).collect();
        match (others, named.is_empty()) {
            (true, true) => ExceptionSelection::All,
            (true, false) => ExceptionSelection::AllBut(named),
            (false, true) => ExceptionSelection::None,
            (false, false) => ExceptionSelection::Only(named),
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/listed_group.rs"]
mod tests;
