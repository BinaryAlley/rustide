//! Reading a file in which the collector has written its results. It is read as what somebody else could have written (COVERAGE-015).

use std::{
    collections::BTreeMap,
    fmt,
    fs::File,
    io::{BufReader, Read},
    path::Path,
};

use serde::{
    Deserialize,
    de::{DeserializeSeed, Deserializer, IgnoredAny, MapAccess, Visitor},
};

use crate::{
    collected_coverage::{CollectedCoverage, CollectedMember},
    member_measures::MemberMeasures,
};

/// The most bytes of a file that is read: 512 MB.
const MAXIMUM_SIZE: u64 = 512 * 1024 * 1024;

/// Says of a source file whether it counts.
pub(crate) type FileChoice<'choice> = &'choice dyn Fn(&Path) -> bool;

/// Reads the results in the file at `path`, without the source files that `is_wanted` refuses. This reads the disk, so it belongs on a background thread.
///
/// # Errors
///
/// Returns in a sentence why the file gives nothing: it cannot be read, is too large or is damaged.
pub(crate) fn read_results_file(path: &Path, is_wanted: FileChoice<'_>) -> Result<CollectedCoverage, String> {
    let unreadable = |error| format!("The results cannot be read: {error}");
    let file = File::open(path).map_err(unreadable)?;
    let metadata = file.metadata().map_err(unreadable)?;
    if !metadata.is_file() {
        return Err("The results are not in a file.".to_owned());
    }
    if metadata.len() > MAXIMUM_SIZE {
        return Err("The results are larger than 512 MB.".to_owned());
    }
    // The file can grow while it is read.
    read_results(BufReader::with_capacity(1024 * 1024, file.take(MAXIMUM_SIZE)), is_wanted)
}

/// Reads results from `source`, as [`read_results_file`] does.
///
/// # Errors
///
/// Returns in a sentence that the results are damaged, and where.
fn read_results(source: impl Read, is_wanted: FileChoice<'_>) -> Result<CollectedCoverage, String> {
    let mut collected = CollectedCoverage::default();
    let mut names = Vec::new();
    let mut deserializer = serde_json::Deserializer::from_reader(source);
    let level = Level { collected: &mut collected, names: &mut names, is_wanted };
    level.deserialize(&mut deserializer).and_then(|()| deserializer.end()).map_err(|error| format!("The results are damaged: {error}"))?;
    Ok(collected)
}

/// One level of the names that lead to a member: the assembly's file, the source file, the class and the member. Each is an object whose keys are the names.
struct Level<'level> {
    /// Takes the members.
    collected: &'level mut CollectedCoverage,
    /// The names that led here.
    names: &'level mut Vec<String>,
    /// Which source files count.
    is_wanted: FileChoice<'level>,
}

impl Level<'_> {
    /// Adds `member`, which has the name `name`.
    ///
    /// # Errors
    ///
    /// Returns the error of [`CollectedCoverage::number_of`].
    fn add(&mut self, name: String, member: WrittenMember) -> Result<(), String> {
        let [assembly_file, source, class] = self.names.as_slice() else { return Ok(()) };
        let number = self.collected.number_of(Path::new(source))?;
        let assembly = assembly_file.strip_suffix(".dll").or_else(|| assembly_file.strip_suffix(".exe")).unwrap_or(assembly_file);
        self.collected.add(assembly, written_class(class), (number, name), member.into_collected());
        Ok(())
    }
}

impl<'de> DeserializeSeed<'de> for Level<'_> {
    type Value = ();

    fn deserialize<Source: Deserializer<'de>>(self, deserializer: Source) -> Result<(), Source::Error> {
        deserializer.deserialize_map(self)
    }
}

impl<'de> Visitor<'de> for Level<'_> {
    type Value = ();

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("an object with a name for each assembly, source file, class or member")
    }

    fn visit_map<Access: MapAccess<'de>>(mut self, mut access: Access) -> Result<(), Access::Error> {
        while let Some(name) = access.next_key::<String>()? {
            if self.names.len() == 3 {
                let member = access.next_value::<WrittenMember>()?;
                self.add(name, member).map_err(serde::de::Error::custom)?;
            } else if self.names.len() == 1 && !(self.is_wanted)(Path::new(&name)) {
                access.next_value::<IgnoredAny>()?;
            } else {
                self.names.push(name);
                access.next_value_seed(Level { collected: self.collected, names: self.names, is_wanted: self.is_wanted })?;
                self.names.pop();
            }
        }
        Ok(())
    }
}

/// A member as the collector writes it.
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct WrittenMember {
    /// How often each line ran.
    #[serde(default)]
    lines: BTreeMap<i64, i64>,
    /// The branches, in the order of the compiled code.
    #[serde(default)]
    branches: Vec<WrittenBranch>,
}

impl WrittenMember {
    /// Returns what counts of it.
    fn into_collected(self) -> CollectedMember {
        let mut member = CollectedMember::default();
        for (line, hits) in self.lines {
            member.add_line(line, hits);
        }
        let reachable = || self.branches.iter().filter(|branch| branch.is_reachable);
        member.measures = reachable().map(|branch| branch.offset).collect::<Option<Vec<i64>>>().map(MemberMeasures::of_branches);
        for branch in reachable() {
            member.add_branch(branch.line, branch.hits > 0);
        }
        member
    }
}

/// A branch as the collector writes it. What else it says of the compiled code is not needed.
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct WrittenBranch {
    /// The line.
    line: i64,
    /// Where in the compiled code the decision is that it belongs to. A collector may not say so.
    offset: Option<i64>,
    /// How often it was taken.
    hits: i64,
    /// Whether anything can take it. A collector that does not say so means yes.
    #[serde(default = "yes")]
    is_reachable: bool,
}

/// Returns yes, for what is not written.
const fn yes() -> bool {
    true
}

/// Returns the class that somebody wrote in the source, for the compiled class `name`: the compiler makes classes of its own for lambda expressions and for
/// asynchronous methods inside of it, with names that begin with `<`.
fn written_class(name: &str) -> &str {
    name.split_once("/<").map_or(name, |(class, _)| class)
}

#[cfg(test)]
#[path = "../tests/unit/results_file.rs"]
mod tests;
