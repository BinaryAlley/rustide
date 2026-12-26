//! Adding a project to the XML solution format, `.slnx`.

use crate::{
    AddedProject, ProjectAdditionError, SolutionFile,
    added_project::separator_of,
    slnx_reader::folder_segments,
    text_insertions::TextInsertions,
    xml_elements::{ChildPlace, XmlElements, escape_attribute},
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
    let file = XmlElements::of(text);
    file.check().map_err(|reason| ProjectAdditionError::Unusable { reason: format!("{reason}.") })?;
    let find = |is_wanted: &dyn Fn(usize, &str) -> bool| file.all().find(|(index, element)| is_wanted(*index, &element.name)).map(|(index, _)| index);
    let solution_element = find(&|index, name| name == "Solution" && file.get(index).is_some_and(|element| element.parent.is_none()));
    let solution_element = solution_element.ok_or_else(|| ProjectAdditionError::Unusable { reason: "it has no <Solution> element.".to_owned() })?;
    let paths: Vec<String> = file.all().filter(|(_, element)| element.name == "Project").filter_map(|(index, _)| file.attribute(index, "Path")).collect();
    let separator = separator_of(paths.iter().map(String::as_str), "/");
    let path = project.written_path(solution, separator)?;
    let element = ProjectElement { path: escape_attribute(&path), rules: rules_of(project, solution) };
    let folder = find(&|index, name| name == "Folder" && folder_segments(&file.attribute(index, "Name").unwrap_or_default()) == project.solution_folder);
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
    let mut insertions = TextInsertions::new(text);
    file.insert_child(&mut insertions, parent, ChildPlace::Last, &lines);
    Ok(insertions.finish())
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


#[cfg(test)]
#[path = "../tests/unit/slnx_addition.rs"]
mod tests;
