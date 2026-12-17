//! The [`ProjectKind`] type.

use std::path::Path;

use rustide_host_protocol::EvaluatedProject;

/// The kind of a project, which decides its icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ProjectKind {
    /// A C# project that is neither a web nor a test project.
    CSharp,
    /// A C# project that uses the web SDK.
    Web,
    /// A C# test project.
    Test,
    /// A project of another kind, such as a container orchestration project.
    Other,
}

impl ProjectKind {
    /// Returns the kind of the project at `project_path`, from its extension and, once known, its evaluation.
    pub fn of_project(project_path: &Path, evaluation: Option<&EvaluatedProject>) -> Self {
        let is_csharp = project_path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("csproj"));
        match (is_csharp, evaluation) {
            (false, _) => Self::Other,
            (true, Some(project)) if project.is_test_project => Self::Test,
            (true, Some(project)) if project.is_web_project => Self::Web,
            (true, _) => Self::CSharp,
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/project_kind.rs"]
mod tests;
