//! The [`GroupPlace`] type.

/// Where a group that a feature adds to a menu, to the main toolbar or to the status bar stands among the other groups there: lower places come first. Among
/// the tabs below the documents it is a tool window's place ([`crate::DefaultPlace::BelowDocuments`]).
///
/// The shell's own groups stand at 100, 200, 300 and so on, so there is room before, between and after them. At an equal place the shell's group comes first,
/// and groups of features are ordered by their ids. The order in which features register never matters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GroupPlace(u32);

impl GroupPlace {
    /// Creates the place `place`.
    pub const fn new(place: u32) -> Self {
        Self(place)
    }
}
