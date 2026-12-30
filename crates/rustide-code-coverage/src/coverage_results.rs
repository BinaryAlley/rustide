//! The [`CoverageResults`] type and what it consists of.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

use rustide_platform::{PathDestination, PathMap};

use crate::{
    collected_coverage::{CollectedCoverage, CollectedMember},
    coverage_line::{CoverageLine, LineKind, MemberLine, best_lines, lines_of_members},
    member_measures::MemberMeasures,
};

/// The coverage of one run: its assemblies with their classes, members, lines and branches (COVERAGE-005), in a small form (COVERAGE-102).
#[derive(Debug, Default)]
pub(crate) struct CoverageResults {
    /// The assemblies, by name.
    assemblies: Vec<AssemblyCoverage>,
    /// The source files.
    files: Vec<CoveredFile>,
    /// The place of each source file among [`Self::files`].
    places: PathMap<usize>,
    /// The numbers of everything together.
    summary: CoverageNumbers,
}

/// The coverage of one assembly.
#[derive(Debug)]
pub(crate) struct AssemblyCoverage {
    /// Its name, without an extension.
    pub(crate) name: String,
    /// Its classes, by name.
    pub(crate) classes: Vec<ClassCoverage>,
}

/// The coverage of one class.
#[derive(Debug)]
pub(crate) struct ClassCoverage {
    /// Its name with its namespace, with a `/` before the name of a class inside another one.
    pub(crate) name: String,
    /// Its members, sorted by file and name.
    pub(crate) members: Vec<MemberCoverage>,
    /// The numbers of the source files that it is written in, each once and in order.
    pub(crate) files: Box<[u32]>,
    /// Its numbers.
    pub(crate) numbers: CoverageNumbers,
}

impl ClassCoverage {
    /// Returns the namespace, which is empty for a class outside of every one.
    pub(crate) fn namespace(&self) -> &str {
        let outermost = self.name.split('/').next().unwrap_or_default();
        outermost.rsplit_once('.').map_or("", |(namespace, _)| namespace)
    }

    /// Returns the source file with the most lines of the class that did not run, and its first line with results there (COVERAGE-056).
    pub(crate) fn worst_place(&self) -> Option<(u32, u32)> {
        let place = |file: u32| {
            let lines = lines_of_members(self.members.iter().filter(|member| member.file == file).flat_map(|member| member.lines.iter().copied()).collect());
            let uncovered = lines.iter().filter(|line| line.kind() == LineKind::Uncovered).count();
            Some((uncovered, file, lines.first()?.line))
        };
        // Of equal ones the first counts, which the greatest is not.
        let places = self.files.iter().rev().filter_map(|file| place(*file));
        places.max_by_key(|(uncovered, _, _)| *uncovered).map(|(_, file, line)| (file, line))
    }
}

/// The coverage of one member of a class, such as a method.
#[derive(Debug)]
pub(crate) struct MemberCoverage {
    /// Its name with the types of its parameters, as the collector writes it.
    pub(crate) name: String,
    /// The place of its source file among those of the results.
    pub(crate) file: u32,
    /// Its lines, in order.
    pub(crate) lines: Box<[MemberLine]>,
    /// How complex it is, if the collector says so.
    pub(crate) measures: Option<MemberMeasures>,
}

/// A source file of the results.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct CoveredFile {
    /// Where it is.
    pub(crate) path: PathBuf,
    /// Where the path led when the results were read, which decides whether an agent may know of it.
    pub(crate) destination: PathDestination,
    /// How many lines it has, or `None` when it could not be read.
    pub(crate) line_count: Option<u32>,
    /// Whether it is another one now than was tested (COVERAGE-041).
    pub(crate) is_changed: bool,
    /// The members that are written in it: the places of the assembly, the class and the member.
    members: Vec<[u32; 3]>,
}

/// Numbers of lines and branches (COVERAGE-053). A partially covered line counts as covered.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct CoverageNumbers {
    /// The lines that ran.
    pub(crate) covered_lines: u64,
    /// The lines that can run.
    pub(crate) coverable_lines: u64,
    /// All lines of the files.
    pub(crate) total_lines: u64,
    /// The branches that were taken.
    pub(crate) covered_branches: u64,
    /// The branches that there are.
    pub(crate) branches: u64,
}

impl CoverageNumbers {
    /// Returns the lines that can run and did not.
    pub(crate) const fn uncovered_lines(&self) -> u64 {
        self.coverable_lines.saturating_sub(self.covered_lines)
    }

