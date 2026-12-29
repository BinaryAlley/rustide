//! Which files of a folder nest under which: MSBuild's `DependentUpon` and the nesting rules.

use std::collections::HashMap;

/// Which files nest by their names, beside those whose project says it (SENEST-003).
#[derive(Debug, Clone, Copy)]
pub(crate) enum NestingRules {
    /// None.
    Nothing,
    /// JSON files named `<base>.<anything>.json` under `<base>.json`, and `<base>.js` under `<base>.ts`.
    WebFiles,
    /// YAML files named `<base>.<anything>.<extension>` under `<base>.<extension>`.
    YamlFiles,
}

/// Returns, for each of `files` (one folder's file names, with the `DependentUpon` file name each gives, if any), the
/// index of the file it nests under, or `None` for a file shown directly in the folder.
///
/// `DependentUpon` wins (SENEST-009). Otherwise `rules` decide by the names, the longest matching base first. Cycles are
/// broken by showing their files directly in the folder.
pub(crate) fn nest_files(files: &[(&str, Option<&str>)], rules: NestingRules) -> Vec<Option<usize>> {
    let index_by_name: HashMap<String, usize> = files.iter().enumerate().map(|(index, (name, _))| (name.to_lowercase(), index)).collect();
    let mut parents: Vec<Option<usize>> = files
        .iter()
        .enumerate()
        .map(|(index, (name, dependent_upon))| {
            let by_metadata = dependent_upon.and_then(|parent| index_by_name.get(&file_name_of(parent).to_lowercase()).copied());
            by_metadata.or_else(|| parent_by_rule(name, rules, &index_by_name)).filter(|parent| *parent != index)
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

/// Returns the index of the file that the file `name` nests under by `rules`, if any.
fn parent_by_rule(name: &str, rules: NestingRules, index_by_name: &HashMap<String, usize>) -> Option<usize> {
    let lower_case_name = name.to_lowercase();
    let (stem, extension) = lower_case_name.rsplit_once('.')?;
    match (rules, extension) {
        (NestingRules::WebFiles, "json") | (NestingRules::YamlFiles, "yml" | "yaml") => parent_by_longest_base(stem, extension, index_by_name),
        (NestingRules::WebFiles, "js") => index_by_name.get(&format!("{stem}.ts")).copied(),
        (NestingRules::Nothing | NestingRules::WebFiles | NestingRules::YamlFiles, _) => None,
    }
}

/// Returns the index of the file `<base>.<extension>` with the longest `<base>` that `stem` continues after a dot, if there is one.
fn parent_by_longest_base(stem: &str, extension: &str, index_by_name: &HashMap<String, usize>) -> Option<usize> {
    stem.rmatch_indices('.').find_map(|(dot, _)| index_by_name.get(&format!("{}.{extension}", stem.get(..dot)?)).copied())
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
pub(crate) fn file_name_of(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

#[cfg(test)]
#[path = "../tests/unit/file_nesting.rs"]
mod tests;
