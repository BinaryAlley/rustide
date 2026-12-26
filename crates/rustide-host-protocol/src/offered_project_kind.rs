//! The [`OfferedProjectKind`] type.

use crate::ProjectKindOption;

/// A kind of project that the .NET SDK can create, in one language (NEWPROJ-082).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OfferedProjectKind {
    /// Names the kind together with `language`, in every version of the SDK. The frontend does not take it apart.
    pub group: String,
    /// The language, such as `C#`, or `None` when the kind says none.
    pub language: Option<String>,
    /// The names for `dotnet new`, such as `console`, the main one first. There is at least one.
    pub short_names: Vec<String>,
    /// The name, such as `Console App`, in English.
    pub name: String,
    /// The author's description, in English.
    pub description: Option<String>,
    /// The types that the kind gives itself, such as `Common` and `Console`, in its order. The language is not among them.
    pub labels: Vec<String>,
    /// The project name that the kind suggests, as it says it, such as `ConsoleApp1`.
    pub suggested_name: Option<String>,
    /// The editions of the kind, the newest first. There is at least one. The first one that offers a framework is used for it.
    pub editions: Vec<ProjectKindEdition>,
}

/// The edition of an [`OfferedProjectKind`] that one version of the .NET SDK brought.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProjectKindEdition {
    /// The frameworks to choose from, in the kind's order. None when the kind lets nobody choose.
    pub frameworks: Vec<ProjectKindFramework>,
    /// The other options, in the kind's order.
    pub options: Vec<ProjectKindOption>,
}

/// A framework that a [`ProjectKindEdition`] can create a project for.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProjectKindFramework {
    /// What names it in a [`crate::CreateProjectRequest`], such as `net11.0`.
    pub value: String,
    /// What the dialog shows, such as `.NET 11.0`.
    pub name: String,
}

#[cfg(test)]
#[path = "../tests/unit/offered_project_kind.rs"]
mod tests;