    /// Adds `other`.
    pub(crate) const fn add(&mut self, other: Self) {
        self.covered_lines = self.covered_lines.saturating_add(other.covered_lines);
        self.coverable_lines = self.coverable_lines.saturating_add(other.coverable_lines);
        self.total_lines = self.total_lines.saturating_add(other.total_lines);
        self.covered_branches = self.covered_branches.saturating_add(other.covered_branches);
        self.branches = self.branches.saturating_add(other.branches);
    }

    /// Counts `lines`, which are those of one file.
    pub(crate) fn add_lines(&mut self, lines: &[CoverageLine]) {
        for line in lines {
            self.coverable_lines = self.coverable_lines.saturating_add(1);
            self.covered_lines = self.covered_lines.saturating_add(u64::from(line.kind() != LineKind::Uncovered));
            self.covered_branches = self.covered_branches.saturating_add(u64::from(line.covered_branches));
            self.branches = self.branches.saturating_add(u64::from(line.branches));
        }
    }
}

/// What the disk says of a source file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FileFacts {
    /// How many lines it has, or `None` when it cannot be read.
    pub(crate) line_count: Option<u32>,
    /// Whether it was written after the tested assemblies were built from it.
    pub(crate) is_changed: bool,
    /// Where its path leads, which decides whether an agent may know of it.
    pub(crate) destination: PathDestination,
}

impl CoverageResults {
    /// Makes the results of `collected`, with `facts`, what the disk says of each of its source files, in their order. This works through everything, so it
    /// belongs on a background thread.
    pub(crate) fn new(collected: CollectedCoverage, facts: Vec<FileFacts>) -> Self {
        let mut files: Vec<CoveredFile> = collected.files().iter().zip(facts).map(|(path, known)| covered_file(path, known)).collect();
        let assemblies: Vec<AssemblyCoverage> = collected
            .assemblies
            .into_iter()
            .map(|(name, classes)| AssemblyCoverage {
                name,
                classes: classes.into_iter().map(|(class, members)| class_coverage(class, members, &files)).collect(),
            })
            .collect();
        note_members(&assemblies, &mut files);
        let mut places = PathMap::default();
        for (place, file) in files.iter().enumerate() {
            places.insert(&file.path, place);
        }
        let mut results = Self { assemblies, files, places, summary: CoverageNumbers::default() };
        results.summary = results.numbers_of(|_| true).1;
        results
    }

    /// Returns the assemblies, by name.
    pub(crate) fn assemblies(&self) -> &[AssemblyCoverage] {
        &self.assemblies
    }

    /// Returns the source files.
    pub(crate) fn files(&self) -> &[CoveredFile] {
        &self.files
    }

    /// Returns the numbers of everything together, in which a file counts once however many assemblies it is built into.
    pub(crate) const fn summary(&self) -> CoverageNumbers {
        self.summary
    }

    /// Returns the source file with the number `file`.
    pub(crate) fn file(&self, file: u32) -> Option<&CoveredFile> {
        self.files.get(usize::try_from(file).ok()?)
    }

    /// Returns the source file at `path`, if it has results.
    pub(crate) fn file_at(&self, path: &Path) -> Option<&CoveredFile> {
        self.files.get(*self.places.get(path)?)
    }

    /// Returns the lines of `file` that can run, in order. They are put together with each call, so that nothing is kept for files that nobody looks at.
    pub(crate) fn lines_of(&self, file: &CoveredFile) -> Vec<CoverageLine> {
        self.lines_of_classes(file, |_| true)
    }

    /// Returns the lines of `file` that can run and are of classes that `is_counted` takes, in order.
    fn lines_of_classes(&self, file: &CoveredFile, is_counted: impl Fn(&ClassCoverage) -> bool) -> Vec<CoverageLine> {
        let mut by_assembly: BTreeMap<u32, Vec<MemberLine>> = BTreeMap::new();
        for [assembly, class, member] in &file.members {
            let known_class = self.class_at(*assembly, *class).filter(|known| is_counted(known));
            if let Some(found) = known_class.and_then(|known| item(&known.members, *member)) {
                by_assembly.entry(*assembly).or_default().extend(found.lines.iter().copied());
            }
        }
        best_lines(by_assembly.into_values().map(lines_of_members).collect())
    }

    /// Returns the class at the place `class` in the assembly at the place `assembly`.
    fn class_at(&self, assembly: u32, class: u32) -> Option<&ClassCoverage> {
        item(&item(&self.assemblies, assembly)?.classes, class)
    }

