//! Adding a project to the text solution format, `.sln`.

use std::collections::HashMap;

use crate::{
    AddedProject, ProjectAdditionError, SolutionConfigurations, SolutionFile, SolutionFileEditError,
    added_project::{ProjectType, separator_of},
    sln_reader::folder_identifier,
    solution_configurations::parse_pair_line,
    text_insertions::TextInsertions,
    text_lines::indent_of,
};

/// The section with the configurations and platforms of the solution.
const SOLUTION_SECTION: &str = "SolutionConfigurationPlatforms";

/// The section with what each project is built as.
const PROJECT_SECTION: &str = "ProjectConfigurationPlatforms";

/// The section with the solution folder that each project is in.
const NESTING_SECTION: &str = "NestedProjects";

/// Returns `text`, the text of the `.sln` file `solution`, with `project`, which is of the kind `kind`, added: its declaration after the last one, an entry for
/// each configuration and platform of the solution, and the solution folder that it is in.
///
/// # Errors
///
/// Returns why it cannot be added.
pub(crate) fn add_to_sln(project: &AddedProject, kind: ProjectType, solution: &SolutionFile, text: &str) -> Result<String, ProjectAdditionError> {
    let file = SlnLines::of(text);
    let identifier = new_identifier()?;
    let mut insertions = TextInsertions::new(text);
    insertions.add_lines(file.project_place()?, &file.declaration(project, kind, solution, &identifier)?);
    let mut sections = file.configuration_sections(project, kind, &identifier)?;
    if let Some(nesting) = file.nesting(project, &identifier)? {
        sections.push(nesting);
    }
    if let Some(global) = file.global()? {
        for section in sections {
            match file.section(section.header)? {
                Some(present) => {
                    let indent = file.content_indent(&present);
                    let lines: Vec<String> = section.lines.iter().map(|line| format!("{indent}{line}")).collect();
                    insertions.add_lines(file.start_of(present.end), &lines);
                }
                None => insertions.add_lines(file.place_of_new_section(&section, &global)?, &section.with_ends(&file.section_indent(&global))),
            }
        }
    } else {
        let lines = sections.iter().flat_map(|section| section.with_ends("\t"));
        let block: Vec<String> = ["Global".to_owned()].into_iter().chain(lines).chain(["EndGlobal".to_owned()]).collect();
        insertions.add_lines(text.len(), &block);
    }
    Ok(insertions.finish())
}

/// One line of the file.
#[derive(Debug, Clone, Copy)]
struct SlnLine<'text> {
    /// The byte at which it begins.
    start: usize,
    /// The line without its ending.
    text: &'text str,
}

/// The lines from one that begins something to the one that ends it.
#[derive(Debug, Clone, Copy)]
struct SlnRange {
    /// The index of the first one.
    first: usize,
    /// The index of the one that ends it.
    end: usize,
}

/// What a global section gets, with its lines not indented.
#[derive(Debug, Clone)]
struct SectionContent {
    /// The name of the section.
    header: &'static str,
    /// When the section counts, as its header says when the file does not have it yet.
    time: &'static str,
    /// The new lines.
    lines: Vec<String>,
}

impl SectionContent {
    /// Returns the lines of the whole section, for a file that does not have it, indented by `indent`.
    fn with_ends(&self, indent: &str) -> Vec<String> {
        let content = self.lines.iter().map(|line| format!("{indent}\t{line}"));
        [format!("{indent}GlobalSection({}) = {}", self.header, self.time)].into_iter().chain(content).chain([format!("{indent}EndGlobalSection")]).collect()
    }
}

/// The lines of a `.sln` file.
struct SlnLines<'text> {
    /// The whole text.
    text: &'text str,
    /// Its lines.
    lines: Vec<SlnLine<'text>>,
}

impl<'text> SlnLines<'text> {
    /// Splits `text`.
    fn of(text: &'text str) -> Self {
        let mut start = 0;
        let lines = text.split_inclusive('\n').map(|line| {
            let found = SlnLine { start, text: line.trim_end_matches(['\r', '\n']) };
            start = start.saturating_add(line.len());
            found
        });
        Self { text, lines: lines.collect() }
    }

    /// Returns the byte at which the line at `index` begins, or the end of the text when there is no such line.
    fn start_of(&self, index: usize) -> usize {
        self.lines.get(index).map_or(self.text.len(), |line| line.start)
    }

