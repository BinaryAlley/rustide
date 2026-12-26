//! What the state `new-project.kinds` says of a kind of project: [`kind_state`] (NEWPROJ-036, NEWPROJ-092).

use std::cmp::Ordering;

use rustide_host_protocol::{OfferedProjectKind, ProjectKindFramework};
use serde_json::{Value, json};

/// Returns `kind` as state, with its editions and their options when it `has_editions`.
pub(crate) fn kind_state(kind: &OfferedProjectKind, has_editions: bool) -> Value {
    let mut state = json!({
        "kind": kind.short_names.first(),
        "shortNames": kind.short_names,
        "language": kind.language,
        "name": kind.name,
        "description": kind.description,
        "labels": kind.labels,
        "suggestedName": kind.suggested_name,
        "frameworks": frameworks(kind).into_iter().map(|framework| json!({ "value": framework.value, "name": framework.name })).collect::<Vec<_>>(),
    });
    if has_editions && let Some(fields) = state.as_object_mut() {
        fields.insert("editions".to_owned(), json!(kind.editions));
    }
    state
}

/// Returns the frameworks of all editions of `kind`, each once, the oldest first and .NET Standard in front (NEWPROJ-036).
pub(crate) fn frameworks(kind: &OfferedProjectKind) -> Vec<&ProjectKindFramework> {
    let mut frameworks: Vec<&ProjectKindFramework> = Vec::new();
    // The newest edition comes first, and its name for a framework counts.
    for framework in kind.editions.iter().flat_map(|edition| &edition.frameworks) {
        if !frameworks.iter().any(|known| known.value == framework.value) {
            frameworks.push(framework);
        }
    }
    frameworks.sort_by(|first, second| compare(&first.value, &second.value));
    frameworks
}

/// Returns the newest framework of all editions of `kind`, if it has any. One that is written in an unknown way counts only when there is no other.
pub(crate) fn newest_framework(kind: &OfferedProjectKind) -> Option<&ProjectKindFramework> {
    let frameworks = frameworks(kind);
    frameworks.iter().rfind(|framework| age(&framework.value).is_some()).or_else(|| frameworks.first()).copied()
}

/// Compares two frameworks by their age. Those that are written in an unknown way are the same age and come last, in the order of the kind.
fn compare(first: &str, second: &str) -> Ordering {
    match (age(first), age(second)) {
        (Some(first), Some(second)) => first.cmp(&second),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    }
}

/// Returns the family of the framework `value`, such as `net11.0`, by its age, and its version, or `None` when it is written in another way.
fn age(value: &str) -> Option<(u8, Vec<u32>)> {
    let value = value.split('-').next().unwrap_or_default().to_ascii_lowercase();
    let (family, version) = if let Some(version) = value.strip_prefix("netstandard") {
        (0, version.to_owned())
    } else if let Some(version) = value.strip_prefix("netcoreapp") {
        (2, version.to_owned())
    } else {
        let version = value.strip_prefix("net")?;
        // The .NET Framework is written without periods, such as `net48`, where each digit is a part of the version.
        if version.contains('.') { (3, version.to_owned()) } else { (1, version.chars().map(String::from).collect::<Vec<_>>().join(".")) }
    };
    let parts: Option<Vec<u32>> = version.split('.').map(|part| part.parse().ok()).collect();
    parts.map(|parts| (family, parts))
}

#[cfg(test)]
#[path = "../tests/unit/kind_state.rs"]
mod tests;
