//! The [`TestItem`] type.

use std::path::{Path, PathBuf};

use rustide_platform::{can_be_file_in_shared_folder, can_be_local_file};

/// A test that was found in a test project, as the test platform names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestItem {
    /// The project the test is in, by the path of its project file.
    pub project_path: PathBuf,
    /// The framework the project was built for, such as `net11.0`.
    pub target_framework: String,
    /// What names the test within its project and framework. A run reports its result by it.
    pub identifier: String,
    /// The name with namespace, class and method. The cases of one method have the same.
    pub fully_qualified_name: String,
    /// The name the list shows: the method, with its arguments for a case.
    pub name: String,
    /// The namespace of the test's class, if it has one.
    pub namespace_name: Option<String>,
    /// The class of the test, if it is in one.
    pub class_name: Option<String>,
    /// The method of the test, if it is one. Tests of one class with the same method are the cases of that method.
    pub method_name: Option<String>,
    /// The file of the method and its line, counted from 1, if they are known.
    pub source: Option<(PathBuf, u32)>,
    /// The traits of the test, each a name and a value.
    pub traits: Vec<(String, String)>,
}

impl TestItem {
    /// Returns the file of the method and its line when the file may be opened while the solution in `solution_folder` is open ([`can_open_named_file`]).
    pub(crate) fn openable_source(&self, solution_folder: Option<&Path>) -> Option<(&Path, u32)> {
        self.source.as_ref().filter(|(path, _)| can_open_named_file(path, solution_folder)).map(|(path, line)| (path.as_path(), *line))
    }
}

/// Returns whether the file at `path`, which is a word of a test program, may be opened (TESTEXP-027): it can be an ordinary file on this computer, or one in
/// `solution_folder`, the folder of the open solution, when that is on another computer. The names alone tell, before anything asks the disk or the network.
pub(crate) fn can_open_named_file(path: &Path, solution_folder: Option<&Path>) -> bool {
    can_be_local_file(path) || solution_folder.is_some_and(|folder| can_be_file_in_shared_folder(path, folder))
}