    /// Returns the class `class` of the assembly `assembly`, both called as the results have them.
    pub(crate) fn class(&self, assembly: &str, class: &str) -> Option<&ClassCoverage> {
        let found = self.assemblies.binary_search_by(|known| known.name.as_str().cmp(assembly)).ok().and_then(|place| self.assemblies.get(place))?;
        found.classes.binary_search_by(|known| known.name.as_str().cmp(class)).ok().and_then(|place| found.classes.get(place))
    }

    /// Returns in how many files the classes are that `is_counted` takes, and their numbers together, in which a file counts once. This goes through all lines,
    /// so it belongs on a background thread.
    pub(crate) fn numbers_of(&self, is_counted: impl Fn(&ClassCoverage) -> bool) -> (usize, CoverageNumbers) {
        let mut numbers = CoverageNumbers::default();
        let mut file_count: usize = 0;
        for file in &self.files {
            if !file.members.iter().any(|[assembly, class, _]| self.class_at(*assembly, *class).is_some_and(&is_counted)) {
                continue;
            }
            file_count = file_count.saturating_add(1);
            numbers.add_lines(&self.lines_of_classes(file, &is_counted));
            numbers.total_lines = numbers.total_lines.saturating_add(u64::from(file.line_count.unwrap_or(0)));
        }
        (file_count, numbers)
    }
}

/// Returns the item of `items` at `place`.
fn item<Item>(items: &[Item], place: u32) -> Option<&Item> {
    items.get(usize::try_from(place).ok()?)
}

/// Returns the file at `path` with what the disk says of it, still without its members.
fn covered_file(path: &Path, facts: FileFacts) -> CoveredFile {
    let FileFacts { line_count, is_changed, destination } = facts;
    CoveredFile { path: path.to_path_buf(), destination, line_count, is_changed, members: Vec::new() }
}

/// Returns the coverage of the class `name` with `members`, which are written in `files`.
fn class_coverage(name: String, members: BTreeMap<(u32, String), CollectedMember>, files: &[CoveredFile]) -> ClassCoverage {
    let members: Vec<MemberCoverage> = members
        .into_iter()
        .map(|((file, member_name), member)| MemberCoverage {
            name: member_name,
            file,
            lines: member_lines(&member, item(files, file)),
            measures: member.measures,
        })
        .collect();
    let mut numbers = CoverageNumbers::default();
    let mut by_file: BTreeMap<u32, Vec<MemberLine>> = BTreeMap::new();
    for member in &members {
        by_file.entry(member.file).or_default().extend(member.lines.iter().copied());
    }
    let own_files = by_file.keys().copied().collect();
    for (file, lines) in by_file {
        numbers.add_lines(&lines_of_members(lines));
        let line_count = item(files, file).and_then(|known| known.line_count).unwrap_or(0);
        numbers.total_lines = numbers.total_lines.saturating_add(u64::from(line_count));
    }
    ClassCoverage { name, members, files: own_files, numbers }
}

/// Returns the lines of `member` in the small form, without those that `file` does not have. A file that has changed since can be shorter than it was, so there
/// nothing is left out.
fn member_lines(member: &CollectedMember, file: Option<&CoveredFile>) -> Box<[MemberLine]> {
    let last = file.filter(|known| !known.is_changed).and_then(|known| known.line_count).unwrap_or(u32::MAX);
    let lines = member.lines.iter().filter(|(line, _)| **line <= last);
    lines
        .map(|(line, hits)| {
            let branches = member.branches.get(line).map_or_default(Vec::as_slice);
            let count = |wanted: usize| u16::try_from(wanted).unwrap_or(u16::MAX);
            let taken = branches.iter().filter(|is_taken| **is_taken).count();
            // Of more branches than can be counted, none may look taken that was not.
            let covered_branches = if branches.len() > usize::from(u16::MAX) && taken < branches.len() { count(taken).min(u16::MAX - 1) } else { count(taken) };
            MemberLine { line: *line, hits: *hits, covered_branches, branches: count(branches.len()) }
        })
        .collect()
}

/// Notes in each of `files` which members of `assemblies` are written in it.
fn note_members(assemblies: &[AssemblyCoverage], files: &mut [CoveredFile]) {
    for (assembly_place, assembly) in (0_u32..).zip(assemblies) {
        for (class_place, class) in (0_u32..).zip(&assembly.classes) {
            for (member_place, member) in (0_u32..).zip(&class.members) {
                let file = usize::try_from(member.file).ok().and_then(|index| files.get_mut(index));
                if let Some(file) = file {
                    file.members.push([assembly_place, class_place, member_place]);
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/coverage_results.rs"]
mod tests;
