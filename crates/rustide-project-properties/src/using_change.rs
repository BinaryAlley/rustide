//! The [`UsingChange`] type: what a change in the table of global usings does to the project file (PROJPROP-043).

use rustide_workspace::{GlobalUsing, ProjectProperties};

use crate::project_file::ProjectFile;

/// The row with the table, by which it is named where a row is.
pub(crate) const USINGS_ROW: &str = "global-usings";

/// The most characters that the name of a using may have.
const MAXIMUM_LENGTH: usize = 1_024;

/// The characters beside letters and digits that the name of a namespace or type can have, also of one with type arguments.
const NAME_CHARACTERS: [char; 11] = ['_', '.', ':', '<', '>', ',', ' ', '[', ']', '(', ')'];

/// One change of the global usings of a project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum UsingChange {
    /// This one is new.
    Add(GlobalUsing),
    /// One becomes another.
    Replace {
        /// What it says now.
        before: GlobalUsing,
        /// What it says then.
        after: GlobalUsing,
    },
    /// This one goes.
    Remove(GlobalUsing),
}

impl UsingChange {
    /// Returns what the list of steps calls it.
    pub(crate) const fn name(&self) -> &'static str {
        match self {
            Self::Add(_) => "Add Using",
            Self::Replace { .. } => "Change Using",
            Self::Remove(_) => "Delete Using",
        }
    }

    /// Returns `file` with the change made.
    ///
    /// # Errors
    ///
    /// Returns, as a sentence, that something else has changed the entry meanwhile.
    pub(crate) fn apply(&self, file: &ProjectFile) -> Result<ProjectProperties, String> {
        let properties = file.properties();
        let changed = match self {
            Self::Add(using) => Some(properties.with_using(using)),
            Self::Replace { before, after } => properties.with_changed_using(before, after),
            Self::Remove(using) => properties.without_using(using),
        };
        changed.ok_or_else(|| "The project file does not have this using any more.".to_owned())
    }
}

/// Returns the using of `name` with `alias`, of which an empty one is none.
///
/// # Errors
///
/// Returns, as a sentence, why there can be no such using.
pub(crate) fn checked_using(name: &str, alias: &str, is_static: bool) -> Result<GlobalUsing, String> {
    let (name, alias) = (name.trim(), alias.trim());
    if name.is_empty() {
        return Err("Type the namespace or type that every file is to know.".to_owned());
    }
    if name.chars().count().max(alias.chars().count()) > MAXIMUM_LENGTH {
        return Err(format!("The name and the alias of a using can have at most {MAXIMUM_LENGTH} characters."));
    }
    // The name goes into code that a build writes, and MSBuild would take a semicolon for the end of it.
    if !name.chars().all(|letter| letter.is_alphanumeric() || NAME_CHARACTERS.contains(&letter)) {
        return Err(format!("\"{name}\" is no name of a namespace or type."));
    }
    let begins_well = alias.is_empty() || alias.starts_with(|letter: char| letter.is_alphabetic() || letter == '_');
    if !begins_well || !alias.chars().all(|letter| letter.is_alphanumeric() || letter == '_') {
        return Err(format!("\"{alias}\" is no name, so it cannot be an alias."));
    }
    if is_static && !alias.is_empty() {
        return Err("C# knows no static using with an alias. Choose one of the two.".to_owned());
    }
    Ok(GlobalUsing { name: name.to_owned(), alias: (!alias.is_empty()).then(|| alias.to_owned()), is_static })
}

#[cfg(test)]
#[path = "../tests/unit/using_change.rs"]
mod tests;
