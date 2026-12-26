//! The [`RememberedOptions`] type.

use rustide_host_protocol::ChosenProjectOption;

use crate::{kind_name::KindName, wanted_creation::WantedCreation};

/// The framework and the options that a person's projects were created with in this session, with which the third page of the dialog begins (NEWPROJ-109).
#[derive(Debug, Clone, Default)]
pub(crate) struct RememberedOptions {
    /// The last framework.
    framework: Option<String>,
    /// What was chosen the last time for each kind.
    options: Vec<(KindName, Vec<ChosenProjectOption>)>,
}

impl RememberedOptions {
    /// Returns the value of the last framework.
    pub(crate) fn framework(&self) -> Option<&str> {
        self.framework.as_deref()
    }

    /// Returns what was chosen the last time for the kind called `name`.
    pub(crate) fn of(&self, name: &KindName) -> &[ChosenProjectOption] {
        self.options.iter().find(|(known, _)| known.is_same_kind(name)).map_or(&[], |(_, options)| options.as_slice())
    }

    /// Takes over the choices of `wanted`, which a person has created.
    pub(crate) fn note(&mut self, wanted: &WantedCreation) {
        if wanted.framework.is_some() {
            self.framework.clone_from(&wanted.framework);
        }
        let name = KindName { kind: wanted.kind.clone(), language: wanted.language.clone(), group: wanted.group.clone() };
        self.options.retain(|(known, _)| !known.is_same_kind(&name));
        self.options.push((name, wanted.options.clone()));
    }
}

#[cfg(test)]
#[path = "../tests/unit/remembered_options.rs"]
mod tests;
