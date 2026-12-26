//! The [`SlnLines`] type.

use crate::{SolutionFileEditError, text_insertions::TextInsertions, text_lines::indent_of};

/// The section with the configurations and platforms of the solution.
pub(crate) const SOLUTION_SECTION: &str = "SolutionConfigurationPlatforms";

/// The section with what each project is built as.
pub(crate) const PROJECT_SECTION: &str = "ProjectConfigurationPlatforms";

/// The lines of a `.sln` file and where they are, to change some of them and leave everything else as it is.
pub(crate) struct SlnLines<'text> {
    /// The whole text.
    pub(crate) text: &'text str,
    /// Its lines.
    pub(crate) lines: Vec<SlnLine<'text>>,
}

/// One line of the file.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SlnLine<'text> {
    /// The byte at which it begins.
    pub(crate) start: usize,
    /// The line without its ending.
    pub(crate) text: &'text str,
}

/// The lines from one that begins something to the one that ends it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SlnRange {
    /// The index of the first one.
    pub(crate) first: usize,
    /// The index of the one that ends it.
    pub(crate) end: usize,
}

/// What a global section gets, with its lines not indented.
#[derive(Debug, Clone)]
pub(crate) struct SectionContent {
    /// The name of the section.
    pub(crate) header: &'static str,
    /// When the section counts, as its header says when the file does not have it yet.
    pub(crate) time: &'static str,
    /// The new lines.
    pub(crate) lines: Vec<String>,
}

impl SectionContent {
    /// Returns the lines of the whole section, for a file that does not have it, indented by `indent`.
    fn with_ends(&self, indent: &str) -> Vec<String> {
        let content = self.lines.iter().map(|line| format!("{indent}\t{line}"));
        [format!("{indent}GlobalSection({}) = {}", self.header, self.time)].into_iter().chain(content).chain([format!("{indent}EndGlobalSection")]).collect()
    }
}

impl<'text> SlnLines<'text> {
    /// Splits `text`.
    pub(crate) fn of(text: &'text str) -> Self {
        let mut start = 0;
        let lines = text.split_inclusive('\n').map(|line| {
            let found = SlnLine { start, text: line.trim_end_matches(['\r', '\n']) };
            start = start.saturating_add(line.len());
            found
        });
        Self { text, lines: lines.collect() }
    }

    /// Returns the byte at which the line at `index` begins, or the end of the text when there is no such line.
    pub(crate) fn start_of(&self, index: usize) -> usize {
        self.lines.get(index).map_or(self.text.len(), |line| line.start)
    }

