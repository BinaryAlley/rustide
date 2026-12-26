//! The [`PathPattern`] type.

use std::path::Path;

/// A pattern by which a project takes files in or leaves them out, such as `**/*.cs`, resolved against the project's folder.
/// [`ItemPattern`](rustide_host_protocol::ItemPattern) says what its characters mean.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PathPattern {
    /// The parts between the separators of the whole path, from the root on, in lower case.
    parts: Vec<PatternPart>,
}

/// What stands between two separators of a pattern.
#[derive(Debug, Clone, PartialEq, Eq)]
enum PatternPart {
    /// `**`: any number of folders.
    AnyFolders,
    /// One folder or file, whose name may have `?` and `*` in it.
    Name(String),
}

impl PathPattern {
    /// Returns `pattern` resolved against the folder whose [`path_names`] are `folder`, or `None` when it is empty and so matches nothing.
    pub(crate) fn new(pattern: &str, folder: &[String]) -> Option<Self> {
        let pattern = pattern.trim().to_lowercase();
        if pattern.is_empty() {
            return None;
        }
        let is_absolute = pattern.starts_with(['/', '\\']) || pattern.chars().nth(1) == Some(':');
        let own_folder = if is_absolute { &[] } else { folder };
        let mut parts: Vec<PatternPart> = own_folder.iter().cloned().map(PatternPart::Name).collect();
        for part in pattern.split(['/', '\\']).filter(|part| !part.is_empty() && *part != ".") {
            match part {
                ".." => {
                    parts.pop();
                }
                "**" => parts.push(PatternPart::AnyFolders),
                _ => parts.push(PatternPart::Name(part.to_owned())),
            }
        }
        // A pattern names files: `**` at its end takes every file below, and `*.*` also those without an extension.
        match parts.last_mut() {
            Some(PatternPart::AnyFolders) => parts.push(PatternPart::Name("*".to_owned())),
            Some(PatternPart::Name(name)) if name == "*.*" => "*".clone_into(name),
            Some(PatternPart::Name(_)) | None => {}
        }
        Some(Self { parts })
    }

    /// Returns whether the pattern matches the file whose [`path_names`] are `path`.
    pub(crate) fn matches(&self, path: &[String]) -> bool {
        matches_in_order(
            &self.parts,
            path,
            |part| *part == PatternPart::AnyFolders,
            |part, name| match part {
                PatternPart::AnyFolders => true,
                PatternPart::Name(pattern) => name_matches(pattern, name),
            },
        )
    }

    /// Returns the names that every file which the pattern matches begins with: those before the first one that is not the same for all.
    pub(crate) fn leading_names(&self) -> Vec<String> {
        let names = self.parts.iter().map_while(|part| match part {
            PatternPart::Name(name) if !name.contains(['*', '?']) => Some(name.clone()),
            PatternPart::Name(_) | PatternPart::AnyFolders => None,
        });
        names.collect()
    }

    /// Returns a file name that the last part of the pattern takes, such as `_.cs` for `**/*.cs`.
    pub(crate) fn sample_name(&self) -> String {
        match self.parts.last() {
            Some(PatternPart::Name(name)) => name.replace(['*', '?'], "_"),
            Some(PatternPart::AnyFolders) | None => String::new(),
        }
    }
}

/// Returns the names of the folders and the file that `path` consists of, from the root on, in lower case, with either separator between them.
pub(crate) fn path_names(path: &Path) -> Vec<String> {
    path.to_string_lossy().split(['/', '\\']).filter(|name| !name.is_empty()).map(str::to_lowercase).collect()
}

/// Returns whether `pattern`, which may have `?` and `*` in it, matches the whole of `name`.
fn name_matches(pattern: &str, name: &str) -> bool {
    let (pattern, name): (Vec<char>, Vec<char>) = (pattern.chars().collect(), name.chars().collect());
    matches_in_order(&pattern, &name, |character| *character == '*', |wanted, character| *wanted == '?' || wanted == character)
}

/// Returns whether `pattern` matches all of `text`, one after the other, where `is_any` says which elements of the pattern stand for any number of elements of
/// the text and `is_match` whether one of the others stands for one element. It only ever goes back to the last element that stands for any number, so the time
/// is at most the product of the two lengths, whatever the pattern is.
fn matches_in_order<Pattern, Text>(pattern: &[Pattern], text: &[Text], is_any: impl Fn(&Pattern) -> bool, is_match: impl Fn(&Pattern, &Text) -> bool) -> bool {
    let (mut pattern_index, mut text_index) = (0_usize, 0_usize);
    // The element after the last one that stands for any number, and the first element of the text that it does not stand for yet.
    let mut retry: Option<(usize, usize)> = None;
    while let Some(element) = text.get(text_index) {
        match pattern.get(pattern_index) {
            Some(wanted) if is_any(wanted) => {
                pattern_index += 1;
                retry = Some((pattern_index, text_index));
            }
            Some(wanted) if is_match(wanted, element) => {
                pattern_index += 1;
                text_index += 1;
            }
            Some(_) | None => {
                let Some((after_any, skipped_to)) = retry else { return false };
                pattern_index = after_any;
                text_index = skipped_to + 1;
                retry = Some((after_any, text_index));
            }
        }
    }
    pattern.get(pattern_index..).is_some_and(|rest| rest.iter().all(is_any))
}

#[cfg(test)]
#[path = "../tests/unit/path_pattern.rs"]
mod tests;
