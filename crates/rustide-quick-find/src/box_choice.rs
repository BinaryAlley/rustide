//! The [`BoxChoice`] type.

use rustide_text_search::SearchOption;

use crate::box_place::BoxPlace;

/// What the user changes in the box, with its new value (QUICKFIND-042).
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum BoxChoice {
    /// The text to search for.
    Text(String),
    /// Whether an option is on.
    Option(SearchOption, bool),
    /// The text that takes the place of the matches.
    NewText(String),
    /// Whether that takes over the capitals of the match.
    PreserveCase(bool),
    /// Whether the box has the row for it.
    ReplaceShown(bool),
    /// Where to search.
    Place(BoxPlace),
    /// How wide every box is, in logical pixels.
    Width(f32),
}

impl BoxChoice {
    /// What commands call whether the box has the row for the new text.
    pub(crate) const IS_REPLACE_SHOWN: &'static str = "isReplaceShown";
    /// What commands call the new text.
    pub(crate) const NEW_TEXT: &'static str = "newText";
    /// What commands call where to search.
    pub(crate) const PLACE: &'static str = "place";
    /// What commands call whether the new text takes over capitals.
    pub(crate) const PRESERVE_CASE: &'static str = "preserveCase";
    /// What commands call the search text.
    pub(crate) const TEXT: &'static str = "text";
    /// What commands call the width.
    pub(crate) const WIDTH: &'static str = "width";

    /// Returns the choice that commands call `name` with the value that they write as `value`.
    ///
    /// # Errors
    ///
    /// Returns why there is no such choice or value.
    pub(crate) fn from_arguments(name: &str, value: &str) -> Result<Self, String> {
        match name {
            Self::TEXT => Ok(Self::Text(value.to_owned())),
            Self::NEW_TEXT => Ok(Self::NewText(value.to_owned())),
            Self::PRESERVE_CASE => Ok(Self::PreserveCase(flag(name, value)?)),
            Self::IS_REPLACE_SHOWN => Ok(Self::ReplaceShown(flag(name, value)?)),
            Self::PLACE => {
                let place = BoxPlace::from_name(value).ok_or_else(|| format!("There is no place called \"{value}\"."))?;
                if place.is_implemented() { Ok(Self::Place(place)) } else { Err(format!("Searching in \"{}\" is not implemented yet.", place.label())) }
            }
            Self::WIDTH => {
                let width = value.parse().ok().filter(|width: &f32| width.is_finite()).ok_or("The width is a number of pixels.")?;
                Ok(Self::Width(width))
            }
            _ => {
                let option =
                    SearchOption::ALL.into_iter().find(|option| option.name() == name).ok_or_else(|| format!("There is no choice called \"{name}\"."))?;
                Ok(Self::Option(option, flag(name, value)?))
            }
        }
    }
}

/// Returns whether the choice `name` is on, which `value` says.
///
/// # Errors
///
/// Returns that it says neither.
fn flag(name: &str, value: &str) -> Result<bool, String> {
    value.parse().map_err(|_| format!("{name} is either true or false."))
}

#[cfg(test)]
#[path = "../tests/unit/box_choice.rs"]
mod tests;
