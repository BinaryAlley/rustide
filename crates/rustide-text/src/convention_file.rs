//! The [`ConventionFile`] type.

use crate::{CodingConventions, section_pattern::SectionPattern};

/// How many characters a value may have (CONVENTION-070).
const LONGEST_VALUE: usize = 4_096;

/// How much work the sections of one file may take for one path (CONVENTION-071). A section takes about as much as its pattern and the path are long, so this
/// is enough for tens of thousands of ordinary ones.
const MOST_WORK: usize = 20_000_000;

/// The conventions in one file called `.editorconfig`, as far as the editor has a behavior for them (CONVENTION-012).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ConventionFile {
    /// Whether the files farther up do not count.
    is_root: bool,
    /// The sections, in their order.
    sections: Vec<Section>,
}

/// A section of a [`ConventionFile`].
#[derive(Debug, Clone, PartialEq, Eq)]
struct Section {
    /// For which files it counts; `None` for a line that is no section, whose pairs count for none.
    pattern: Option<SectionPattern>,
    /// Its pairs, in their order, with the names in small letters.
    pairs: Vec<(String, String)>,
}

impl ConventionFile {
    /// Reads `bytes`, which are a whole file. What is no text, no section and no pair in it is left out (CONVENTION-012, CONVENTION-070).
    pub fn parse(bytes: &[u8]) -> Self {
        let text = String::from_utf8_lossy(bytes);
        let mut file = Self::default();
        for written in text.trim_start_matches('\u{feff}').lines() {
            let line = written.trim();
            if line.starts_with('[') {
                let name = line.strip_prefix('[').and_then(|rest| rest.strip_suffix(']'));
                file.sections.push(Section { pattern: name.and_then(SectionPattern::new), pairs: Vec::new() });
            } else if !line.starts_with(['#', ';'])
                && let Some((name, value)) = line.split_once('=')
            {
                file.add_pair(&name.trim().to_ascii_lowercase(), value.trim());
            }
        }
        file.sections.retain(|section| section.pattern.is_some() && !section.pairs.is_empty());
        file
    }

    /// Adds the pair `name = value` to the last section, or takes it over when it says, above all sections, whether the files farther up count.
    fn add_pair(&mut self, name: &str, value: &str) {
        match self.sections.last_mut() {
            Some(section) => {
                if CodingConventions::is_known(name) && value.chars().nth(LONGEST_VALUE).is_none() {
                    section.pairs.push((name.to_owned(), value.to_owned()));
                }
            }
            None if name == "root" => self.is_root = value.eq_ignore_ascii_case("true"),
            None => {}
        }
    }

    /// Returns whether the search for convention files ends with this one (CONVENTION-010).
    pub const fn is_root(&self) -> bool {
        self.is_root
    }

    /// Takes what this file says about the file at `path` over into `conventions`, where it goes before what is there (CONVENTION-011). The path goes on from
    /// the folder of this file, with `/` between the names. Returns how many sections at the end were left out, because the patterns take too much work
    /// (CONVENTION-071).
    pub fn apply_to(&self, path: &str, conventions: &mut CodingConventions) -> usize {
        let characters: Vec<char> = "/".chars().chain(path.chars()).collect();
        let mut work_left = MOST_WORK;
        for (index, section) in self.sections.iter().enumerate() {
            let Some(pattern) = &section.pattern else { continue };
            match pattern.matches(&characters, &mut work_left) {
                Some(true) => section.pairs.iter().for_each(|(name, value)| conventions.set(name, value)),
                Some(false) => {}
                None => return self.sections.len().saturating_sub(index),
            }
        }
        0
    }
}

#[cfg(test)]
#[path = "../tests/unit/convention_file.rs"]
mod tests;
