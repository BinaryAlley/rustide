//! The [`DocumentPart`] type.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui::App;
use rustide_text::{TextSnapshot, TextVersion};
use rustide_text_search::SearchedParts;
use rustide_user_interface::{DocumentEntry, TextSurfaceHandle};

/// A part of an open document that is searched, such as its selection or the block at the caret (QUICKFIND-017). It knows the document as long as that is open,
/// so that searching again looks where the part has moved to by then.
#[derive(Debug, Clone)]
pub(crate) struct DocumentPart {
    /// The path of the document.
    path: PathBuf,
    /// What the place is called in the results.
    label: Arc<str>,
    /// The document.
    surface: TextSurfaceHandle,
    /// Where the part is in the text at `version`.
    parts: SearchedParts,
    /// The version.
    version: TextVersion,
}

impl DocumentPart {
    /// Creates the part of the document of `entry` that is at `parts` of its text as it is now, and is called `label`.
    ///
    /// # Errors
    ///
    /// Returns why the document cannot be searched by whoever asks now.
    pub(crate) fn new(entry: &DocumentEntry, parts: SearchedParts, label: &str, app: &App) -> Result<Self, String> {
        let surface = entry.text_surface(app)?.ok_or("The document shows no text that can be searched.")?;
        let version = surface.text_snapshot(app).ok_or("The document shows no text that can be searched.")?.version();
        Ok(Self { path: entry.path().to_path_buf(), label: label.into(), surface, parts, version })
    }

    /// Returns the path of the document.
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    /// Returns what the place is called.
    pub(crate) fn label(&self) -> &str {
        &self.label
    }

    /// Returns the part where it has moved to by the edits of its text since.
    ///
    /// # Errors
    ///
    /// Returns that the document was closed, after which nobody knows that.
    pub(crate) fn moved(&self, app: &App) -> Result<Self, String> {
        let version = self.surface.text_snapshot(app).map(|text| text.version());
        let parts = self.parts.moved(|place, bias| self.surface.map_offset(place, self.version, bias, app));
        let (version, parts) = version.zip(parts).ok_or("The document whose part was searched was closed, so the part cannot be found any more.")?;
        Ok(Self { parts, version, ..self.clone() })
    }

    /// Returns the text of the document as it is now with where the part is in it.
    ///
    /// # Errors
    ///
    /// Returns that the document was closed.
    pub(crate) fn text(&self, app: &App) -> Result<(TextSnapshot, SearchedParts), String> {
        let moved = self.moved(app)?;
        let text = self.surface.text_snapshot(app).ok_or("The document whose part was searched was closed.")?;
        Ok((text, moved.parts))
    }
}
