//! The [`OptionsEntry`] type.

use crate::GroupPlace;

/// An entry of the options window's tree: a section, a group of pages inside it, or a page (OPTIONS-070). What it is follows from where it stands and from what
/// is registered for it, not from a flag. [`crate::register_options_page`] documents the extension point.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OptionsEntry {
    /// The identifier, which never changes: the English names from the top to the entry, in small letters, joined by dots, with a hyphen for each space, such
    /// as `text-editor.c-sharp.tabs` (OPTIONS-076).
    pub id: &'static str,
    /// The name in the tree.
    pub name: &'static str,
    /// The identifier of the entry it is in; `None` for a section.
    pub parent: Option<&'static str>,
    /// Where it stands among the entries around it, lower places first; at an equal place the identifiers decide. Without a place, a section is sorted in by
    /// name after Debugging and a language after All Languages (OPTIONS-072), and anything else comes last.
    pub place: Option<GroupPlace>,
    /// Further words that a search finds it by (OPTIONS-061).
    pub search_words: &'static [&'static str],
}
