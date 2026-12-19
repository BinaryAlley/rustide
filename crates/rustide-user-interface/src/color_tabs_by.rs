//! The [`ColorTabsBy`] type.

/// What decides the color of a document's tab (DOCWELL-013): the choices of the setting `document-well.color-tabs-by` that Rustide can follow.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum ColorTabsBy {
    /// The kind of the file, by its extension (DOCWELL-039).
    #[default]
    FileExtension,
    /// The project that the file belongs to.
    Project,
    /// Nothing: no tab has a color (DOCWELL-040).
    None,
}
