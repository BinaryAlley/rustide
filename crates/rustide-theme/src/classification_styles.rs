//! The [`ClassificationStyles`] type.

use crate::ClassificationStyle;

/// A theme's styles for the classifications that language services give text, keyed by classification name.
///
/// Classification names are dotted, from the general to the particular (`type.class`). A theme need not name every
/// classification: [`ClassificationStyles::style_for`] falls back to the nearest ancestor it names, so a theme can
/// style a whole family at once and still be used with a language that brings its own particular kinds. Text whose
/// classification, and every ancestor of it, the theme does not name is drawn in the plain editor text color.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ClassificationStyles {
    /// The styled classification names and their styles.
    entries: Vec<(&'static str, ClassificationStyle)>,
}

impl ClassificationStyles {
    /// Creates the styles `entries`, each a classification name and its style. When a name appears more than once,
    /// the last entry wins.
    pub fn new(entries: Vec<(&'static str, ClassificationStyle)>) -> Self {
        Self { entries }
    }

    /// Returns the style of the classification named `name`: its own, or else that of its nearest ancestor the theme
    /// names (`type.class` falls back to `type`), or `None` when the theme names neither.
    pub fn style_for(&self, name: &str) -> Option<ClassificationStyle> {
        let mut candidate = Some(name);
        while let Some(current) = candidate {
            if let Some((_, style)) = self.entries.iter().rev().find(|(entry_name, _)| *entry_name == current) {
                return Some(*style);
            }
            candidate = current.rsplit_once('.').map(|(parent, _)| parent);
        }
        None
    }
}

#[cfg(test)]
#[path = "../tests/unit/classification_styles.rs"]
mod tests;