    /// Returns the line at `index`, or an empty one.
    pub(crate) fn line(&self, index: usize) -> &'text str {
        self.lines.get(index).map_or("", |line| line.text)
    }

    /// Returns the index of the last line that `is_wanted` takes, without the white space around it.
    pub(crate) fn last(&self, is_wanted: impl Fn(&str) -> bool) -> Option<usize> {
        self.lines.iter().rposition(|line| is_wanted(line.text.trim()))
    }

    /// Returns the global section `header`, or `None` when the file has none.
    ///
    /// # Errors
    ///
    /// Returns that it does not end before something else begins.
    pub(crate) fn section(&self, header: &'static str) -> Result<Option<SlnRange>, SolutionFileEditError> {
        let beginning = format!("GlobalSection({header})");
        let Some(first) = self.lines.iter().position(|line| line.text.trim().starts_with(&beginning)) else { return Ok(None) };
        let after = first.saturating_add(1);
        let is_end = |line: &SlnLine<'_>| ["EndGlobalSection", "GlobalSection(", "EndGlobal"].iter().any(|word| line.text.trim().starts_with(word));
        let end = self.lines.iter().skip(after).position(is_end).map(|count| after.saturating_add(count));
        let end = end.filter(|end| self.line(*end).trim() == "EndGlobalSection").ok_or(SolutionFileEditError::SectionWithoutEnd { header })?;
        Ok(Some(SlnRange { first, end }))
    }

    /// Returns the lines inside `range` that are neither empty nor a comment, with their indices.
    pub(crate) fn entries(&self, range: &SlnRange) -> impl DoubleEndedIterator<Item = (usize, &'text str)> {
        let first = range.first.saturating_add(1);
        let inside = self.lines.get(first..range.end).unwrap_or_default();
        let numbered = inside.iter().enumerate().map(move |(index, line)| (first.saturating_add(index), line.text));
        numbered.filter(|(_, line)| !line.trim().is_empty() && !line.trim_start().starts_with(['#', ';']))
    }

    /// Adds the lines of `sections` to `edits`, each after what its section has. A section that the file does not have is made, and so is the global part.
    ///
    /// # Errors
    ///
    /// Returns that a part of the file does not end.
    pub(crate) fn add_sections(&self, edits: &mut TextInsertions<'text>, sections: &[SectionContent]) -> Result<(), SolutionFileEditError> {
        let Some(global) = self.global()? else {
            if !sections.is_empty() {
                let lines = sections.iter().flat_map(|section| section.with_ends("\t"));
                let block: Vec<String> = ["Global".to_owned()].into_iter().chain(lines).chain(["EndGlobal".to_owned()]).collect();
                edits.add_lines(self.text.len(), &block);
            }
            return Ok(());
        };
        for section in sections {
            match self.section(section.header)? {
                Some(present) => {
                    let indent = self.content_indent(&present);
                    let lines: Vec<String> = section.lines.iter().map(|line| format!("{indent}{line}")).collect();
                    if !lines.is_empty() {
                        edits.add_lines(self.start_of(present.end), &lines);
                    }
                }
                None => edits.add_lines(self.place_of_new_section(section, &global)?, &section.with_ends(&self.section_indent(&global))),
            }
        }
        Ok(())
    }

    /// Returns the indentation of new lines in the section `present`: that of its last entry, otherwise one more than its header has.
    pub(crate) fn content_indent(&self, present: &SlnRange) -> String {
        self.entries(present).next_back().map_or_else(|| format!("{}\t", indent_of(self.line(present.first))), |(_, line)| indent_of(line))
    }

    /// Returns the global part, or `None` when the file has none.
    ///
    /// # Errors
    ///
    /// Returns that it does not end.
    fn global(&self) -> Result<Option<SlnRange>, SolutionFileEditError> {
        let Some(first) = self.lines.iter().position(|line| line.text.trim() == "Global") else { return Ok(None) };
        let end = self.lines.iter().skip(first).position(|line| line.text.trim() == "EndGlobal");
        let end = end.ok_or(SolutionFileEditError::SectionWithoutEnd { header: "Global" })?;
        Ok(Some(SlnRange { first, end: first.saturating_add(end) }))
    }

    /// Returns the indentation of a new section in the global part `global`: that of another one, otherwise one more than the part has.
    fn section_indent(&self, global: &SlnRange) -> String {
        let other = self.entries(global).map(|(_, line)| line).find(|line| line.trim_start().starts_with("GlobalSection("));
        other.map_or_else(|| format!("{}\t", indent_of(self.line(global.first))), indent_of)
    }

    /// Returns the byte at which `section`, which the global part `global` does not have, goes: the configurations first, the projects after them, and
    /// everything else last.
    ///
    /// # Errors
    ///
    /// Returns that the section before it does not end.
    fn place_of_new_section(&self, section: &SectionContent, global: &SlnRange) -> Result<usize, SolutionFileEditError> {
        let after = match section.header {
            SOLUTION_SECTION => global.first,
            PROJECT_SECTION => self.section(SOLUTION_SECTION)?.map_or(global.first, |present| present.end),
            _ => return Ok(self.start_of(global.end)),
        };
        Ok(self.start_of(after.saturating_add(1)))
    }
}

#[cfg(test)]
#[path = "../tests/unit/sln_lines.rs"]
mod tests;
