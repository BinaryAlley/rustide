//! What is in a new C# file (FILEOP-019, FILEOP-026, FILEOP-029).

use rustide_language::NewFilePlace;

use crate::{csharp_keywords::keyword_classification, namespace_declarations::NamespaceDeclarations};

/// The first version of C# that knows a namespace for the whole file.
const FIRST_FILE_SCOPED_VERSION: u32 = 10;

/// Returns the text of a new C# file at `place`, with `\n` at the end of each line: the namespace, written as `declarations` says unless the project's language
/// version does not know that form, and an empty type named after the file.
pub(crate) fn csharp_new_file(place: &NewFilePlace, declarations: NamespaceDeclarations) -> String {
    let root_names = place.root_namespace.iter().flat_map(|namespace| namespace.split('.')).filter(|name| !name.is_empty());
    let namespace: Vec<String> = root_names.chain(place.folders.iter().map(String::as_str)).map(valid_name).collect();
    let namespace = namespace.join(".");
    let type_name = place.file_name.split('.').next().filter(|name| !name.is_empty()).map(valid_name);
    let declaration = type_name.map(|name| format!("internal {} {name}", if is_interface_name(&name) { "interface" } else { "class" }));
    if namespace.is_empty() {
        return declaration.map_or_default(|declaration| format!("{declaration}\n{{\n}}\n"));
    }
    let has_braces = match declarations {
        NamespaceDeclarations::BlockScoped => true,
        NamespaceDeclarations::FileScoped => place.language_version.as_deref().is_some_and(is_before_file_scoped),
    };
    match (has_braces, declaration) {
        (false, Some(declaration)) => format!("namespace {namespace};\n\n{declaration}\n{{\n}}\n"),
        (false, None) => format!("namespace {namespace};\n"),
        (true, Some(declaration)) => format!("namespace {namespace}\n{{\n    {declaration}\n    {{\n    }}\n}}\n"),
        (true, None) => format!("namespace {namespace}\n{{\n}}\n"),
    }
}

/// Returns `name` made into a valid name of C#: what cannot stand in one becomes `_`, one that begins with a digit gets `_` before it, and a keyword `@`.
fn valid_name(name: &str) -> String {
    let mut valid: String = name.chars().map(|character| if character.is_alphanumeric() { character } else { '_' }).collect();
    if valid.starts_with(char::is_numeric) {
        valid.insert(0, '_');
    } else if keyword_classification(&valid).is_some() {
        valid.insert(0, '@');
    }
    valid
}

/// Returns whether `name` is that of an interface: `I` and another capital letter.
fn is_interface_name(name: &str) -> bool {
    name.strip_prefix('I').is_some_and(|rest| rest.starts_with(char::is_uppercase))
}

/// Returns whether C# `version`, as a project names it, is below the first one with a namespace for the whole file. A name that stands for no number, such as
/// `latest`, is that of a current version, except for the two of the oldest versions.
fn is_before_file_scoped(version: &str) -> bool {
    let version = version.trim();
    let is_oldest = ["ISO-1", "ISO-2"].iter().any(|oldest| oldest.eq_ignore_ascii_case(version));
    let major = version.split('.').next().and_then(|number| number.parse::<u32>().ok());
    is_oldest || major.is_some_and(|major| major < FIRST_FILE_SCOPED_VERSION)
}

#[cfg(test)]
#[path = "../tests/unit/csharp_new_file.rs"]
mod tests;
