//! Adding a project to the text solution format, `.sln`.

use std::collections::HashMap;

use crate::{
    AddedProject, ProjectAdditionError, SolutionConfigurations, SolutionFile, SolutionFileEditError,
    added_project::{ProjectType, separator_of},
    sln_lines::{PROJECT_SECTION, SOLUTION_SECTION, SectionContent, SlnLines},
    sln_reader::folder_identifier,
    solution_configurations::parse_pair_line,
    text_insertions::TextInsertions,
    text_lines::indent_of,
};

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
    file.add_sections(&mut insertions, &sections)?;
    Ok(insertions.finish())
}

impl SlnLines<'_> {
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
            for pair in self.entries(&present).filter_map(|(_, line)| parse_pair_line(line)) {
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
