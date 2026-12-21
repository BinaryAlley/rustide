//! Checking branch names against Git's rules and the branches that exist (GITBRANCH-041, GITBRANCH-050).

use std::path::Path;

use rustide_platform::ignores_letter_case;

/// Returns the name as the dialog holds it while the user types: every space becomes a hyphen (GITBRANCH-041).
pub(crate) fn typed_name(text: &str) -> String {
    text.replace(' ', "-")
}

/// Returns why `name` cannot be a branch name, in a sentence of our own words, or `None` when Git accepts it (GITBRANCH-041).
pub(crate) fn name_rules_problem(name: &str) -> Option<&'static str> {
    if name.is_empty() {
        return Some("Enter a branch name.");
    }
    if name == "HEAD" {
        return Some("A branch name cannot be HEAD.");
    }
    if name.starts_with('-') {
        return Some("A branch name cannot begin with a dash.");
    }
    if name == "@" {
        return Some("A branch name cannot be just @.");
    }
    if name.chars().any(|character| character == ' ' || character.is_control() || "~^:?*[\\".contains(character)) {
        return Some("A branch name cannot contain spaces, control characters or any of ~ ^ : ? * [ \\.");
    }
    if name.contains("..") || name.ends_with('.') {
        return Some("A branch name cannot contain two dots in a row or end with a dot.");
    }
    if name.contains("@{") {
        return Some("A branch name cannot contain @{.");
    }
    if name == "." || name.starts_with('/') || name.ends_with('/') || name.contains("//") {
        return Some("A branch name cannot begin or end with a slash, have two slashes in a row or be only a dot.");
    }
    for part in name.split('/') {
        if part.starts_with('.') {
            return Some("No part of a branch name can begin with a dot.");
        }
        if Path::new(part).extension().is_some_and(|extension| extension.eq_ignore_ascii_case("lock")) {
            return Some("No part of a branch name can end with .lock.");
        }
    }
    None
}

/// Returns why the local branch `name` cannot be made, in a sentence of our own words, or `None` when it can (GITBRANCH-041).
///
/// `ignored` is a local branch that is being renamed, whose present name is not in the way.
pub(crate) fn branch_name_problem(name: &str, existing_locals: &[&str], ignored: Option<&str>) -> Option<String> {
    if let Some(problem) = name_rules_problem(name) {
        return Some(problem.to_owned());
    }
    let are_same = |one: &str, other: &str| if ignores_letter_case() { one.eq_ignore_ascii_case(other) } else { one == other };
    let stands_in_the_way = |one: &str, other: &str| {
        let (shorter, longer) = if one.len() <= other.len() { (one, other) } else { (other, one) };
        shorter.len() < longer.len()
            && longer.get(..shorter.len()).is_some_and(|prefix| are_same(prefix, shorter))
            && longer.get(shorter.len()..).is_some_and(|rest| rest.starts_with('/'))
    };
    for existing in existing_locals.iter().filter(|existing| Some(**existing) != ignored) {
        if are_same(name, existing) {
            return Some("A branch with this name exists already.".to_owned());
        }
        if stands_in_the_way(name, existing) {
            return Some("Another branch's name stands in the way of this one.".to_owned());
        }
    }
    None
}

#[cfg(test)]
#[path = "../tests/unit/branch_name.rs"]
mod tests;
