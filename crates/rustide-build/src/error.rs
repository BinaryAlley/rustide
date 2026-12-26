//! The errors of this crate.

/// Why the text of a project file cannot be changed. The texts continue a sentence that names the file (BUILDCONFIG-056).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub(crate) enum ProjectFileEditError {
    /// The text is no project file, so that nothing in it can be told for certain.
    #[error("it is no valid project file: {reason}.")]
    Invalid {
        /// What is wrong with it.
        reason: String,
    },
    /// The names that change are given under a condition, so that new ones would hold only sometimes.
    #[error("it gives its {property} under a condition.")]
    UnderCondition {
        /// The name of the property.
        property: &'static str,
    },
    /// The changed text does not have everything that the old one has, or does not say what it is to say.
    #[error("it is written in a way in which something else in it would be lost.")]
    WouldLose,
}
