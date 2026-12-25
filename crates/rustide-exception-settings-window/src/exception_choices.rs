//! The [`ExceptionChoices`] type: what the user set in the window, as the settings keep it (DEBUGRUN-068).

use std::collections::{BTreeMap, BTreeSet};

use rustide_user_interface::Setting;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

use crate::{
    exception_group::ExceptionGroup,
    exception_target::ExceptionTarget,
    listed_group::{ExceptionFlags, ListedGroup, ListedType},
    type_name::TypeName,
};

/// What the user set for every solution (DEBUGRUN-068).
pub(crate) const EXCEPTIONS_SETTING: Setting<ExceptionChoices> = Setting {
    name: "debug.exceptions",
    default: ExceptionChoices(BTreeMap::new()),
    description: "The exceptions at which a debugged program pauses, by group: the types added to the list and deleted from it, those at which it pauses where they are thrown, and those at which it goes on when only other code than the user's handles them.",
};

/// How many types the user can add to a group (DEBUGRUN-066).
pub(crate) const MAXIMUM_ADDED_TYPES: usize = 1_000;

/// What the user set in each group, by the ids of the groups. A group in which everything is as at first is not there.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub(crate) struct ExceptionChoices(BTreeMap<String, GroupChoices>);

/// What the user set in one group, as far as it differs from what is so at first.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct GroupChoices {
    /// The types that the user added to the list.
    #[serde(skip_serializing_if = "BTreeSet::is_empty", deserialize_with = "read_names")]
    added: BTreeSet<TypeName>,
    /// The types that the user deleted from it.
    #[serde(skip_serializing_if = "BTreeSet::is_empty", deserialize_with = "read_names")]
    deleted: BTreeSet<TypeName>,
    /// The types at which the program pauses where they are thrown.
    #[serde(skip_serializing_if = "BTreeSet::is_empty", deserialize_with = "read_names")]
    breaking: BTreeSet<TypeName>,
    /// The types at which it goes on when only other code than the user's handles them.
    #[serde(skip_serializing_if = "BTreeSet::is_empty", deserialize_with = "read_names")]
    continuing: BTreeSet<TypeName>,
    /// Whether it pauses where a type is thrown that is not in the list.
    #[serde(skip_serializing_if = "is_off")]
    breaks_at_others: bool,
    /// Whether it goes on at such a type.
    #[serde(skip_serializing_if = "is_off")]
    continues_at_others: bool,
}

/// One of the two things that the user chooses for an exception.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ExceptionChoice {
    /// Whether the program pauses where it is thrown.
    Break,
    /// Whether it goes on when only other code than the user's handles it.
    Continue,
}

impl ExceptionChoices {
    /// Returns `group` with its list and with what the user chose for each type.
    pub(crate) fn listed(&self, group: &'static ExceptionGroup) -> ListedGroup {
        let nothing = GroupChoices::default();
        let choices = self.0.get(group.id).unwrap_or(&nothing);
        let by_default = group.types.iter().filter(|name| !choices.deleted.contains(**name)).filter_map(|name| TypeName::parse(name).ok());
        // The settings file can say anything.
        let added = choices.added.iter().filter(|name| !group.has_by_default(name.as_str())).take(MAXIMUM_ADDED_TYPES).cloned();
        let listed = |is_added: bool| {
            move |name: TypeName| {
                let flags = ExceptionFlags { breaks: choices.breaking.contains(&name), continues: choices.continuing.contains(&name) };
                ListedType { name, flags, is_added }
            }
        };
        let mut types: Vec<ListedType> = by_default.map(listed(false)).chain(added.map(listed(true))).collect();
        types.sort_by_cached_key(|listed_type| listed_type.name.as_str().to_lowercase());
        ListedGroup { group, others: ExceptionFlags { breaks: choices.breaks_at_others, continues: choices.continues_at_others }, types }
    }

