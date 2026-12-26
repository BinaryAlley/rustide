//! The [`CreateProjectResponse`] type.

use crate::RequestId;

/// Ends a [`crate::CreateProjectRequest`] (NEWPROJ-085): nothing about it follows, and nothing is written any more.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CreateProjectResponse {
    /// The request this response ends.
    pub request_id: RequestId,
    /// How the request ended.
    pub outcome: CreateProjectOutcome,
}

/// How a [`crate::CreateProjectRequest`] ended.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum CreateProjectOutcome {
    /// All files are there.
    Created {
        /// The absolute paths of the project files, in the kind's order. There is at least one.
        project_paths: Vec<String>,
        /// The absolute path of the solution file, or `None` when no solution was asked for. No project is in it yet.
        solution_path: Option<String>,
        /// The absolute path of the file that the kind wants opened, if it names one.
        file_to_open: Option<String>,
        /// The steps that the kind asks for and that nobody does (NEWPROJ-060).
        left_out_steps: Vec<LeftOutStep>,
    },
    /// Nothing was planned and nothing was written.
    Refused {
        /// Why.
        reason: CreationRefusal,
    },
    /// The frontend cancelled the request before everything was done. Planned files can be there.
    Cancelled,
    /// The project could not be created. Planned files can be there.
    Failed {
        /// Why, in the words of the SDK.
        message: String,
    },
}

/// A step after the files are there that a kind asks for and that was not done.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LeftOutStep {
    /// What the step does, as the kind says it.
    pub description: Option<String>,
    /// What to do by hand instead, as the kind says it.
    pub instructions: Option<String>,
}

/// Why a host refused to create a project.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum CreationRefusal {
    /// There is no .NET SDK for the project's folder.
    NoSdk {
        /// The version that a `global.json` asks for, or `None` when none asks for one.
        requested_version: Option<String>,
        /// The absolute path of that `global.json`; `None` exactly when `requested_version` is.
        global_json_path: Option<String>,
    },
    /// The `global.json` that counts for the project's folder names places of SDKs, and none that lies there is run (NEWPROJ-114).
    SdkBroughtAlong {
        /// The absolute path of that `global.json`.
        global_json_path: String,
    },
    /// The .NET SDK that the project's folder chooses does not offer what was asked for.
    NotOffered {
        /// What is missing.
        missing: MissingOffer,
        /// Its name in the request.
        name: String,
        /// The version of the SDK.
        sdk_version: String,
        /// The absolute path of the `global.json` that chose the SDK, if one did.
        global_json_path: Option<String>,
    },
    /// An option cannot have the value that was chosen.
    InvalidOptionValue {
        /// The name of the option.
        name: String,
    },
    /// The kind demands an option that was not chosen.
    MissingOption {
        /// The name of the option.
        name: String,
    },
    /// The name of the project or of the solution is wrong (NEWPROJ-027, NEWPROJ-028).
    InvalidName {
        /// The name.
        name: String,
    },
    /// The folder of the project or of the solution is not an absolute path, or a file stands there.
    InvalidFolder {
        /// The path, as the request says it.
        path: String,
    },
    /// The kind would write outside the project's folder, or behind a link inside it (NEWPROJ-061).
    OutsideFolder {
        /// The absolute path of the first such file.
        path: String,
    },
    /// Something is already where a file has to go (NEWPROJ-061).
    AlreadyExists {
        /// The absolute path of the first such file.
        path: String,
    },
    /// The kind would write more than [`crate::ProjectMessageLimits::PLANNED_PATH_COUNT`] files and folders, or too much in them (NEWPROJ-088).
    TooManyFiles,
    /// The kind makes no project file.
    NoProject,
}

/// What a .NET SDK does not offer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MissingOffer {
    /// The kind of project.
    Kind,
    /// The framework.
    Framework,
    /// An option of the kind.
    Option,
}

#[cfg(test)]
#[path = "../tests/unit/create_project_response.rs"]
mod tests;
