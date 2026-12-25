//! The [`SearchedText`] type.

use std::path::{Path, PathBuf};

use gpui::App;
use rustide_commands::ReadingNeeds;
use rustide_user_interface::{DocumentEntry, DocumentWell, FileAccess, TextMarkKind, TextSurfaceHandle, ToolWindowId, ToolWindowText, open_document};

use crate::box_place::BoxPlace;

/// The marks of all matches in a document (QUICKFIND-014).
static MATCHES: TextMarkKind = TextMarkKind {
    id: "quick-find.match",
    order: 11,
    fill: |colors| colors.find_match,
    border: None,
    scroll_bar: Some(|colors| colors.find_match_scroll_bar),
    text: None,
    margin_icon: None,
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
};

/// A text that has a box of Quick Find of its own.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum SearchedText {
    /// The open document at this path.
    Document(PathBuf),
    /// The text that this tool window shows, such as the chosen output (QUICKFIND-036). It can be searched but not changed.
    ToolWindow(ToolWindowId),
}

impl From<&DocumentEntry> for SearchedText {
    fn from(entry: &DocumentEntry) -> Self {
        Self::Document(entry.path().to_path_buf())
    }
}

impl SearchedText {
    /// Returns the path of the document, or `None` for a tool window.
    pub(crate) fn path(&self) -> Option<&Path> {
        match self {
            Self::Document(path) => Some(path),
            Self::ToolWindow(_) => None,
        }
    }

    /// Returns the tool window, or `None` for a document.
    pub(crate) const fn tool_window(&self) -> Option<ToolWindowId> {
        match self {
            Self::Document(_) => None,
            Self::ToolWindow(id) => Some(*id),
        }
    }

    /// Returns the place that is all of the text.
    pub(crate) const fn whole(&self) -> BoxPlace {
        match self {
            Self::Document(_) => BoxPlace::CurrentDocument,
            Self::ToolWindow(_) => BoxPlace::CurrentWindow,
        }
    }

    /// Returns the marks of all matches and that of the selected one.
    pub(crate) const fn mark_kinds(&self) -> [&'static TextMarkKind; 2] {
        match self {
            Self::Document(_) => [&MATCHES, &SELECTED_MATCH],
            Self::ToolWindow(_) => [&MATCHES_IN_TOOL_WINDOW, &SELECTED_MATCH_IN_TOOL_WINDOW],
        }
    }

    /// Returns whether a tool window has no text any more, so that nothing can be searched there. A document that was closed takes its search with it.
    pub(crate) fn is_gone(&self, app: &App) -> bool {
        self.tool_window().is_some_and(|id| ToolWindowText::of_tool_window(app, id).is_none_or(|text| text.name(app).is_none()))
    }

    /// Returns whether it is the text that the user works in, or for a document the active one of `documents`.
    pub(crate) fn is_in_front(&self, documents: &DocumentWell, app: &App) -> bool {
        match self {
            Self::Document(path) => documents.active().is_some_and(|entry| entry.path() == path),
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
                entry.text_surface(app)?.ok_or_else(|| "This document shows no text that can be searched.".to_owned())
            }
            Self::ToolWindow(id) => {
                let text = ToolWindowText::of_tool_window(app, *id).filter(|text| text.name(app).is_some()).ok_or("The tool window shows no text.")?;
                text.check_reading(app)?;
                Ok(text.surface().clone())
            }
        }
    }

    /// Returns what an agent needs to read what was taken from the text or found in it: the permission for a sensitive output (DEBUGRUN-082), and what no agent
    /// has for a document from a folder that is closed to agents (MCPOPTIONS-054).
    pub(crate) fn needs(&self, app: &App) -> ReadingNeeds {
        match self {
            Self::Document(path) => {
                let destination = open_document(app, path).and_then(|entry| entry.destination(app));
                FileAccess::needs_of(app, path, destination.as_ref())
            }
            Self::ToolWindow(id) => ToolWindowText::of_tool_window(app, *id).and_then(|text| text.permission(app)).into(),
        }
    }
}
