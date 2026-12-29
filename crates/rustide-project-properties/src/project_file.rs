//! The [`ProjectFile`] type.

use std::{collections::BTreeMap, path::Path};

use rustide_host_protocol::ConfigurationPair;
use rustide_workspace::{BuildEvent, BuildEventEntry, ProjectConfigurations, ProjectProperties, PropertyEntry, PropertyScope, UsingEntry};

use crate::{package_license::LICENSE_ADDRESS, property_row::PropertyRow, property_table::all_rows};

/// The property with several frameworks, in whose place the one framework cannot be chosen.
pub(crate) const SEVERAL_FRAMEWORKS: &str = "TargetFrameworks";

/// What the page needs of the text of a project file. Reading it takes the text apart many times, so it is work for the background; what it holds is found
/// at once.
#[derive(Debug, Clone)]
pub(crate) struct ProjectFile {
    /// The text, which can be changed.
    properties: ProjectProperties,
    /// The entries of each property that has any, in the order of the file.
    entries: BTreeMap<&'static str, Vec<PropertyEntry>>,
    /// What happens before a build and after it.
    events: [(BuildEvent, BuildEventEntry); 2],
    /// The global usings that it names, in its order.
    usings: Vec<UsingEntry>,
    /// The configurations of the project.
    configurations: Vec<String>,
    /// Its platforms.
    platforms: Vec<String>,
}

impl ProjectFile {
    /// Reads the text `text` of the project file at `path`.
    ///
    /// # Errors
    ///
    /// Returns, as a sentence, why it is not a project file.
    pub(crate) fn read(path: &Path, text: &str) -> Result<Self, String> {
        let properties = ProjectProperties::parse(path, text).map_err(|error| error.to_string())?;
        let known = ProjectConfigurations::parse(text).unwrap_or_default();
        let entries = property_names().into_iter().map(|name| (name, properties.entries(name))).filter(|(_, found)| !found.is_empty()).collect();
        let events = [BuildEvent::Before, BuildEvent::After].map(|event| (event, properties.event(event)));
        let usings = properties.usings();
        Ok(Self { properties, entries, events, usings, configurations: known.configurations().to_vec(), platforms: known.platforms().to_vec() })
    }

    /// Returns the text with what can be changed in it.
    pub(crate) const fn properties(&self) -> &ProjectProperties {
        &self.properties
    }

    /// Returns the global usings that the file names (PROJPROP-043).
    pub(crate) fn usings(&self) -> &[UsingEntry] {
        &self.usings
    }

    /// Returns the configurations of the project.
    pub(crate) fn configurations(&self) -> &[String] {
        &self.configurations
    }

    /// Returns the platforms of the project.
    pub(crate) fn platforms(&self) -> &[String] {
        &self.platforms
    }

    /// Returns every configuration with every platform.
    pub(crate) fn pairs(&self) -> Vec<ConfigurationPair> {
        let of_configuration = |configuration: &String| {
            let configuration = configuration.clone();
            self.platforms.iter().map(move |platform| ConfigurationPair { configuration: configuration.clone(), platform: platform.clone() })
        };
        self.configurations.iter().flat_map(of_configuration).collect()
    }

    /// Returns the entries for the property `name`.
    pub(crate) fn entries(&self, name: &str) -> &[PropertyEntry] {
        self.entries.get(name).map_or(&[], Vec::as_slice)
    }

    /// Returns the value that the file gives the property `name` in `pair`, as far as that can be told without MSBuild. The last entry counts.
    pub(crate) fn value(&self, name: &str, pair: &ConfigurationPair) -> Option<&str> {
        self.entries(name).iter().rev().find(|entry| applies(&entry.scope, pair)).map(|entry| entry.value.as_str())
    }

    /// Returns the condition of the last entry for the property `name` that only MSBuild can tell, if there is one.
    pub(crate) fn other_condition(&self, name: &str) -> Option<&str> {
        self.entries(name).iter().rev().find_map(|entry| match &entry.scope {
            PropertyScope::Condition(condition) => Some(condition.as_str()),
            PropertyScope::Always | PropertyScope::Pair(_) => None,
        })
    }

    /// Returns whether the property `name` has an entry of its own for `pair` alone.
    pub(crate) fn has_own_entry(&self, name: &str, pair: &ConfigurationPair) -> bool {
        self.entries(name).iter().any(|entry| matches!(entry.scope, PropertyScope::Pair(_)) && applies(&entry.scope, pair))
    }

    /// Returns what the file does at `event`.
    pub(crate) fn event(&self, event: BuildEvent) -> &BuildEventEntry {
        let [(_, before), (_, after)] = &self.events;
        match event {
            BuildEvent::Before => before,
            BuildEvent::After => after,
        }
    }
}

/// Returns the name of every property behind a row, and of those without one that the page has to know: several frameworks, and the address of a license.
pub(crate) fn property_names() -> Vec<&'static str> {
    let mut names: Vec<&'static str> = all_rows().filter_map(|(.., row)| PropertyRow::property(row)).chain([SEVERAL_FRAMEWORKS, LICENSE_ADDRESS]).collect();
    names.sort_unstable();
    names.dedup();
    names
}

/// Returns whether `first` and `second` are the same pair. MSBuild compares names without regard to upper and lower case.
pub(crate) fn is_same_pair(first: &ConfigurationPair, second: &ConfigurationPair) -> bool {
    first.configuration.eq_ignore_ascii_case(&second.configuration) && first.platform.eq_ignore_ascii_case(&second.platform)
}

/// Returns whether an entry with `scope` counts in `pair`, as far as that can be told without MSBuild.
fn applies(scope: &PropertyScope, pair: &ConfigurationPair) -> bool {
    match scope {
        PropertyScope::Always => true,
        PropertyScope::Pair(own) => is_same_pair(own, pair),
        PropertyScope::Condition(_) => false,
    }
}

#[cfg(test)]
#[path = "../tests/unit/project_file.rs"]
mod tests;
