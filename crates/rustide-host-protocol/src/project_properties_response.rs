//! The [`ProjectPropertiesResponse`] type.

use crate::{ConfigurationPair, RequestId};

/// Answers a [`crate::ProjectPropertiesRequest`]: nothing about it follows.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProjectPropertiesResponse {
    /// The request this response ends.
    pub request_id: RequestId,
    /// How the request ended.
    pub outcome: ProjectPropertiesOutcome,
}

/// How a [`crate::ProjectPropertiesRequest`] ended.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum ProjectPropertiesOutcome {
    /// The project was evaluated.
    Evaluated {
        /// The properties in each pair, in the order of the request.
        configurations: Vec<EvaluatedConfiguration>,
        /// The full names of the types with a `Main` that a program can start with, sorted; empty while the language services do not know the project.
        startup_objects: Vec<String>,
        /// The global usings in the first pair, those of the project file and those that others bring, in the order in which MSBuild has them.
        global_usings: Vec<EvaluatedUsing>,
    },
    /// The frontend cancelled the request.
    Cancelled,
    /// The project could not be evaluated.
    Failed {
        /// Why, in the words of MSBuild or the SDK, passed through unchanged.
        message: String,
    },
}

/// What the properties of a project come to in one pair.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EvaluatedConfiguration {
    /// The pair.
    pub pair: ConfigurationPair,
    /// The properties that have a value there, in the order of the request. One that is missing has none.
    pub properties: Vec<EvaluatedProperty>,
}

/// What a property of a project comes to.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EvaluatedProperty {
    /// The name, as the request has it.
    pub name: String,
    /// What MSBuild makes of it.
    pub value: String,
    /// The value as the file that decides writes it, such as `$(MSBuildProjectName)`.
    pub written: String,
    /// The absolute path of that file, or `None` when no file sets the property, as with one of MSBuild's own.
    pub source_path: Option<String>,
}

/// A global using that a project has.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EvaluatedUsing {
    /// The namespace or type.
    pub name: String,
    /// The name that stands for it in the code, if it has one of its own.
    pub alias: Option<String>,
    /// Whether it brings the static members of a type.
    pub is_static: bool,
    /// The absolute path of the file that names it.
    pub source_path: String,
}

#[cfg(test)]
#[path = "../tests/unit/project_properties_response.rs"]
mod tests;
