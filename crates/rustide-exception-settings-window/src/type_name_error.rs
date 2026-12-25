//! The [`TypeNameError`] type.

use thiserror::Error;

use crate::type_name::MAXIMUM_NAME_LENGTH;

/// Why a text is not the full name of an exception type (DEBUGRUN-066).
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub(crate) enum TypeNameError {
    /// There is no name.
    #[error("The name of the exception type is missing.")]
    Empty,
    /// The name has too many characters.
    #[error("The name of an exception type can have at most {MAXIMUM_NAME_LENGTH} characters.")]
    TooLong,
    /// The name begins with something else than a name does.
    #[error("The name of an exception type begins with a letter or _, not with \"{found}\".")]
    WrongStart {
        /// The first character.
        found: char,
    },
    /// The name has a character that it cannot have.
    #[error("The name of an exception type can only have letters, digits and _ . + `, not \"{found}\".")]
    WrongCharacter {
        /// The character.
        found: char,
    },
}
