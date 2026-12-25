//! The [`NameChange`] type.

use std::path::PathBuf;

use rustide_commands::CommandArguments;

use crate::{
    configuration_model::ConfigurationModel,
    configuration_service::{EditKind, Renaming, parse_bool},
};

/// Creating or renaming a configuration or platform (BUILDCONFIG-041 to BUILDCONFIG-045), as a command or a dialog asks for it. It is tried on a copy of the
/// model as well, to find out what an agent needs for it (BUILDCONFIG-062).
#[derive(Debug, Clone)]
pub(crate) struct NameChange {
    /// Whether it is about a configuration or a platform.
    pub kind: EditKind,
    /// The project whose name it is, or `None` for the solution.
    pub project: Option<PathBuf>,
    /// What is done.
    pub action: NameAction,
}

/// What a [`NameChange`] does.
#[derive(Debug, Clone)]
pub(crate) enum NameAction {
    /// Creates a name.
    Create(NameCreation),
    /// Gives a name another text.
    Rename(Renaming),
}

/// A name to create.
#[derive(Debug, Clone)]
pub(crate) struct NameCreation {
    /// The name.
    pub name: String,
    /// The name whose settings it gets, or `None` for none.
    pub copy_from: Option<String>,
    /// Whether the projects get the name as well, or the solution when it is a project's name.
    pub create_in_projects: bool,
}

impl NameChange {
    /// Returns the creation of a name of `kind` that `arguments` of a command ask for.
    ///
    /// # Errors
    ///
    /// Returns which argument is missing or cannot be read.
    pub(crate) fn creation(kind: EditKind, arguments: &CommandArguments) -> Result<Self, String> {
        let creation = NameCreation {
            name: arguments.get("name").ok_or_else(|| "The command needs a name.".to_owned())?.to_owned(),
            copy_from: arguments.get("copyFrom").map(str::to_owned),
            create_in_projects: parse_bool(arguments.get("createInProjects").unwrap_or("false"))?,
        };
        Ok(Self { kind, project: arguments.get("project").map(PathBuf::from), action: NameAction::Create(creation) })
    }

    /// Returns the renaming of a name of `kind` that `arguments` of a command ask for.
    ///
    /// # Errors
    ///
    /// Returns which argument is missing.
    pub(crate) fn renaming(kind: EditKind, arguments: &CommandArguments) -> Result<Self, String> {
        let renaming = Renaming {
            original: arguments.get("oldName").ok_or_else(|| "The command needs the old name.".to_owned())?.to_owned(),
            text: arguments.get("name").ok_or_else(|| "The command needs a new name.".to_owned())?.to_owned(),
        };
        Ok(Self { kind, project: arguments.get("project").map(PathBuf::from), action: NameAction::Rename(renaming) })
    }

    /// Makes the change in `model`.
    ///
    /// # Errors
    ///
    /// Returns why the name cannot be created or changed.
    pub(crate) fn apply(&self, model: &mut ConfigurationModel) -> Result<(), String> {
        match &self.action {
            NameAction::Create(creation) => {
                let (name, copy_from, is_wide) = (creation.name.as_str(), creation.copy_from.as_deref(), creation.create_in_projects);
                match (&self.project, self.kind) {
                    (None, EditKind::Configurations) => model.create_configuration(name, copy_from, is_wide),
                    (None, EditKind::Platforms) => model.create_platform(name, copy_from, is_wide),
                    (Some(path), EditKind::Configurations) => model.create_project_configuration(path, name, copy_from, is_wide),
                    (Some(path), EditKind::Platforms) => model.create_project_platform(path, name, copy_from, is_wide),
                }
            }
            NameAction::Rename(renaming) => match self.kind {
                EditKind::Configurations => model.rename_configuration(self.project.as_deref(), &renaming.original, &renaming.text),
                EditKind::Platforms => model.rename_platform(self.project.as_deref(), &renaming.original, &renaming.text),
            },
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/name_change.rs"]
mod tests;
