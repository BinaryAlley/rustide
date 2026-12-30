//! The [`SearchedTextPart`] type.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui::{App, SharedString};
use rustide_commands::ReadingNeeds;
use rustide_text::{Bias, ByteOffset, TextSnapshot};
use rustide_text_search::SearchedParts;
use rustide_user_interface::{AgentPermissions, DocumentEntry, TextSurfaceHandle, ToolWindowId, ToolWindowText};

use crate::{
    file_to_search::{FileToSearch, TextSource},
    path_key::PathKey,
    search_result::SearchResult,
};

/// A text that is searched as it is shown: the selection or the block at the caret of an open document (QUICKFIND-017), or the text of a tool window, all of it
/// or a part (QUICKFIND-036). It knows what shows the text as long as that is there, so that searching again looks where the part has moved to by then.
#[derive(Debug, Clone)]
pub(crate) struct SearchedTextPart {
    /// Whose text it is.
    owner: TextOwner,
    /// What the place is called in the results.
    label: Arc<str>,
    /// What shows the text.
    surface: TextSurfaceHandle,
    /// The text when it was searched.
    text: TextSnapshot,
    /// Where the part is in it, or `None` for all of it, however long it gets.
    parts: Option<SearchedParts>,
    /// What an agent needs to read what was found in it, which is something for the sensitive text of a tool window (DEBUGRUN-082).
    needs: ReadingNeeds,
}

/// What a text belongs to.
#[derive(Debug, Clone)]
enum TextOwner {
    /// The open document at this path.
    Document(PathBuf),
    /// This tool window, and what the text in it is called.
    ToolWindow(ToolWindowId, SharedString),
}

impl SearchedTextPart {
    /// Creates the part of the document of `entry` that is at `parts` of its text as it is now, and is called `label`.
    ///
    /// # Errors
    ///
    /// Returns why the document cannot be searched by whoever asks now.
    pub(crate) fn of_document(entry: &DocumentEntry, parts: SearchedParts, label: &str, app: &App) -> Result<Self, String> {
        let surface = entry.text_surface(app)?.ok_or("The document shows no text that can be searched.")?;
        let text = surface.text_snapshot(app).ok_or("The document shows no text that can be searched.")?;
        Ok(Self {
            owner: TextOwner::Document(entry.path().to_path_buf()),
            label: label.into(),
            surface,
            text,
            parts: Some(parts),
            needs: ReadingNeeds::default(),
        })
    }

    /// Creates the part at `parts` of the text that the tool window with the identifier `id` shows now, or all of it, which is called `label`.
    ///
    /// # Errors
    ///
    /// Returns that it shows none, or that it is withheld from the agent that asks.
    pub(crate) fn of_tool_window(id: &str, parts: Option<SearchedParts>, label: &str, app: &App) -> Result<Self, String> {
        const NO_TEXT: &str = "The tool window shows no text that can be searched.";
        let (tool_window, shown) = ToolWindowText::all(app).find(|(tool_window, _)| tool_window.as_str() == id).ok_or(NO_TEXT)?;
        shown.check_reading(app)?;
        let (name, text) = shown.name(app).zip(shown.surface().text_snapshot(app)).ok_or(NO_TEXT)?;
        let (surface, needs) = (shown.surface().clone(), shown.needs(app));
        Ok(Self { owner: TextOwner::ToolWindow(tool_window, name), label: label.into(), surface, text, parts, needs })
    }

    /// Checks whether whoever asks right now may read what was found in the text, also when the tool window shows another one by now.
    ///
    /// # Errors
    ///
    /// Returns what an agent gets in place of it.
    pub(crate) fn check_reading(&self, app: &App) -> Result<(), String> {
        AgentPermissions::check_needs(app, &self.needs)
    }

    /// Returns what the place is called.
    pub(crate) fn label(&self) -> &str {
        &self.label
    }

    /// Returns the tool window whose text it is, or `None` for a document.
    pub(crate) const fn tool_window(&self) -> Option<ToolWindowId> {
        match &self.owner {
            TextOwner::Document(_) => None,
            TextOwner::ToolWindow(id, _) => Some(*id),
        }
    }

    /// Returns the part where it has moved to by the edits of its text since.
    ///
    /// # Errors
    ///
    /// Returns that the text is gone, after which nobody knows that, or that it is withheld from the agent that asks.
    pub(crate) fn moved(&self, app: &App) -> Result<Self, String> {
        let gone = match self.owner {
            TextOwner::Document(_) => "The document whose part was searched was closed, so the part cannot be found any more.",
            TextOwner::ToolWindow(..) => "The text that was searched is not shown any more.",
        };
        let text = self.surface.text_snapshot(app).ok_or(gone)?;
        let version = self.text.version();
        let moved = |parts: &SearchedParts| parts.moved(|place, bias| self.surface.map_offset(place, version, bias, app)).ok_or(gone);
        let parts = self.parts.as_ref().map(moved).transpose()?;
        let (owner, needs) = match &self.owner {
            TextOwner::Document(path) => (TextOwner::Document(path.clone()), ReadingNeeds::default()),
            TextOwner::ToolWindow(id, _) => {
                let shown = ToolWindowText::of_tool_window(app, *id).ok_or(gone)?;
                shown.check_reading(app)?;
                (TextOwner::ToolWindow(*id, shown.name(app).ok_or(gone)?), shown.needs(app))
            }
        };
        Ok(Self { owner, label: Arc::clone(&self.label), surface: self.surface.clone(), text, parts, needs })
    }

    /// Returns where the part is in the text as it is now, or `None` for all of it.
    ///
    /// # Errors
    ///
    /// Returns that the text is gone.
    pub(crate) fn parts_now(&self, app: &App) -> Result<Option<SearchedParts>, String> {
        self.moved(app).map(|moved| moved.parts)
    }

    /// Returns the text as it is now with where the part is in it, as a search takes it.
    ///
    /// # Errors
    ///
    /// Returns that the text is gone.
    pub(crate) fn to_search(&self, app: &App) -> Result<FileToSearch, String> {
        let Self { owner, text, parts, .. } = self.moved(app)?;
        let files = self.tool_window().and_then(|id| ToolWindowText::of_tool_window(app, id)?.files(app));
        let source = match (files, parts) {
            (Some(files), parts) => TextSource::ToolWindow { text, parts, files },
            (None, Some(searched)) => TextSource::Part(text, searched),
            (None, None) => TextSource::Document(text),
        };
        Ok(match owner {
            TextOwner::Document(path) => FileToSearch::new(&path, source),
            // The name keeps the results of one output apart from those of another.
            TextOwner::ToolWindow(_, name) => FileToSearch { key: PathKey::new(Path::new(name.as_ref())), path: PathBuf::new(), source },
        })
    }

    /// Returns where the first match of `result`, which was found in the text, is now, or `None` when its line is not there any more.
    pub(crate) fn place_of(&self, result: &SearchResult, app: &App) -> Option<ByteOffset> {
        let now = self.surface.text_snapshot(app)?;
        let place = self.surface.map_offset(ByteOffset::new(result.first_match()), self.text.version(), Bias::Left, app)?;
        now.line_text(now.line_of(place))?.contains(&*result.text).then_some(place)
    }

    /// Returns what shows the text.
    pub(crate) const fn surface(&self) -> &TextSurfaceHandle {
        &self.surface
    }
}