    /// Turns `choice` on or off for `target`, as `is_on` says. For a group that is for all types in its list and for the others (DEBUGRUN-065).
    pub(crate) fn choose(&mut self, target: &ExceptionTarget, choice: ExceptionChoice, is_on: bool) {
        let (ExceptionTarget::Group(group) | ExceptionTarget::Others(group) | ExceptionTarget::Type(group, _)) = target;
        let all = match target {
            ExceptionTarget::Group(_) if is_on => self.listed(group).types.into_iter().map(|listed| listed.name).collect(),
            ExceptionTarget::Group(_) | ExceptionTarget::Others(_) | ExceptionTarget::Type(..) => BTreeSet::new(),
        };
        self.change(group, |choices| {
            let (types, others) = match choice {
                ExceptionChoice::Break => (&mut choices.breaking, &mut choices.breaks_at_others),
                ExceptionChoice::Continue => (&mut choices.continuing, &mut choices.continues_at_others),
            };
            match target {
                ExceptionTarget::Group(_) => {
                    *types = all;
                    *others = is_on;
                }
                ExceptionTarget::Others(_) => *others = is_on,
                ExceptionTarget::Type(_, name) if is_on => drop(types.insert(name.clone())),
                ExceptionTarget::Type(_, name) => drop(types.remove(name)),
            }
        });
    }

    /// Adds the type `name` to the list of `group`, if it is not there, and makes the program pause where it is thrown (DEBUGRUN-066).
    ///
    /// # Errors
    ///
    /// Returns that the list has as many added types as it can have.
    pub(crate) fn add(&mut self, group: &'static ExceptionGroup, name: TypeName) -> Result<(), String> {
        let added_count = self.0.get(group.id).filter(|choices| !choices.added.contains(&name)).map_or(0, |choices| choices.added.len());
        if !group.has_by_default(name.as_str()) && added_count >= MAXIMUM_ADDED_TYPES {
            return Err(format!("At most {MAXIMUM_ADDED_TYPES} exception types can be added."));
        }
        self.change(group, |choices| {
            if group.has_by_default(name.as_str()) {
                choices.deleted.remove(&name);
            } else {
                choices.added.insert(name.clone());
            }
            choices.breaking.insert(name);
        });
        Ok(())
    }

    /// Takes the type `name` out of the list of `group`, with what the user chose for it (DEBUGRUN-066).
    pub(crate) fn delete(&mut self, group: &'static ExceptionGroup, name: TypeName) {
        self.change(group, |choices| {
            choices.breaking.remove(&name);
            choices.continuing.remove(&name);
            choices.added.remove(&name);
            if group.has_by_default(name.as_str()) {
                choices.deleted.insert(name);
            }
        });
    }

    /// Does `change` to what the user set in `group`, and keeps nothing of a group in which everything is as at first.
    fn change(&mut self, group: &ExceptionGroup, change: impl FnOnce(&mut GroupChoices)) {
        let mut choices = self.0.remove(group.id).unwrap_or_default();
        change(&mut choices);
        if choices != GroupChoices::default() {
            self.0.insert(group.id.to_owned(), choices);
        }
    }
}

/// Reads a list of types from the settings file and leaves out what is no name of a type, so that one wrong entry costs the user none of the others.
///
/// # Errors
///
/// Returns that there is no list.
fn read_names<'text, D: Deserializer<'text>>(deserializer: D) -> Result<BTreeSet<TypeName>, D::Error> {
    let entries: Vec<Value> = Vec::deserialize(deserializer)?;
    Ok(entries.iter().filter_map(Value::as_str).filter_map(|name| TypeName::parse(name).ok()).collect())
}

/// Returns whether `is_on` is off, which the settings file does not say.
#[expect(clippy::trivially_copy_pass_by_ref, reason = "serde passes the field as a reference")]
const fn is_off(is_on: &bool) -> bool {
    !*is_on
}

#[cfg(test)]
#[path = "../tests/unit/exception_choices.rs"]
mod tests;
