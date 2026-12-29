//! The [`PackageFailure`] type.

/// Why a request about packages failed.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum PackageFailure {
    /// There is no .NET SDK for the folder, and so no NuGet (NUGET-049).
    NoSdk {
        /// The version that a `global.json` asks for, or `None` when none asks for one.
        requested_version: Option<String>,
        /// The absolute path of that `global.json`; `None` exactly when `requested_version` is.
        global_json_path: Option<String>,
    },
    /// The `global.json` that counts for the folder names places of SDKs, and none that lies there is run (NEWPROJ-114).
    SdkBroughtAlong {
        /// The absolute path of that `global.json`.
        global_json_path: String,
    },
    /// The configuration files name no source like this, or it is switched off.
    UnknownSource,
    /// The configuration files map the package to other sources, so this one was not asked (NUGET-062).
    NotMapped,
    /// The source did not give what was asked for.
    Source {
        /// What is wrong with it.
        trouble: PackageSourceTrouble,
        /// NuGet's words, without the address of the source, an account or a password (NUGET-061).
        message: String,
    },
    /// Something else went wrong, such as a configuration file that cannot be read.
    Failed {
        /// Why, in the words of NuGet or the system, without secrets like the above.
        message: String,
    },
}

/// What is wrong with a source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PackageSourceTrouble {
    /// It did not answer in the time that the request gave it (NUGET-048).
    TimedOut,
    /// It could not be reached, or its folder is not there.
    Unreachable,
    /// It wants an account, or another one than the configuration files hold (NUGET-059).
    NeedsSigningIn,
    /// It does not offer what was asked for, such as searching.
    NotOffered,
    /// It answered with an error or with something that is no answer.
    InvalidAnswer,
}

#[cfg(test)]
#[path = "../tests/unit/package_failure.rs"]
mod tests;
