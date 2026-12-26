//! What people and agents read about what a language host for projects says (NEWPROJ-046, NEWPROJ-094, NEWPROJ-100): in our own words, without the places that
//! an agent may not know, and without what only the SDK can answer for.

use std::path::PathBuf;

use rustide_host_protocol::{CreationRefusal, MissingOffer};
use rustide_user_interface::TextByReader;

/// What an agent reads in the place of the words of the SDK.
const NOT_REPEATED: &str =
    "The .NET SDK could not do this. Only the user can read what it said, because it can name places outside the folders AI agents may use.";

/// What an agent reads of a creation that failed when it must not know why.
pub(crate) const NOT_CREATED: &str = "The project could not be created.";

/// Returns the sentence about what the SDK said when it failed.
pub(crate) fn sdk_failed(message: &str) -> TextByReader {
    TextByReader::new(format!("The .NET SDK could not do this: {message}")).or_for_agents(NOT_REPEATED)
}

/// Returns the sentence about a host that broke off or cannot be started, for `reason`, which can name any place.
pub(crate) fn broken_off(reason: String) -> TextByReader {
    TextByReader::new(reason).or_for_agents("The language host broke off or could not be started. Only the user can read why.")
}

/// Returns the sentence that there is no SDK, although the `global.json` at `global_json_path`, if there is one, asks for `requested_version`.
pub(crate) fn no_sdk(requested_version: Option<&str>, global_json_path: Option<String>) -> TextByReader {
    let Some(version) = requested_version else {
        return TextByReader::new("The .NET SDK is needed to create projects and was not found.");
    };
    let without_place = format!("The .NET SDK {version}, for which a global.json asks, was not found.");
    match global_json_path {
        Some(path) => TextByReader::new(format!("The .NET SDK {version}, for which {path} asks, was not found.")).or_without(vec![path.into()], without_place),
        None => TextByReader::new(without_place),
    }
}

/// Returns the sentence that the `global.json` at `global_json_path` can bring an SDK along, which is not run (NEWPROJ-114, NEWPROJ-115): it names places
/// of SDKs, cannot be read as a whole, or lies above the language host.
pub(crate) fn sdk_brought_along(global_json_path: String) -> TextByReader {
    let text = |file: &str| {
        format!(
            "{file} can name places where .NET SDKs are to be looked for. Rustide creates projects only with an installed SDK, so that no program from such a place runs."
        )
    };
    TextByReader::new(text(&global_json_path)).or_without(vec![global_json_path.into()], text("A global.json"))
}

/// Returns the sentence about a kind of project that the SDK `sdk_version` does not have: the one called `kind`, or it in `language` when it has another one.
pub(crate) fn no_kind(kind: &str, language: Option<&str>, sdk_version: &str) -> TextByReader {
    TextByReader::new(match language {
        Some(language) => format!("The .NET SDK {sdk_version} offers the kind of project {kind}, but not for {language}."),
        None => format!("The .NET SDK {sdk_version} offers no kind of project called {kind}."),
    })
}

/// Returns the sentence about `refusal`.
pub(crate) fn refused(refusal: CreationRefusal) -> TextByReader {
    let about_place = |text: &dyn Fn(&str) -> String, path: String, other: &str| {
        let place = PathBuf::from(&path);
        TextByReader::new(text(&path)).or_without(vec![place], other)
    };
    match refusal {
        CreationRefusal::NoSdk { requested_version, global_json_path } => no_sdk(requested_version.as_deref(), global_json_path),
        CreationRefusal::SdkBroughtAlong { global_json_path } => sdk_brought_along(global_json_path),
        CreationRefusal::NotOffered { missing, name, sdk_version, global_json_path } => not_offered(missing, &name, &sdk_version, global_json_path),
        CreationRefusal::InvalidOptionValue { name } => TextByReader::new(format!("The option {name} cannot have this value.")),
        CreationRefusal::MissingOption { name } => TextByReader::new(format!("This kind of project needs the option {name}.")),
        CreationRefusal::InvalidName { name } => TextByReader::new(format!("{name} cannot be the name of a project or a solution.")),
        CreationRefusal::InvalidFolder { path } => {
            about_place(&|place| format!("{place} cannot be the folder of a project."), path, "This cannot be the folder of a project.")
        }
        CreationRefusal::OutsideFolder { path } => about_place(
            &|place| format!("This kind of project would write {place}, which is outside the project's folder. Nothing was created."),
            path,
            "This kind of project would write a file outside the project's folder. Nothing was created.",
        ),
        CreationRefusal::AlreadyExists { path } => about_place(
            &|place| format!("{place} is there already, and nothing is replaced. Nothing was created."),
            path,
            "A file of this kind of project is there already, and nothing is replaced. Nothing was created.",
        ),
        CreationRefusal::TooManyFiles => TextByReader::new(
            "This kind of project has more files, or more in them, than Rustide creates at once (10,000 files and folders, 256 MB). Nothing was created.",
        ),
        CreationRefusal::NoProject => TextByReader::new("This kind makes no project file. Nothing was created."),
    }
}

/// Returns whether the sentence about `refusal` tells something of the kind of project itself, which can be one of the user's own (NEWPROJ-097).
pub(crate) const fn tells_of_kind(refusal: &CreationRefusal) -> bool {
    match refusal {
        CreationRefusal::NotOffered { .. } | CreationRefusal::InvalidOptionValue { .. } | CreationRefusal::MissingOption { .. } => true,
        CreationRefusal::NoSdk { .. }
        | CreationRefusal::SdkBroughtAlong { .. }
        | CreationRefusal::InvalidName { .. }
        | CreationRefusal::InvalidFolder { .. }
        | CreationRefusal::OutsideFolder { .. }
        | CreationRefusal::AlreadyExists { .. }
        | CreationRefusal::TooManyFiles
        | CreationRefusal::NoProject => false,
    }
}

/// Returns the sentence that the SDK `sdk_version`, which the `global.json` at `global_json_path` chose if there is one, does not have `missing` with `name`.
fn not_offered(missing: MissingOffer, name: &str, sdk_version: &str, global_json_path: Option<String>) -> TextByReader {
    let what = match missing {
        MissingOffer::Kind => format!("the kind of project {name}"),
        MissingOffer::Framework => format!("the framework {name} for this kind of project"),
        MissingOffer::Option => format!("the option {name} for this kind of project"),
    };
    let without_place = format!("The .NET SDK {sdk_version} does not offer {what}.");
    match global_json_path {
        Some(path) => TextByReader::new(format!("{without_place} {path} chose this SDK.")).or_without(vec![path.into()], without_place),
        None => TextByReader::new(without_place),
    }
}

#[cfg(test)]
#[path = "../tests/unit/host_sentence.rs"]
mod tests;
