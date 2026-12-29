//! The [`ProjectPropertiesRequest`] type.

use crate::RequestId;

/// Asks what properties of a project come to, in several of its configurations (PROJPROP-021, PROJPROP-022).
///
/// The host answers with one [`crate::ProjectPropertiesResponse`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProjectPropertiesRequest {
    /// Identifies this request.
    pub request_id: RequestId,
    /// The absolute path of the solution file, or of the project itself without a solution. Its folder chooses the .NET SDK.
    pub solution_path: String,
    /// The absolute path of the project file.
    pub project_path: String,
    /// The project's own configurations and platforms to evaluate it in: at least one, and at most [`Self::MAXIMUM_PAIR_COUNT`].
    pub pairs: Vec<ConfigurationPair>,
    /// The names of the properties, at most [`Self::MAXIMUM_NAME_COUNT`].
    pub names: Vec<String>,
}

/// A configuration and a platform of a project, as the project names them.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ConfigurationPair {
    /// The configuration, such as `Debug`.
    pub configuration: String,
    /// The platform, such as `AnyCPU`.
    pub platform: String,
}

impl ProjectPropertiesRequest {
    /// The most properties that one request names.
    pub const MAXIMUM_NAME_COUNT: usize = 256;
    /// The most pairs that one request names.
    pub const MAXIMUM_PAIR_COUNT: usize = 64;
}

#[cfg(test)]
#[path = "../tests/unit/project_properties_request.rs"]
mod tests;
