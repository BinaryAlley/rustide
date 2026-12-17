//! The [`DocumentWell`] type: the open documents, in tab order, and which one is active.

use std::{
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui::{Context, EventEmitter, Subscription};
use serde_json::{Value, json};

use crate::{DocumentEntry, DocumentError};

/// What the document well tells its view.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DocumentWellEvent {
    /// The document at this path became the active one and should take the focus.
    Activated(PathBuf),
}

/// An open document.
#[derive(Debug)]
struct OpenDocument {
    /// The document.
    entry: DocumentEntry,
    /// Whether its tab is pinned: pinned tabs stay before the others.
    is_pinned: bool,
    /// Keeps the well redrawn when the document changes.
    _subscription: Subscription,
}

/// The open documents in tab order, and which one is active.
#[derive(Debug, Default)]
pub struct DocumentWell {
    /// The documents in tab order.
    documents: Vec<OpenDocument>,
    /// The paths of the open documents, the most recently active first.
    recent: Vec<PathBuf>,
}

impl EventEmitter<DocumentWellEvent> for DocumentWell {}

impl DocumentWell {
    /// Creates an empty document well.
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the open documents in tab order.
    pub fn documents(&self) -> Vec<&DocumentEntry> {
        self.documents.iter().map(|document| &document.entry).collect()
    }

    /// Returns the active document.
    pub fn active(&self) -> Option<&DocumentEntry> {
        self.recent.first().and_then(|path| self.find(path))
    }

    /// Returns the open document at `path`.
    pub fn find(&self, path: &Path) -> Option<&DocumentEntry> {
        self.position(path).and_then(|index| self.documents.get(index)).map(|document| &document.entry)
    }

    /// Returns whether the tab of the document at `path` is pinned.
    pub fn is_pinned(&self, path: &Path) -> bool {
        self.position(path).and_then(|index| self.documents.get(index)).is_some_and(|document| document.is_pinned)
    }

    /// Adds `entry` as the last unpinned tab and activates it; when its file is already open, activates that tab.
    pub fn open(&mut self, entry: DocumentEntry, context: &mut Context<'_, Self>) {
        let path = entry.path().to_path_buf();
        if self.position(&path).is_none() {
            let well = context.entity().downgrade();
            let redraw: Rc<dyn Fn(&mut gpui::App)> = Rc::new(move |changed_app| {
                if well.update(changed_app, |_, well_context| well_context.notify()).is_err() {
                    tracing::debug!("a document changed after the well was closed");
                }
            });
            let subscription = entry.observe(context, redraw);
            self.documents.push(OpenDocument { entry, is_pinned: false, _subscription: subscription });
        }
        self.make_active(path, context);
    }

    /// Activates the document at `path`.
    ///
    /// # Errors
    ///
    /// Returns [`DocumentError::NotOpen`] when no document has this path.
    pub fn activate(&mut self, path: &Path, context: &mut Context<'_, Self>) -> Result<(), DocumentError> {
        self.require(path)?;
        self.make_active(path.to_path_buf(), context);
        Ok(())
    }

    /// Activates the next document in tab order, or the previous one when `is_forward` is false, wrapping around.
    ///
    /// # Errors
    ///
    /// Returns [`DocumentError::NoDocument`] when no document is open.
    pub fn activate_neighbor(&mut self, is_forward: bool, context: &mut Context<'_, Self>) -> Result<(), DocumentError> {
        let count = self.documents.len();
        let active = self.recent.first().and_then(|path| self.position(path)).ok_or(DocumentError::NoDocument)?;
        let next = if is_forward { (active + 1) % count } else { (active + count - 1) % count };
        let path = self.documents.get(next).map(|document| document.entry.path().to_path_buf()).ok_or(DocumentError::NoDocument)?;
        self.make_active(path, context);
        Ok(())
    }

    /// Closes the document at `path`; the document active before it becomes active again.
    ///
    /// # Errors
    ///
    /// Returns [`DocumentError::NotOpen`] when no document has this path.
    pub fn close(&mut self, path: &Path, context: &mut Context<'_, Self>) -> Result<(), DocumentError> {
        let index = self.require(path)?;
        self.documents.remove(index);
        let was_active = self.recent.first().is_some_and(|active| active == path);
        self.recent.retain(|recent| recent != path);
        if was_active && let Some(next) = self.recent.first().cloned() {
            context.emit(DocumentWellEvent::Activated(next));
        }
        context.notify();
        Ok(())
    }

    /// Pins the tab of the document at `path`, or unpins it when it is pinned. A pinned tab moves to the end of the
    /// pinned tabs, before every unpinned one; an unpinned tab moves to the start of the unpinned ones.
    ///
    /// # Errors
    ///
    /// Returns [`DocumentError::NotOpen`] when no document has this path.
    pub fn toggle_pinned(&mut self, path: &Path, context: &mut Context<'_, Self>) -> Result<(), DocumentError> {
        let index = self.require(path)?;
        let mut document = self.documents.remove(index);
        document.is_pinned = !document.is_pinned;
        let pinned_count = self.documents.iter().take_while(|other| other.is_pinned).count();
        self.documents.insert(pinned_count, document);
        context.notify();
        Ok(())
    }

    /// Returns the well as automation shows it: the documents in tab order, each with its own state.
    pub fn to_json(&self, app: &gpui::App) -> Value {
        let active = self.recent.first();
        json!({
            "documents": self.documents.iter().map(|document| json!({
                "path": document.entry.path().to_string_lossy(),
                "title": document.entry.title(app).as_ref(),
                "isDirty": document.entry.is_dirty(app),
                "isPinned": document.is_pinned,
                "isActive": active.is_some_and(|path| path == document.entry.path()),
                "state": document.entry.state(app),
            })).collect::<Vec<_>>(),
            "active": active.map(|path| path.to_string_lossy()),
        })
    }

    /// Makes the document at `path` the active one and asks the view to focus it.
    fn make_active(&mut self, path: PathBuf, context: &mut Context<'_, Self>) {
        self.recent.retain(|recent| *recent != path);
        self.recent.insert(0, path.clone());
        context.emit(DocumentWellEvent::Activated(path));
        context.notify();
    }

    /// Returns the tab index of the document at `path`.
    fn position(&self, path: &Path) -> Option<usize> {
        self.documents.iter().position(|document| document.entry.path() == path)
    }

    /// Returns the tab index of the document at `path`, or an error.
    fn require(&self, path: &Path) -> Result<usize, DocumentError> {
        self.position(path).ok_or_else(|| DocumentError::NotOpen { path: path.display().to_string() })
    }
}
