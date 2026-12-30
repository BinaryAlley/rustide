//! The [`SearchedText`] type.

use std::path::{Path, PathBuf};

use gpui::App;
use rustide_commands::ReadingNeeds;
use rustide_user_interface::{
    DocumentEntry, DocumentWell, FileAccess, JoinedText, TextMarkKind, TextPart, TextSurfaceHandle, ToolWindowId, ToolWindowText, open_document,
};

use crate::{box_place::BoxPlace, document_search::CANNOT_BE_CHANGED};

/// The marks of all matches in a document (QUICKFIND-014).
static MATCHES: TextMarkKind = TextMarkKind {
    id: "quick-find.match",
    order: 11,
    fill: |colors| colors.find_match,
    border: None,
    scroll_bar: Some(|colors| colors.find_match_scroll_bar),
    text: None,
    margin_icon: None,
    line_bar: None,
};

/// The mark of the match that is selected. In the scroll bar it looks as the others do, which have a mark there already.
static SELECTED_MATCH: TextMarkKind = TextMarkKind {
    id: "quick-find.selected-match",
    order: 12,
    fill: |colors| colors.find_match_selected,
    border: None,
    scroll_bar: None,
    text: None,
    margin_icon: None,
    line_bar: None,
};

/// The marks of all matches in a tool window, which have a fill of their own there (QUICKFIND-036).
static MATCHES_IN_TOOL_WINDOW: TextMarkKind = TextMarkKind {
    id: "quick-find.match",
    order: 11,
    fill: |colors| colors.output_find_match,
    border: None,
    scroll_bar: Some(|colors| colors.find_match_scroll_bar),
    text: None,
    margin_icon: None,
    line_bar: None,
};

/// The mark of the match there that is selected.
static SELECTED_MATCH_IN_TOOL_WINDOW: TextMarkKind = TextMarkKind {
    id: "quick-find.selected-match",
    order: 12,
    fill: |colors| colors.output_find_match_selected,
    border: None,
    scroll_bar: None,
    text: None,
    margin_icon: None,
    line_bar: None,
};

/// A text that has a box of Quick Find of its own.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum SearchedText {
    /// The open document at this path.
    Document(PathBuf),
    /// One of the texts that the open document at this path shows beside each other, by its name there, such as a side of a comparison (COMPARE-047).
    Part(PathBuf, &'static str),
    /// The text that this tool window shows, such as the chosen output (QUICKFIND-036). It can be searched but not changed.
    ToolWindow(ToolWindowId),
}

impl From<&DocumentEntry> for SearchedText {
    fn from(entry: &DocumentEntry) -> Self {
        Self::Document(entry.path().to_path_buf())
    }
}

impl SearchedText {
    /// Returns the text of `entry` that commands are about: that with the keyboard when it shows several.
    pub(crate) fn in_use_of(entry: &DocumentEntry, app: &App) -> Self {
        entry.text_parts(app).first().map_or_else(|| Self::from(entry), |part| Self::Part(entry.path().to_path_buf(), part.name))
    }

    /// Returns the path of the document, or `None` for a tool window.
    pub(crate) fn path(&self) -> Option<&Path> {
        match self {
            Self::Document(path) | Self::Part(path, _) => Some(path),
            Self::ToolWindow(_) => None,
        }
    }

    /// Returns the tool window, or `None` for a document.
    pub(crate) const fn tool_window(&self) -> Option<ToolWindowId> {
        match self {
            Self::Document(_) | Self::Part(..) => None,
            Self::ToolWindow(id) => Some(*id),
        }
    }

    /// Returns the place that is all of the text.
    pub(crate) const fn whole(&self) -> BoxPlace {
        match self {
            Self::Document(_) | Self::Part(..) => BoxPlace::CurrentDocument,
            Self::ToolWindow(_) => BoxPlace::CurrentWindow,
        }
    }

    /// Returns the marks of all matches and that of the selected one.
    pub(crate) const fn mark_kinds(&self) -> [&'static TextMarkKind; 2] {
        match self {
            Self::Document(_) | Self::Part(..) => [&MATCHES, &SELECTED_MATCH],
            Self::ToolWindow(_) => [&MATCHES_IN_TOOL_WINDOW, &SELECTED_MATCH_IN_TOOL_WINDOW],
        }
    }

