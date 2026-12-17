//! Which files of a folder nest under which: MSBuild's `DependentUpon` and the default nesting rule.

use std::collections::HashMap;

/// Returns, for each of `files` (one folder's file names, with the `DependentUpon` file name each gives, if any), the
/// index of the file it nests under, or `None` for a file shown directly in the folder.
///
/// `DependentUpon` wins. Otherwise a file named `<base>.<anything>.<extension>` nests under `<base>.<extension>` in the
/// same folder, the longest matching base first, except for C# files. Cycles are broken by showing their files
/// directly in the folder.
pub(crate) fn nest_files(files: &[(&str, Option<&str>)]) -> Vec<Option<usize>> {
    let index_by_name: HashMap<String, usize> = files.iter().enumerate().map(|(index, (name, _))| (name.to_lowercase(), index)).collect();
    let mut parents: Vec<Option<usize>> = files
        .iter()
        .enumerate()
        .map(|(index, (name, dependent_upon))| {
            let by_metadata = dependent_upon.and_then(|parent| index_by_name.get(&file_name_of(parent).to_lowercase()).copied());
            by_metadata.or_else(|| parent_by_rule(name, &index_by_name)).filter(|parent| *parent != index)
        })
        .collect();
    let in_cycle: Vec<bool> = (0..parents.len()).map(|index| is_in_cycle(&parents, index)).collect();
    for (parent, is_cycle_member) in parents.iter_mut().zip(in_cycle) {
        if is_cycle_member {
            *parent = None;
        }
    }
    parents
}

/// Returns the index of the file `name` nests under by the default rule, if any.
fn parent_by_rule(name: &str, index_by_name: &HashMap<String, usize>) -> Option<usize> {
    let (stem, extension) = name.rsplit_once('.')?;
    if extension.eq_ignore_ascii_case("cs") {
        return None;
    }
    let segments: Vec<&str> = stem.split('.').collect();
    (1..segments.len()).rev().find_map(|kept| {
        let base = segments.get(..kept)?.join(".");
        index_by_name.get(&format!("{base}.{extension}").to_lowercase()).copied()
    })
}

/// Returns whether following parents from `index` comes back to it.
fn is_in_cycle(parents: &[Option<usize>], index: usize) -> bool {
    let mut current = parents.get(index).copied().flatten();
    for _ in 0..parents.len() {
        match current {
            Some(ancestor) if ancestor == index => return true,
            Some(ancestor) => current = parents.get(ancestor).copied().flatten(),
            None => return false,
        }
    }
    false
}

/// Returns the last segment of a path written with either kind of slash.
fn file_name_of(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

#[cfg(test)]
#[path = "../tests/unit/file_nesting.rs"]
mod tests;
