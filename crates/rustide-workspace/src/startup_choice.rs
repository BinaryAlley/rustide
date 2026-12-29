//! The [`StartupChoice`] type.

use serde_json::{Value, json};

use crate::LaunchProfileKey;

/// What stands for [`StartupChoice::CurrentSelection`] in a file.
const CURRENT_SELECTION: &str = "currentSelection";
/// The field with the name of a chosen profile.
const PROFILE: &str = "profile";
/// The field that says whether a chosen profile is in the shared file.
const IS_SHARED: &str = "isShared";

/// Which of the three ways to say what Start starts is on for a solution (REFS-041).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum StartupChoice {
    /// The startup project that was chosen.
    #[default]
    Single,
    /// The project that holds the item selected last in the tree of the solution.
    CurrentSelection,
    /// The launch profile with this key.
    Profile(LaunchProfileKey),
}

impl StartupChoice {
    /// Returns the choice as it is remembered, or `None` for the one that a solution without a remembered choice has.
    pub(crate) fn to_json(&self) -> Option<Value> {
        match self {
            Self::Single => None,
            Self::CurrentSelection => Some(CURRENT_SELECTION.into()),
            Self::Profile(key) => Some(json!({ PROFILE: key.name, IS_SHARED: key.is_shared })),
        }
    }

    /// Returns the choice that was remembered as `value`; one that makes no sense is the single project (REFS-058).
    pub(crate) fn of_json(value: &Value) -> Self {
        if value.as_str() == Some(CURRENT_SELECTION) {
            return Self::CurrentSelection;
        }
        value.get(PROFILE).and_then(Value::as_str).map_or(Self::Single, |name| {
            Self::Profile(LaunchProfileKey { name: name.to_owned(), is_shared: value.get(IS_SHARED).and_then(Value::as_bool).unwrap_or_default() })
        })
    }
}
