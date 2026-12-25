//! Adding a project to the XML solution format, `.slnx`.

use std::ops::Range;

use quick_xml::{Reader, events::Event};

use crate::{
    AddedProject, ProjectAdditionError, SolutionFile,
    added_project::separator_of,
    slnx_reader::{attribute, folder_segments},
    text_insertions::{TextInsertions, ending_at, line_start},
    text_lines::{escape_xml, indent_of},
};

/// How much deeper a new line goes when the file has no example.
const INDENT: &str = "  ";

/// Returns `text`, the text of the `.slnx` file `solution`, with `project` added as the last entry of its solution folder or of the solution. The project gets
/// a rule wherever a build would otherwise use another configuration or platform of it than the solution does.
///
/// # Errors
///
/// Returns why it cannot be added.
pub(crate) fn add_to_slnx(project: &AddedProject, solution: &SolutionFile, text: &str) -> Result<String, ProjectAdditionError> {
    let elements = read_elements(text).map_err(|reason| ProjectAdditionError::Unusable { reason: format!("{reason}.") })?;
    let solution_element = elements.iter().position(|element| element.name == "Solution" && element.parent.is_none());
    let solution_element = solution_element.ok_or_else(|| ProjectAdditionError::Unusable { reason: "it has no <Solution> element.".to_owned() })?;
    let separator = separator_of(elements.iter().filter(|element| element.name == "Project").filter_map(|element| element.path.as_deref()), "/");
    let path = project.written_path(solution, separator)?;
    let element = ProjectElement { path: escape_attribute(&path), rules: rules_of(project, solution) };
    let folder = elements.iter().position(|candidate| candidate.name == "Folder" && candidate.folder == project.solution_folder);
    let (parent, lines) = match folder {
        _ if project.solution_folder.is_empty() => (solution_element, element.lines("")),
        Some(folder) => (folder, element.lines("")),
        // A folder that only a folder in it names has no element of its own.
        None => {
            let name = escape_attribute(&format!("/{}/", project.solution_folder.join("/")));
            let inside = element.lines(INDENT);
            (solution_element, [format!("<Folder Name=\"{name}\">")].into_iter().chain(inside).chain(["</Folder>".to_owned()]).collect())
        }
    };
    let place = ChildPlace::of(text, &elements, parent);
    let indented: Vec<String> = lines.iter().map(|line| format!("{}{line}", place.child_indent)).collect();
    place.insert(text, &indented)
}

/// An element of the file with what is needed to put a child into it.
#[derive(Debug, Clone)]
struct SlnxElement {
    /// Its name.
    name: String,
    /// Its path, when it has one.
    path: Option<String>,
    /// The solution folder that it names, from the top.
    folder: Vec<String>,
    /// The index of the element that it is in.
    parent: Option<usize>,
    /// Where its first tag is.
    tag: Range<usize>,
    /// Where its last tag begins, or `None` when the first one is all there is.
    end_tag: Option<usize>,
}

/// Returns the elements of `text` in their order.
///
/// # Errors
///
/// Returns what is wrong with the text.
fn read_elements(text: &str) -> Result<Vec<SlnxElement>, String> {
    let mark_length = text.len().saturating_sub(text.trim_start_matches('\u{FEFF}').len());
    let mut reader = Reader::from_str(text.get(mark_length..).unwrap_or_default());
    let mut elements: Vec<SlnxElement> = Vec::new();
    let mut open: Vec<usize> = Vec::new();
    let place_of = |position: u64| usize::try_from(position).unwrap_or(usize::MAX).saturating_add(mark_length);
    loop {
        let start = place_of(reader.buffer_position());
        let event = reader.read_event().map_err(|error| error.to_string())?;
        let end = place_of(reader.buffer_position());
        match event {
            Event::Start(tag) | Event::Empty(tag) if text.get(start..end).is_some_and(|written| written.starts_with('<')) => {
                let is_empty = text.get(start..end).is_some_and(|written| written.ends_with("/>"));
                if !is_empty {
                    open.push(elements.len());
                }
                let parent = if is_empty { open.last() } else { open.iter().rev().nth(1) };
                elements.push(SlnxElement {
                    name: String::from_utf8_lossy(tag.name().as_ref()).into_owned(),
                    path: attribute(&tag, b"Path")?,
                    folder: folder_segments(&attribute(&tag, b"Name")?.unwrap_or_default()),
                    parent: parent.copied(),
                    tag: start..end,
                    end_tag: None,
                });
            }
            Event::End(_) => {
                if let Some(element) = open.pop().and_then(|index| elements.get_mut(index)) {
                    element.end_tag = Some(start);
                }
            }
            Event::Eof => break,
            Event::Start(_)
            | Event::Empty(_)
            | Event::Text(_)
            | Event::CData(_)
            | Event::Comment(_)
            | Event::Decl(_)
            | Event::PI(_)
            | Event::DocType(_)
            | Event::GeneralRef(_) => {}
        }
    }
    if open.is_empty() { Ok(elements) } else { Err("an element has no end".to_owned()) }
}

/// The element of the new project.
struct ProjectElement {
    /// Its path, as the attribute holds it.
    path: String,
    /// The rules inside it.
    rules: Vec<String>,
}

