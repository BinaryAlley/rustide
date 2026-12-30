//! The [`CallingMethod`] type.

use std::path::PathBuf;

/// A method that uses a member in its own body and can be a test (REFHINT-033).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CallingMethod {
    /// The file of the project it belongs to.
    pub project_path: PathBuf,
    /// The full name of the type it is in, with dots and without type parameters.
    pub type_name: String,
    /// Its name, without type parameters.
    pub method_name: String,
}
