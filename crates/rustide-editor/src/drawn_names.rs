//! The [`DrawnNames`] type.

use std::sync::Arc;

use crate::NamePlaces;

/// A name that is drawn at places of a text in place of the one that stands there, while it is typed (RENAME-011). The text stays as it is.
///
/// Cloning it is cheap: the places are shared.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DrawnNames {
    /// The places.
    places: Arc<NamePlaces>,
    /// The name that is drawn there.
    name: Arc<str>,
    /// How many columns that takes.
    columns: usize,
}

impl DrawnNames {
    /// Creates what draws `name` at `places`. How long this takes does not depend on the number of these.
    pub fn new(places: Arc<NamePlaces>, name: Arc<str>) -> Self {
        Self { places, columns: name.chars().count(), name }
    }

    /// Returns the places.
    pub const fn places(&self) -> &Arc<NamePlaces> {
        &self.places
    }

    /// Returns the name that is drawn there.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Returns how many columns the name takes.
    pub(crate) const fn columns(&self) -> usize {
        self.columns
    }

    /// Returns how many columns the widest line with such a name takes.
    pub(crate) fn widest_columns(&self) -> usize {
        self.places.widest_columns(self.columns)
    }
}

#[cfg(test)]
#[path = "../tests/unit/drawn_names.rs"]
mod tests;