    /// Returns the line at `index`, or an empty one.
    fn line(&self, index: usize) -> &'text str {
        self.lines.get(index).map_or("", |line| line.text)
    }

    /// Returns the index of the last line that `is_wanted` takes, without the white space around it.
    fn last(&self, is_wanted: impl Fn(&str) -> bool) -> Option<usize> {
        self.lines.iter().rposition(|line| is_wanted(line.text.trim()))
    }

    /// Returns the global part, or `None` when the file has none.
    ///
    /// # Errors
    ///
    /// Returns that it does not end.
    fn global(&self) -> Result<Option<SlnRange>, ProjectAdditionError> {
        let Some(first) = self.lines.iter().position(|line| line.text.trim() == "Global") else { return Ok(None) };
        let end = self.lines.iter().skip(first).position(|line| line.text.trim() == "EndGlobal");
        let end = end.ok_or(SolutionFileEditError::SectionWithoutEnd { header: "Global" })?;
        Ok(Some(SlnRange { first, end: first.saturating_add(end) }))
    }

    /// Returns the global section `header`, or `None` when the file has none.
    ///
    /// # Errors
    ///
    /// Returns that it does not end before something else begins.
    fn section(&self, header: &'static str) -> Result<Option<SlnRange>, ProjectAdditionError> {
        let beginning = format!("GlobalSection({header})");
        let Some(first) = self.lines.iter().position(|line| line.text.trim().starts_with(&beginning)) else { return Ok(None) };
        let after = first.saturating_add(1);
        let is_end = |line: &SlnLine<'_>| ["EndGlobalSection", "GlobalSection(", "EndGlobal"].iter().any(|word| line.text.trim().starts_with(word));
        let end = self.lines.iter().skip(after).position(is_end).map(|count| after.saturating_add(count));
        let end = end.filter(|end| self.line(*end).trim() == "EndGlobalSection").ok_or(SolutionFileEditError::SectionWithoutEnd { header })?;
        Ok(Some(SlnRange { first, end }))
    }

    /// Returns the lines inside `range` that are neither empty nor a comment.
    fn entries(&self, range: &SlnRange) -> impl DoubleEndedIterator<Item = &'text str> {
        let inside = self.lines.get(range.first.saturating_add(1)..range.end).unwrap_or_default();
        inside.iter().map(|line| line.text).filter(|line| !line.trim().is_empty() && !line.trim_start().starts_with(['#', ';']))
    }

    /// Returns the byte at which the declaration of a new project goes: after the last one, otherwise before the global part, otherwise at the end.
    ///
    /// # Errors
    ///
    /// Returns that the last declaration does not end.
    fn project_place(&self) -> Result<usize, ProjectAdditionError> {
        let last_end = self.last(|line| line == "EndProject");
        if self.last(|line| line.starts_with("Project(")) > last_end {
            return Err(SolutionFileEditError::SectionWithoutEnd { header: "Project" }.into());
        }
        let place = last_end.map(|end| self.start_of(end.saturating_add(1)));
        Ok(place.or_else(|| self.last(|line| line == "Global").map(|global| self.start_of(global))).unwrap_or(self.text.len()))
    }

    /// Returns the declaration of `project` with the identifier `identifier`, written as those that are there.
    ///
    /// # Errors
    ///
    /// Returns that the path cannot be written.
    fn declaration(&self, project: &AddedProject, kind: ProjectType, solution: &SolutionFile, identifier: &str) -> Result<Vec<String>, ProjectAdditionError> {
        let declared = || self.lines.iter().map(|line| line.text).filter(|line| line.trim_start().starts_with("Project("));
        let separator = separator_of(declared().filter_map(|line| line.split('"').nth(5)), "\\");
        let path = project.written_path(solution, separator)?;
        if path.contains('"') {
            return Err(ProjectAdditionError::UnwritablePath { file: project.name() });
        }
        let indent = declared().next_back().map_or_default(indent_of);
        Ok(vec![
            format!("{indent}Project(\"{{{}}}\") = \"{}\", \"{path}\", \"{{{identifier}}}\"", kind.identifier, project.name()),
            format!("{indent}EndProject"),
        ])
    }

    /// Returns what the configuration sections get. The solution's own section gets something only when it names no pair: then the usual ones, since the
    /// entries of the project need them.
    ///
    /// # Errors
    ///
    /// Returns that a section does not end.
    fn configuration_sections(&self, project: &AddedProject, kind: ProjectType, identifier: &str) -> Result<Vec<SectionContent>, ProjectAdditionError> {
        let mut pairs: Vec<(String, String)> = Vec::new();
        if let Some(present) = self.section(SOLUTION_SECTION)? {
            for pair in self.entries(&present).filter_map(parse_pair_line) {
                if !pairs.iter().any(|known| known.0.eq_ignore_ascii_case(&pair.0) && known.1.eq_ignore_ascii_case(&pair.1)) {
                    pairs.push(pair);
                }
            }
        }
        let mut sections = Vec::new();
        if pairs.is_empty() {
            pairs = usual_pairs();
            let lines = pairs.iter().map(|(configuration, platform)| format!("{configuration}|{platform} = {configuration}|{platform}")).collect();
            sections.push(SectionContent { header: SOLUTION_SECTION, time: "preSolution", lines });
        }
        let mut lines = Vec::new();
        for (configuration, platform) in &pairs {
            let (own_configuration, own_platform) = project.configurations.resolve(configuration, platform);
            // The file writes this one platform as the solution does.
            let own_platform = if own_platform.eq_ignore_ascii_case("AnyCPU") { "Any CPU" } else { &own_platform };
            lines.push(format!("{{{identifier}}}.{configuration}|{platform}.ActiveCfg = {own_configuration}|{own_platform}"));
            if kind.is_built {
                lines.push(format!("{{{identifier}}}.{configuration}|{platform}.Build.0 = {own_configuration}|{own_platform}"));
            }
        }
        sections.push(SectionContent { header: PROJECT_SECTION, time: "postSolution", lines });
        Ok(sections)
    }

    /// Returns the entry that puts `project` into its solution folder, or `None` when it is in none.
    ///
    /// # Errors
    ///
    /// Returns that the file has no such folder.
    fn nesting(&self, project: &AddedProject, identifier: &str) -> Result<Option<SectionContent>, ProjectAdditionError> {
        if project.solution_folder.is_empty() {
            return Ok(None);
        }
        let folder = folder_identifier(self.text, &project.solution_folder)
            .ok_or_else(|| ProjectAdditionError::NoSuchFolder { folder: project.solution_folder.join("/") })?;
        let lines = vec![format!("{{{identifier}}} = {{{folder}}}")];
        Ok(Some(SectionContent { header: NESTING_SECTION, time: "preSolution", lines }))
    }

    /// Returns the indentation of new lines in the section `present`: that of its last entry, otherwise one more than its header has.
    fn content_indent(&self, present: &SlnRange) -> String {
        self.entries(present).next_back().map_or_else(|| format!("{}\t", indent_of(self.line(present.first))), indent_of)
    }

    /// Returns the indentation of a new section in the global part `global`: that of another one, otherwise one more than the part has.
    fn section_indent(&self, global: &SlnRange) -> String {
        let other = self.entries(global).find(|line| line.trim_start().starts_with("GlobalSection("));
        other.map_or_else(|| format!("{}\t", indent_of(self.line(global.first))), indent_of)
    }

    /// Returns the byte at which `section`, which the global part `global` does not have, goes: the configurations first, the projects after them, and
    /// everything else last.
    ///
    /// # Errors
    ///
    /// Returns that the section before it does not end.
    fn place_of_new_section(&self, section: &SectionContent, global: &SlnRange) -> Result<usize, ProjectAdditionError> {
        let after = match section.header {
            NESTING_SECTION => return Ok(self.start_of(global.end)),
            PROJECT_SECTION => self.section(SOLUTION_SECTION)?.map_or(global.first, |present| present.end),
            _ => global.first,
        };
        Ok(self.start_of(after.saturating_add(1)))
    }
}

