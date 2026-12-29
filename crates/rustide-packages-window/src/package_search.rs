//! The [`PackageSearch`] type.

use std::{collections::HashMap, mem};

use gpui::Task;
use rustide_host_protocol::{FoundPackage, PackageMessageLimits};

use crate::{package_answers::FoundPart, package_question::PART_LENGTH, package_trouble::PackageTrouble, package_version_number::is_higher};

/// What a search looks for. When any of it changes, the results are others.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SearchKey {
    /// The text, as typed.
    pub(crate) text: String,
    /// Whether versions before a release count.
    pub(crate) should_include_prerelease: bool,
    /// The names of the sources that are asked, in their order.
    pub(crate) sources: Vec<String>,
}

/// A package in the results, from all sources that have it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MergedPackage {
    /// The package, with the highest version.
    pub(crate) package: FoundPackage,
    /// The source with that version.
    pub(crate) source: String,
}

/// One search on the page Browse, which asks each source on its own (NUGET-047).
#[derive(Debug)]
pub(crate) struct PackageSearch {
    /// What is looked for.
    key: SearchKey,
    /// What each source has said, in the order of the sources.
    sources: Vec<SearchedSource>,
    /// The packages of all of them, each once.
    found: Vec<MergedPackage>,
}

/// What one source has said to a search.
#[derive(Debug)]
struct SearchedSource {
    /// Its name.
    name: String,
    /// Its results until now.
    packages: Vec<FoundPackage>,
    /// How many results it was asked for until now. It can have told fewer, because some cannot be installed from it (NUGET-068).
    asked_count: u32,
    /// Whether it may have more.
    may_have_more: bool,
    /// Why it has said nothing the last time.
    trouble: Option<PackageTrouble>,
    /// The request for its next part, while that is under way.
    loading: Option<Task<()>>,
}

impl PackageSearch {
    /// Creates the search for `key`, which has asked nothing yet.
    pub(crate) fn new(key: SearchKey) -> Self {
        let source =
            |name: &String| SearchedSource { name: name.clone(), packages: Vec::new(), asked_count: 0, may_have_more: true, trouble: None, loading: None };
        let sources = key.sources.iter().map(source).collect();
        Self { key, sources, found: Vec::new() }
    }

    /// Returns what is looked for.
    pub(crate) const fn key(&self) -> &SearchKey {
        &self.key
    }

    /// Returns the results until now.
    pub(crate) fn found(&self) -> &[MergedPackage] {
        &self.found
    }

    /// Returns whether a source has not said yet what it was asked.
    pub(crate) fn is_loading(&self) -> bool {
        self.sources.iter().any(|source| source.loading.is_some())
    }

    /// Returns whether more results can be loaded.
    pub(crate) fn may_have_more(&self) -> bool {
        self.sources.iter().any(SearchedSource::can_go_on)
    }

    /// Returns the sources that can be asked for their next part now, each with how many results come before it.
    pub(crate) fn next_parts(&self) -> Vec<(String, u32)> {
        self.sources.iter().filter(|source| source.can_go_on() && source.loading.is_none()).map(|source| (source.name.clone(), source.asked_count)).collect()
    }

    /// Notes that `task` asks the source `name` for its next part.
    pub(crate) fn load(&mut self, name: &str, task: Task<()>) {
        if let Some(source) = self.sources.iter_mut().find(|source| source.name == name) {
            source.loading = Some(task);
            source.trouble = None;
        }
    }

    /// Takes what the source `name` has said.
    pub(crate) fn take(&mut self, name: &str, part: Result<FoundPart, PackageTrouble>) {
        let Some(source) = self.sources.iter_mut().find(|source| source.name == name) else { return };
        source.loading = None;
        match part {
            Ok(part) => {
                source.asked_count = source.asked_count.saturating_add(PART_LENGTH.get());
                source.may_have_more = part.may_have_more;
                source.packages.extend(part.packages);
                self.found = merge(&self.sources);
            }
            Err(trouble) => source.trouble = Some(trouble),
        }
    }

    /// Returns the sources that have failed, with the reasons (NUGET-038).
    pub(crate) fn troubles(&self) -> impl Iterator<Item = (&str, &PackageTrouble)> {
        self.sources.iter().filter_map(|source| Some((source.name.as_str(), source.trouble.as_ref()?)))
    }
}

impl SearchedSource {
    /// Returns whether the source may have more, and may be asked for it.
    const fn can_go_on(&self) -> bool {
        self.may_have_more && self.asked_count <= PackageMessageLimits::SKIPPED_RESULT_COUNT
    }
}

/// Returns the packages of all `sources`, each where it was found first. The highest version counts, and what its source does not say comes from the others
/// (NUGET-070).
fn merge(sources: &[SearchedSource]) -> Vec<MergedPackage> {
    let mut merged: Vec<MergedPackage> = Vec::new();
    let mut places: HashMap<String, usize> = HashMap::new();
    for source in sources {
        for package in &source.packages {
            let key = package.name.to_lowercase();
            let known = places.get(&key).and_then(|place| merged.get_mut(*place));
            if let Some(present) = known {
                present.add(package, &source.name);
            } else {
                places.insert(key, merged.len());
                merged.push(MergedPackage { package: package.clone(), source: source.name.clone() });
            }
        }
    }
    merged
}

impl MergedPackage {
    /// Adds what the source `source` says about the same package.
    fn add(&mut self, other: &FoundPackage, source: &str) {
        let mut other = other.clone();
        if is_higher(&other.version, &self.package.version) {
            mem::swap(&mut self.package, &mut other);
            source.clone_into(&mut self.source);
        }
        let package = &mut self.package;
        package.description = package.description.take().or(other.description);
        package.authors = package.authors.take().or(other.authors);
        package.download_count = package.download_count.or(other.download_count);
        if package.owners.is_empty() {
            package.owners = other.owners;
        }
        package.is_name_reserved |= other.is_name_reserved;
    }
}