impl ProjectElement {
    /// Returns its lines, each after `indent`.
    fn lines(&self, indent: &str) -> Vec<String> {
        if self.rules.is_empty() {
            return vec![format!("{indent}<Project Path=\"{}\" />", self.path)];
        }
        let rules = self.rules.iter().map(|rule| format!("{indent}{INDENT}{rule}"));
        [format!("{indent}<Project Path=\"{}\">", self.path)].into_iter().chain(rules).chain([format!("{indent}</Project>")]).collect()
    }
}

/// Where the last child of an element goes.
struct ChildPlace {
    /// The indentation of the child.
    child_indent: String,
    /// The indentation of the element.
    own_indent: String,
    /// The name of the element.
    name: String,
    /// The first tag of the element.
    tag: Range<usize>,
    /// The last tag of the element, if it has one.
    end_tag: Option<usize>,
}

impl ChildPlace {
    /// Finds the place in the element at `index` of `elements`, which are those of `text`.
    fn of(text: &str, elements: &[SlnxElement], index: usize) -> Self {
        let indent_at = |place: usize| {
            let before = text.get(line_start(text, place)..place).unwrap_or_default();
            before.trim().is_empty().then(|| indent_of(before))
        };
        let own = elements.get(index);
        let tag = own.map_or(0..0, |element| element.tag.clone());
        let own_indent = indent_at(tag.start).unwrap_or_default();
        let neighbor = elements.iter().rev().filter(|element| element.parent == Some(index)).find_map(|element| indent_at(element.tag.start));
        // Without a neighbor, the element itself shows how much deeper its own line is than that of the solution.
        let step = if own_indent.is_empty() { INDENT } else { &own_indent };
        let child_indent = neighbor.unwrap_or_else(|| format!("{own_indent}{step}"));
        Self { child_indent, own_indent, name: own.map_or_default(|element| element.name.clone()), tag, end_tag: own.and_then(|element| element.end_tag) }
    }

    /// Returns `text` with `lines` there.
    ///
    /// # Errors
    ///
    /// Returns that the element is not where it was found.
    fn insert(&self, text: &str, lines: &[String]) -> Result<String, ProjectAdditionError> {
        let moved = || ProjectAdditionError::Unusable { reason: "an element has no end.".to_owned() };
        let ending = ending_at(text, self.tag.end);
        let block = lines.join(ending);
        let Some(end_tag) = self.end_tag else {
            // An element that has only one tag gets a second one.
            let (before, after) = (text.get(..self.tag.end), text.get(self.tag.end..));
            let opened = before.and_then(|written| written.strip_suffix("/>")).ok_or_else(moved)?.trim_end();
            return Ok(format!("{opened}>{ending}{block}{ending}{}</{}>{}", self.own_indent, self.name, after.unwrap_or_default()));
        };
        let start_of_line = line_start(text, end_tag);
        let is_on_own_line = start_of_line > 0 && text.get(start_of_line..end_tag).is_some_and(|before| before.trim().is_empty());
        if is_on_own_line {
            let mut insertions = TextInsertions::new(text);
            insertions.add_lines(start_of_line, lines);
            return Ok(insertions.finish());
        }
        let (before, after) = text.split_at_checked(end_tag).ok_or_else(moved)?;
        Ok(format!("{before}{ending}{block}{ending}{}{after}", self.own_indent))
    }
}

/// Returns the rules that `project` needs in `solution`. Without a rule a build uses the configuration of the solution's name and the platform "Any CPU",
/// whatever the platform of the solution is.
fn rules_of(project: &AddedProject, solution: &SolutionFile) -> Vec<String> {
    let own = &project.configurations;
    let pairs = solution.configurations();
    let first_platform = pairs.platforms().first().map_or("", String::as_str);
    let mut rules = Vec::new();
    for configuration in pairs.configurations() {
        let (chosen, _) = own.resolve(configuration, first_platform);
        if !chosen.eq_ignore_ascii_case(configuration) {
            rules.push(rule("BuildType", &format!("{configuration}|*"), &chosen));
        }
    }
    for platform in pairs.platforms() {
        let chosen: Vec<String> = pairs.configurations().iter().map(|configuration| own.resolve(configuration, platform).1).collect();
        let is_same_for_all = chosen.first().is_some_and(|first| chosen.iter().all(|other| other == first));
        for (configuration, own_platform) in pairs.configurations().iter().zip(&chosen).take(if is_same_for_all { 1 } else { usize::MAX }) {
            if !own_platform.eq_ignore_ascii_case("AnyCPU") && !own_platform.eq_ignore_ascii_case("Any CPU") {
                let pattern = if is_same_for_all { "*" } else { configuration.as_str() };
                rules.push(rule("Platform", &format!("{pattern}|{platform}"), own_platform));
            }
        }
    }
    rules
}

/// Returns the rule `kind` that says that the project uses `own` in the pairs that `pattern` names.
fn rule(kind: &str, pattern: &str, own: &str) -> String {
    format!("<{kind} Solution=\"{}\" Project=\"{}\" />", escape_attribute(pattern), escape_attribute(own))
}

/// Returns `text` as the value of an attribute.
fn escape_attribute(text: &str) -> String {
    escape_xml(text).replace('"', "&quot;")
}

#[cfg(test)]
#[path = "../tests/unit/slnx_addition.rs"]
mod tests;
