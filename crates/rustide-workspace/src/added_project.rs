//! The [`AddedProject`] type: adding a project to a solution file, keeping everything else in it byte for byte (NEWPROJ-044, FILEOP-090).

use std::path::{Component, Path, PathBuf};

use rustide_platform::{is_same_path, normalize_lexically};

use crate::{
    ProjectAdditionError, ProjectConfigurations, SolutionEntry, SolutionFile, sln_addition::add_to_sln, slnx_addition::add_to_slnx,
    solution_file::file_stem_text,
};

/// The kinds of project that can be added, by the extension of their files, each with the identifier of the kind in a `.sln` file and whether a build of the
/// solution builds it by itself. The .NET SDK writes the same for them.
const PROJECT_TYPES: [(&str, ProjectType); 7] = [
    ("csproj", ProjectType { identifier: "FAE04EC0-301F-11D3-BF4B-00C04F79EFBC", is_built: true }),
    ("vbproj", ProjectType { identifier: "F184B08F-C81C-45F6-A57F-5ABD9991F28F", is_built: true }),
    ("fsproj", ProjectType { identifier: "F2A71F9B-5D33-465A-A702-920D77279786", is_built: true }),
    ("vcxproj", ProjectType { identifier: "8BC9CEB8-8B4A-11D0-8D11-00A0C91BC942", is_built: true }),
    ("esproj", ProjectType { identifier: "54A90642-561A-4BB1-A94E-469ADEE60C69", is_built: false }),
    ("sqlproj", ProjectType { identifier: "00D1A9C2-B5F0-4AF3-8072-F6C62B433612", is_built: false }),
    ("shproj", ProjectType { identifier: "D954291E-2A0B-460D-934E-DC6B0785DB48", is_built: false }),
];

/// A kind of project.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ProjectType {
    /// The identifier of the kind in a `.sln` file.
    pub identifier: &'static str,
    /// Whether a build of the solution builds such a project by itself.
    pub is_built: bool,
}

/// A project that is to be added to a solution file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddedProject {
    /// The absolute path of the project file. It may lie outside the solution's folder.
    pub path: PathBuf,
    /// The solution folder that the project goes into: the names from the top, or none for the solution itself.
    pub solution_folder: Vec<String>,
    /// The project's own configurations and platforms, which those of the solution are mapped to.
    pub configurations: ProjectConfigurations,
}

impl AddedProject {
    /// Returns whether the file at `path` is of a kind that can be added, by its extension.
    pub fn is_project_file(path: &Path) -> bool {
        type_of(path).is_some()
    }

    /// Returns the text of the solution file at `solution_path`, which `text` is, with the project added. Everything that was there is there still.
    ///
    /// # Errors
    ///
    /// Returns why it cannot be added. The texts are the ones the user sees.
    pub fn add_to(&self, solution_path: &Path, text: &str) -> Result<String, ProjectAdditionError> {
        let solution = SolutionFile::parse(solution_path, text).map_err(|error| ProjectAdditionError::Unusable { reason: format!("{error}.") })?;
        let kind = type_of(&self.path).ok_or_else(|| ProjectAdditionError::UnknownKind { file: file_name_text(&self.path) })?;
        self.check_place(&solution)?;
        let is_xml = solution_path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("slnx"));
        if is_xml { add_to_slnx(self, &solution, text) } else { add_to_sln(self, kind, &solution, text) }
    }

    /// Returns the name that the solution shows for the project.
    pub(crate) fn name(&self) -> String {
        file_stem_text(&self.path)
    }

    /// Checks that `solution` has the solution folder but not the project, and no other one of the same name at any place (NEWPROJ-051).
    ///
    /// # Errors
    ///
    /// Returns what stands in the way.
    pub fn check_place(&self, solution: &SolutionFile) -> Result<(), ProjectAdditionError> {
        let path = normalize_lexically(&self.path);
        if solution.project_paths().iter().any(|known| is_same_path(known, &path)) {
            return Err(ProjectAdditionError::AlreadyThere { name: self.name() });
        }
        let mut beside = solution.entries();
        for wanted in &self.solution_folder {
            beside = beside
                .iter()
                .find_map(|entry| match entry {
                    SolutionEntry::Folder { name, entries } if name == wanted => Some(entries.as_slice()),
                    SolutionEntry::Folder { .. } | SolutionEntry::Project { .. } | SolutionEntry::File { .. } => None,
                })
                .ok_or_else(|| ProjectAdditionError::NoSuchFolder { folder: self.solution_folder.join("/") })?;
        }
        let own_name = self.name();
        if has_project_named(solution.entries(), &own_name) { Err(ProjectAdditionError::SameName { name: own_name }) } else { Ok(()) }
    }

    /// Returns the path of the project as the file of `solution` is to write it, relative to its folder where that is possible, with `separator` between the
    /// names.
    ///
    /// # Errors
    ///
    /// Returns that a name in it is no text or has a control character, which no solution file can hold.
    pub(crate) fn written_path(&self, solution: &SolutionFile, separator: &str) -> Result<String, ProjectAdditionError> {
        let folder = normalize_lexically(solution.folder());
        let path = normalize_lexically(&self.path);
        let is_same = |first: &Component<'_>, second: &Component<'_>| is_same_path(Path::new(first.as_os_str()), Path::new(second.as_os_str()));
        let common_count = folder.components().zip(path.components()).take_while(|(first, second)| is_same(first, second)).count();
        let unwritable = || ProjectAdditionError::UnwritablePath { file: file_name_text(&self.path) };
        let written = if common_count == 0 {
            // Another drive has no relative path.
            path.to_str().map(str::to_owned).ok_or_else(unwritable)?
        } else {
            let up = folder.components().skip(common_count).map(|_| Some(".."));
            let names: Option<Vec<&str>> = up.chain(path.components().skip(common_count).map(|part| part.as_os_str().to_str())).collect();
            names.ok_or_else(unwritable)?.join(separator)
        };
        if written.chars().any(char::is_control) { Err(unwritable()) } else { Ok(written) }
    }
}

/// Returns whether one of `entries`, at any depth, is a project called `wanted`.
fn has_project_named(entries: &[SolutionEntry], wanted: &str) -> bool {
    entries.iter().any(|entry| match entry {
        SolutionEntry::Folder { entries: inside, .. } => has_project_named(inside, wanted),
        SolutionEntry::Project { name, .. } => name.eq_ignore_ascii_case(wanted),
        SolutionEntry::File { .. } => false,
    })
}

/// Returns the kind of the project file at `path`, or `None` when it is none that can be added.
fn type_of(path: &Path) -> Option<ProjectType> {
    let extension = path.extension()?;
    PROJECT_TYPES.iter().find(|(known, _)| extension.eq_ignore_ascii_case(known)).map(|(_, kind)| *kind)
}

/// Returns the name of the file at `path` for a sentence.
fn file_name_text(path: &Path) -> String {
    path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned()
}

/// Returns the separator that the first of the paths `written` with one has, or `usual` when none has one (FILEOP-093).
pub(crate) fn separator_of<'path>(written: impl Iterator<Item = &'path str>, usual: &'static str) -> &'static str {
    for path in written {
        if path.contains('\\') {
            return "\\";
        }
        if path.contains('/') {
            return "/";
        }
    }
    usual
}

#[cfg(test)]
#[path = "../tests/unit/added_project.rs"]
mod tests;
