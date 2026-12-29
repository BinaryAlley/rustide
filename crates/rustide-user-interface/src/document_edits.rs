//! The [`DocumentEdits`] type.

use std::{fmt, path::Path, rc::Rc};

use gpui::{App, Global};
use rustide_commands::CommandOrigin;
use rustide_platform::PathMap;
use rustide_text::TextSnapshot;
use rustide_workspace::DocumentEdit;

use crate::CommandDispatcher;

/// Tells whoever lists places in files that a document was edited, so that the places stay at their text.
///
/// This is the one way in which places follow edits: those of the output (OUTPUT-052), of the Error List (ERRORLIST-033) and of Find in Files (FINDFILES-039).
/// Its contract:
///
/// - A feature that keeps places calls [`DocumentEdits::follow`] once. From then on it is told of every edit of every document, in their order, whether the
///   document is active or not.
/// - It is told while the document is being updated, so it must not read the document, and the edit waits for it, so it takes note of the edit and does the
///   work that grows with its places in the background.
/// - A document that is closed without saving takes the edits with it that were not saved. The feature is told of that, and of each time a document was saved.
///
/// Editors report their edits with [`NavigationService::report_edit`](crate::NavigationService::report_edit).
#[derive(Default)]
pub struct DocumentEdits {
    /// Who is told, in the order in which they asked.
    followers: Vec<DocumentEditsFollower>,
    /// How many edits each document had so far, however its path is spelled.
    edit_counts: PathMap<usize>,
    /// The documents that an agent has edited since they were saved last, however their paths are spelled.
    edited_by_agents: PathMap<()>,
    /// The open documents that an agent has edited, saved or not, with how many edits each had after the last of those.
    holding_text_of_agents: PathMap<usize>,
}

/// Something that happened to the text of a document.
#[derive(Debug, Clone, Copy)]
pub enum DocumentEditsEvent<'event> {
    /// The document at `path` was edited.
    Edited {
        /// The document.
        path: &'event Path,
        /// The edit.
        edit: &'event DocumentEdit,
        /// The text after the edit. Keeping a copy costs next to nothing.
        after: &'event TextSnapshot,
    },
    /// The document at `path` was saved.
    Saved {
        /// The document.
        path: &'event Path,
        /// How many edits, the last ones, are not in the file, because they were made while it was being written.
        unsaved_count: usize,
    },
    /// The document at `path` was closed without saving, so its edits since it was saved last are gone.
    Discarded {
        /// The document.
        path: &'event Path,
    },
}

/// Takes note of what happened to the text of a document.
pub type DocumentEditsFollower = Rc<dyn Fn(DocumentEditsEvent<'_>, &mut App)>;

impl Global for DocumentEdits {}

impl DocumentEdits {
    /// Tells `follower` of every edit from now on.
    pub fn follow(app: &mut App, follower: DocumentEditsFollower) {
        app.default_global::<Self>().followers.push(follower);
    }

    /// Returns how many edits the document at `path` had so far, for [`Self::report_saved`].
    pub(crate) fn edit_count(app: &App, path: &Path) -> usize {
        app.try_global::<Self>().and_then(|edits| edits.edit_counts.get(path)).copied().unwrap_or_default()
    }

    /// Returns whether an agent has edited the document at `path` since it was saved last, so that saving it writes the agent's text (MCPOPTIONS-061).
    pub(crate) fn has_text_of_agents(app: &App, path: &Path) -> bool {
        app.try_global::<Self>().is_some_and(|edits| edits.edited_by_agents.contains(path))
    }

    /// Returns whether an agent has edited the document at `path` since it was opened, so that saving it under a new name writes the agent's text, also when
    /// it is saved under the old one (MCPOPTIONS-061).
    pub(crate) fn holds_text_of_agents(app: &App, path: &Path) -> bool {
        app.try_global::<Self>().is_some_and(|edits| edits.holding_text_of_agents.contains(path))
    }

    /// Lets the text of agents in the document at `from` go with it, which is that of the file at `to` now. That file has the text as it was after the first
    /// `written_count` edits, and what an agent has put in since counts when the document is saved again (MCPOPTIONS-061).
    pub(crate) fn move_text_of_agents(app: &mut App, from: &Path, to: &Path, written_count: usize) {
        let edits = app.default_global::<Self>();
        edits.holding_text_of_agents.remove(to);
        let Some(last_edit) = edits.holding_text_of_agents.remove(from) else { return };
        let count = edits.edit_counts.get(to).copied().unwrap_or_default();
        edits.holding_text_of_agents.insert(to, count);
        if last_edit > written_count {
            edits.edited_by_agents.insert(to, ());
        }
    }

    /// Lets what is known of the edits of the document at `from` go with it, whose file was renamed to `to`.
    pub(crate) fn follow_rename(app: &mut App, from: &Path, to: &Path) {
        let edits = app.default_global::<Self>();
        move_value(&mut edits.edit_counts, from, to);
        move_value(&mut edits.edited_by_agents, from, to);
        move_value(&mut edits.holding_text_of_agents, from, to);
    }

    /// Forgets who has edited the document at `path`, which was closed.
    pub(crate) fn note_closed(app: &mut App, path: &Path) {
        app.default_global::<Self>().holding_text_of_agents.remove(path);
    }

    /// Tells everybody who follows the edits that the document at `path` was saved as it was after its first `saved_count` edits.
    pub(crate) fn report_saved(app: &mut App, path: &Path, saved_count: usize) {
        let unsaved_count = Self::edit_count(app, path).saturating_sub(saved_count);
        if unsaved_count == 0 {
            app.default_global::<Self>().edited_by_agents.remove(path);
        }
        Self::report(app, DocumentEditsEvent::Saved { path, unsaved_count });
    }

    /// Tells everybody who follows the edits that `edit` was made of the document at `path`, whose text is `after` now.
    pub(crate) fn report_edit(app: &mut App, path: &Path, edit: &DocumentEdit, after: &TextSnapshot) {
        let is_by_an_agent = matches!(CommandDispatcher::origin(app), CommandOrigin::Agent(_));
        let edits = app.default_global::<Self>();
        let count = edits.edit_counts.get(path).map_or(1, |count| count.saturating_add(1));
        edits.edit_counts.insert(path, count);
        if is_by_an_agent {
            edits.edited_by_agents.insert(path, ());
            edits.holding_text_of_agents.insert(path, count);
        }
        Self::report(app, DocumentEditsEvent::Edited { path, edit, after });
    }

    /// Tells everybody who follows the edits that the document at `path` was closed without saving.
    pub(crate) fn report_discarded(app: &mut App, path: &Path) {
        app.default_global::<Self>().edited_by_agents.remove(path);
        Self::report(app, DocumentEditsEvent::Discarded { path });
    }

    /// Tells everybody who follows the edits what happened.
    fn report(app: &mut App, event: DocumentEditsEvent<'_>) {
        let followers = app.try_global::<Self>().map_or_default(|edits| edits.followers.clone());
        for follower in followers {
            follower(event, app);
        }
    }
}

impl fmt::Debug for DocumentEdits {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("DocumentEdits").field("follower_count", &self.followers.len()).finish_non_exhaustive()
    }
}

/// Moves what `values` has for `from` to `to`, in place of what it has there.
fn move_value<Value>(values: &mut PathMap<Value>, from: &Path, to: &Path) {
    let moved = values.remove(from);
    values.remove(to);
    if let Some(value) = moved {
        values.insert(to, value);
    }
}
