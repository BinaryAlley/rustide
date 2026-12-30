//! The [`EvaluatedProject`] type.

use crate::{ItemPattern, PackageReference, ProjectItem, RestoreFiles, StartTarget};

/// What MSBuild evaluation found in one project: its kind, its files and folders, and what it depends on.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EvaluatedProject {
    /// Whether the project uses the web SDK.
    pub is_web_project: bool,
    /// Whether the project is a test project.
    pub is_test_project: bool,
    /// Whether the project is an SDK-style project, which shows its dependencies as a Dependencies node.
    pub is_sdk_style: bool,
    /// The folder, relative to the project folder, that holds the project's properties files, such as `Properties`.
    pub properties_folder: Option<String>,
    /// The target frameworks, such as `net10.0`.
    pub target_frameworks: Vec<String>,
    /// The namespace that the types of the project's own folder belong to, such as `Sample.Library`; `None` when the project names none.
    pub root_namespace: Option<String>,
    /// The version of the project's language, as the project or its SDK names it, such as `14.0` or `latest`; the lowest one when it has several target
    /// frameworks. `None` when nothing names one.
    pub language_version: Option<String>,
    /// The files and folders the project shows.
    pub items: Vec<ProjectItem>,
    /// What decides by itself which files are items of the project; empty for a project that lists each of its files.
    pub item_patterns: Vec<ItemPattern>,
    /// The packages the project references.
    pub package_references: Vec<PackageReference>,
    /// The absolute paths of the projects the project references.
    pub project_references: Vec<String>,
    /// The shared frameworks the project references, such as `Microsoft.AspNetCore.App`.
    pub framework_references: Vec<String>,
    /// The absolute paths of the analyzer assemblies the project references.
    pub analyzers: Vec<String>,
    /// How the program that the project builds is started; `None` for a project that builds no program, such as a library.
    pub start_target: Option<StartTarget>,
    /// What a restore of its packages reads and where it writes to; `None` when nothing is restored for the project.
    pub restore: Option<RestoreFiles>,
    /// The absolute paths of the files outside the .NET SDK that the evaluation read, or would have read if they had been there: the project file, what it and
    /// its imports import, and what their conditions look for. `None`, which is not written, when they are not known (MCPOPTIONS-061).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_files: Option<Vec<String>>,
    /// The name of the assembly that the project builds, without an extension, such as `Sample.Library`. `None`, which is not written, when nothing names one
    /// (COVERAGE-060).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assembly_name: Option<String>,
}

#[cfg(test)]
#[path = "../tests/unit/evaluated_project.rs"]
mod tests;