/// Returns the configurations and platforms of a solution that names none.
fn usual_pairs() -> Vec<(String, String)> {
    let usual = SolutionConfigurations::new(Vec::new(), Vec::new(), HashMap::new());
    let platforms = usual.platforms();
    usual.configurations().iter().flat_map(|configuration| platforms.iter().map(move |platform| (configuration.clone(), platform.clone()))).collect()
}

/// Returns a new identifier for a project, without braces: a random one, as RFC 9562 describes version 4.
///
/// # Errors
///
/// Returns that the operating system gives no random numbers.
fn new_identifier() -> Result<String, ProjectAdditionError> {
    let mut bytes = [0_u8; 16];
    getrandom::fill(&mut bytes).map_err(|error| ProjectAdditionError::Unusable { reason: format!("no identifier can be made for the project: {error}.") })?;
    let random = u128::from_be_bytes(bytes);
    let marked = (random & !(0xF000_u128 << 64) & !(0xC000_u128 << 48)) | (0x4000_u128 << 64) | (0x8000_u128 << 48);
    let digits = format!("{marked:032X}");
    let part = |from: usize, to: usize| digits.get(from..to).unwrap_or_default();
    Ok([part(0, 8), part(8, 12), part(12, 16), part(16, 20), part(20, 32)].join("-"))
}

#[cfg(test)]
#[path = "../tests/unit/sln_addition.rs"]
mod tests;
