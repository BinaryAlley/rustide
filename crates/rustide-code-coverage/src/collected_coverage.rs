//! The [`CollectedCoverage`] type.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

use rustide_platform::PathMap;

use crate::member_measures::MemberMeasures;

/// The highest number of a line that is believed (COVERAGE-015). No compiler takes longer files.
const HIGHEST_LINE: i64 = 16_000_000;

/// What the collectors of a run wrote about each member, added up over the test projects (COVERAGE-005), before anything is counted.
#[derive(Debug, Default)]
pub(crate) struct CollectedCoverage {
    /// The source files, by the number that the members have for them.
    files: Vec<PathBuf>,
    /// The number of each source file.
    numbers: PathMap<u32>,
    /// The members of each class of each assembly.
    pub(crate) assemblies: BTreeMap<String, CollectedClasses>,
}

/// The members of each class of an assembly, by the name of the class.
pub(crate) type CollectedClasses = BTreeMap<String, BTreeMap<MemberKey, CollectedMember>>;

/// What tells the members of a class apart: the number of the source file and the name.
pub(crate) type MemberKey = (u32, String);

/// What was measured of one member.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct CollectedMember {
    /// How often each line ran.
    pub(crate) lines: BTreeMap<u32, u32>,
    /// Whether each branch of a line was taken, in the order in which the compiler wrote them.
    pub(crate) branches: BTreeMap<u32, Vec<bool>>,
    /// How complex the member is, or `None` when the collector does not say where its branches begin.
    pub(crate) measures: Option<MemberMeasures>,
}

impl CollectedMember {
    /// Notes that `line` ran `hits` times. A line that no file can have is left out.
    pub(crate) fn add_line(&mut self, line: i64, hits: i64) {
        let Some(line) = believed_line(line) else { return };
        let hits = u32::try_from(hits.max(0)).unwrap_or(u32::MAX);
        let known = self.lines.entry(line).or_default();
        *known = known.saturating_add(hits);
    }

    /// Notes a further branch of `line`.
    pub(crate) fn add_branch(&mut self, line: i64, is_taken: bool) {
        if let Some(line) = believed_line(line) {
            self.branches.entry(line).or_default().push(is_taken);
        }
    }

    /// Adds what another test project measured of the same member.
    fn absorb(&mut self, other: Self) {
        self.measures = match (self.measures, other.measures) {
            (Some(known), Some(added)) => Some(known.greatest(added)),
            (known, added) => known.or(added),
        };
        for (line, hits) in other.lines {
            let known = self.lines.entry(line).or_default();
            *known = known.saturating_add(hits);
        }
        for (line, branches) in other.branches {
            let known = self.branches.entry(line).or_default();
            if known.len() == branches.len() {
                known.iter_mut().zip(branches).for_each(|(taken, is_taken)| *taken = *taken || is_taken);
            } else if taken_count(&branches) > taken_count(known) || known.is_empty() {
                // The compiler wrote the line another way for another target framework, so the branches cannot be told to be the same ones.
                *known = branches;
            }
        }
    }
}

impl CollectedCoverage {
    /// Returns the number of the source file at `path`.
    ///
    /// # Errors
    ///
    /// Returns a sentence when there are more files than can be numbered.
    pub(crate) fn number_of(&mut self, path: &Path) -> Result<u32, String> {
        if let Some(number) = self.numbers.get(path) {
            return Ok(*number);
        }
        let number = u32::try_from(self.files.len()).map_err(|_| "The results name too many files.".to_owned())?;
        self.files.push(path.to_path_buf());
        self.numbers.insert(path, number);
        Ok(number)
    }

    /// Returns the source files, by their number.
    pub(crate) fn files(&self) -> &[PathBuf] {
        &self.files
    }

    /// Adds `member` to the class `class` of the assembly `assembly`.
    pub(crate) fn add(&mut self, assembly: &str, class: &str, key: MemberKey, member: CollectedMember) {
        let classes = entry_of(&mut self.assemblies, assembly);
        entry_of(classes, class).entry(key).or_default().absorb(member);
    }

    /// Adds everything that `other`, the results of another test project, has.
    ///
    /// # Errors
    ///
    /// Returns the error of [`Self::number_of`].
    pub(crate) fn absorb(&mut self, other: Self) -> Result<(), String> {
        let numbers = other.files.iter().map(|path| self.number_of(path)).collect::<Result<Vec<u32>, String>>()?;
        for (assembly, classes) in other.assemblies {
            for (class, members) in classes {
                for ((file, name), member) in members {
                    let number = usize::try_from(file).ok().and_then(|index| numbers.get(index));
                    if let Some(number) = number {
                        self.add(&assembly, &class, (*number, name), member);
                    }
                }
            }
        }
        Ok(())
    }
}

/// Returns `line` when a file can have it.
fn believed_line(line: i64) -> Option<u32> {
    (1..=HIGHEST_LINE).contains(&line).then(|| u32::try_from(line).ok()).flatten()
}

/// Returns how many of `branches` were taken.
fn taken_count(branches: &[bool]) -> usize {
    branches.iter().filter(|is_taken| **is_taken).count()
}

/// Returns the value of `name` in `map`, a new one when there is none.
fn entry_of<'map, Value: Default>(map: &'map mut BTreeMap<String, Value>, name: &str) -> &'map mut Value {
    if !map.contains_key(name) {
        map.insert(name.to_owned(), Value::default());
    }
    map.entry(name.to_owned()).or_default()
}

#[cfg(test)]
#[path = "../tests/unit/collected_coverage.rs"]
mod tests;
