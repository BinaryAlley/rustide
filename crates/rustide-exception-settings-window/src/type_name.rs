//! The [`TypeName`] type.

use std::{borrow::Borrow, fmt};

use serde::{Deserialize, Serialize};

use crate::type_name_error::TypeNameError;

/// How many characters the name of a type can have (DEBUGRUN-066).
pub(crate) const MAXIMUM_NAME_LENGTH: usize = 512;

/// The full name of an exception type as the debugger reads it, with a dot before a nested type (DEBUGRUN-066). It has no space and no comma, which would end
/// it for the debugger.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub(crate) struct TypeName(String);

impl TypeName {
    /// Returns the name that `text` is, without the spaces around it and with a dot in place of each plus sign.
    ///
    /// # Errors
    ///
    /// Returns why `text` is not the name of a type.
    pub(crate) fn parse(text: &str) -> Result<Self, TypeNameError> {
        let name = text.trim();
        let first = name.chars().next().ok_or(TypeNameError::Empty)?;
        if name.chars().nth(MAXIMUM_NAME_LENGTH).is_some() {
            return Err(TypeNameError::TooLong);
        }
        if !first.is_alphabetic() && first != '_' {
            return Err(TypeNameError::WrongStart { found: first });
        }
        let can_have = |character: char| character.is_alphanumeric() || matches!(character, '_' | '.' | '+' | '`');
        match name.chars().find(|character| !can_have(*character)) {
            Some(found) => Err(TypeNameError::WrongCharacter { found }),
            None => Ok(Self(name.replace('+', "."))),
        }
    }

    /// Returns whether it names a generic type, at which the debugger does not pause (DEBUGRUN-066).
    pub(crate) fn is_generic(&self) -> bool {
        self.0.contains('`')
    }

    /// Returns the name.
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for TypeName {
    type Error = TypeNameError;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        Self::parse(&text)
    }
}

impl From<TypeName> for String {
    fn from(name: TypeName) -> Self {
        name.0
    }
}

impl Borrow<str> for TypeName {
    fn borrow(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for TypeName {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

#[cfg(test)]
#[path = "../tests/unit/type_name.rs"]
mod tests;