    /// Returns whether a tool window has no text any more, or a comparison does not show this one by itself any more, so that nothing can be searched there. A
    /// document that was closed takes its search with it.
    pub(crate) fn is_gone(&self, documents: &DocumentWell, app: &App) -> bool {
        match self {
            Self::Document(_) => false,
            Self::Part(path, name) => documents.find(path).is_some_and(|entry| {
                // Its removed lines are shown in the other text.
                entry.text_parts(app).iter().any(|part| part.joined.is_some() && part.name != *name)
            }),
            Self::ToolWindow(id) => ToolWindowText::of_tool_window(app, *id).is_none_or(|text| text.name(app).is_none()),
        }
    }

    /// Returns the removed lines that are shown in the text, if there are any and whoever asks may use it (COMPARE-053).
    pub(crate) fn joined(&self, documents: &DocumentWell, app: &App) -> Option<JoinedText> {
        if matches!(self, Self::Part(..)) { self.part(documents, app).ok()?.joined } else { None }
    }

    /// Returns whether it is the text that the user works in, or for a document the active one of `documents`.
    pub(crate) fn is_in_front(&self, documents: &DocumentWell, app: &App) -> bool {
        match self {
            Self::Document(path) => documents.active().is_some_and(|entry| entry.path() == path),
            Self::Part(..) => documents.active().is_some_and(|entry| Self::in_use_of(entry, app) == *self),
            Self::ToolWindow(id) => ToolWindowText::in_use(app) == Some(*id),
        }
    }

    /// Returns what shows the text, as whoever asks now may use it.
    ///
    /// # Errors
    ///
    /// Returns why that is not possible: the text is gone, the document shows none, or it is closed to the agent that asks.
    pub(crate) fn surface(&self, documents: &DocumentWell, app: &App) -> Result<TextSurfaceHandle, String> {
        match self {
            Self::Document(path) => {
                let entry = documents.find(path).ok_or("The document was closed.")?;
                // An agent gets here for a tab with several texts too, of which it is told none.
                entry.searchable_parts(app)?;
                entry.text_surface(app)?.ok_or_else(|| "This document shows no text that can be searched.".to_owned())
            }
            Self::Part(..) => Ok(self.part(documents, app)?.surface),
            Self::ToolWindow(id) => {
                let text = ToolWindowText::of_tool_window(app, *id).filter(|text| text.name(app).is_some()).ok_or("The tool window shows no text.")?;
                text.check_reading(app)?;
                Ok(text.surface().clone())
            }
        }
    }

    /// Returns this text among those that its document shows beside each other.
    ///
    /// # Errors
    ///
    /// Returns that the document was closed, or that it is closed to whoever asks.
    fn part(&self, documents: &DocumentWell, app: &App) -> Result<TextPart, String> {
        let Self::Part(path, name) = self else { return Err("This text is the only one of its document.".to_owned()) };
        let entry = documents.find(path).ok_or("The document was closed.")?;
        entry.searchable_parts(app)?.into_iter().find(|part| part.name == *name).ok_or_else(|| "This document shows no text that can be searched.".to_owned())
    }

    /// Returns the document that changes the text.
    ///
    /// # Errors
    ///
    /// Returns that it was closed, or that nobody can change the text.
    pub(crate) fn document(&self, documents: &DocumentWell, app: &App) -> Result<DocumentEntry, String> {
        match self {
            Self::Document(path) => documents.find(path).cloned().ok_or_else(|| "The document was closed.".to_owned()),
            Self::Part(..) => self.part(documents, app)?.changes.ok_or_else(|| "This version of the text cannot be changed.".to_owned()),
            Self::ToolWindow(_) => Err(CANNOT_BE_CHANGED.to_owned()),
        }
    }

    /// Returns what an agent needs to read what was taken from the text or found in it: the permission for a sensitive output (DEBUGRUN-082), and what no agent
    /// has for a document from a folder that is closed to agents (MCPOPTIONS-054), or for a text in which agents cannot search (COMPARE-105).
    pub(crate) fn needs(&self, app: &App) -> ReadingNeeds {
        match self {
            // Agents may read a comparison that is open to them, but not search in it, whichever files it compares.
            Self::Part(..) => ReadingNeeds::of_closed_search(),
            Self::Document(path) => {
                let destination = open_document(app, path).and_then(|entry| entry.destination(app));
                FileAccess::needs_of(app, path, destination.as_ref())
            }
            Self::ToolWindow(id) => ToolWindowText::of_tool_window(app, *id).map_or_default(|text| text.needs(app)),
        }
    }
}
