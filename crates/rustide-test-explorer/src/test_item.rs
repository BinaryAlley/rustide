//! The [`TestItem`] type.

use std::path::{Path, PathBuf};

use rustide_platform::can_be_local_file;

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
    /// Returns the file of the method and its line when the file may be opened. The path is a word of the test program, so only one that can be that of an
    /// ordinary file on this computer is used at all, and that is told by the name alone, before anything asks the disk or the network about it (TESTEXP-027).
    pub(crate) fn openable_source(&self) -> Option<(&Path, u32)> {
        self.source.as_ref().filter(|(path, _)| can_be_local_file(path)).map(|(path, line)| (path.as_path(), *line))
    }
}
