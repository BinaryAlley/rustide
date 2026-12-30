//! The extension point for tabs that are no files and come back with their solution: [`ReturningTab`] and [`register_returning_tabs`].

use std::{
    collections::HashMap,
    fmt,
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui::{App, AppContext as _, Entity, Global, SharedString, Task};
use rustide_commands::Guarded;
use rustide_workspace::{RememberedTab, TabWords};

use crate::{
    DocumentEntry, DocumentWell, floating_document::FloatingDocumentPlace, main_document_well, returning_document::ReturningDocument, waiting_tab::WaitingTab,
};

/// A tab that is no file and comes back with its solution, as its feature knows it from its words alone (SOLSTATE-035).
///
/// # The contract
///
/// A feature tells a tab of its own in words with [`crate::DocumentView::words`]: names, ids, options and paths, and nothing that a file or a repository holds.
/// It registers with [`register_returning_tabs`] how it makes a [`ReturningTab`] of the words of that kind. That happens on the user interface thread for every
/// such tab as the solution opens, so it reads neither the disk nor another program. The words were written by this computer's Rustide, but perhaps by another
/// version, and what they name can be gone or changed: the feature checks them as it checks the arguments of a command, and returns `None` when they make no
/// sense.
///
/// The shell shows a tab with the title at once, in the place that it had. When it is shown for the first time, the shell runs [`Self::open`] on behalf of the
/// person. The feature reads what it needs in the background, and as the last step of the task it opens its view under [`Self::identifier`] as it always does,
/// with [`DocumentWell::open`] or [`DocumentWell::open_as_preview`]. The well then puts the view where the waiting tab is. It is no preview and does not take
/// the screen from a tab that the user has gone to meanwhile. When the words had a place, the view gets it with [`crate::DocumentView::put_place`].
///
/// The feature gets in return: when the task ends with a reason, the tab shows it, and `open` runs again when the tab is shown the next time. The task is
/// dropped when the tab closes, so it must not detach what opens the view. A tab that was never opened stays remembered by its words.
///
/// When what the feature finds has another identifier than the words told, as a file that was deleted since, it says so with [`keep_waiting_tab_as`] before it
/// opens the view, which then finds its place all the same.
#[derive(Clone)]
pub struct ReturningTab {
    /// What the well keeps the view as ([`crate::DocumentView::path`]).
    pub identifier: PathBuf,
    /// The title, as the view will have it ([`crate::DocumentView::title`]).
    pub title: SharedString,
    /// The title when it is kept from AI agents ([`crate::DocumentView::guarded_title`]).
    pub guarded_title: Option<Guarded<SharedString>>,
    /// What the tooltip of the tab says.
    pub tooltip: SharedString,
    /// The name of the icon in the list of open documents.
    pub icon_name: &'static str,
    /// Opens the view.
    pub open: TabOpener,
}

/// Opens the view of a tab that came back, and ends with why it cannot be opened, in a sentence.
pub type TabOpener = Rc<dyn Fn(&mut App) -> Task<Result<(), String>>>;

/// Makes a tab of its words, or returns `None` when they make no sense.
pub type TabRestorer = Rc<dyn Fn(&TabWords, &mut App) -> Option<ReturningTab>>;

/// What makes tabs of words, by the kind of the words.
#[derive(Default)]
struct TabRestorers(HashMap<&'static str, TabRestorer>);

impl Global for TabRestorers {}

impl fmt::Debug for ReturningTab {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("ReturningTab").field("identifier", &self.identifier).finish_non_exhaustive()
    }
}

/// Makes `restore` what brings back tabs whose words are of the kind `kind`, in place of an earlier one ([`ReturningTab`]).
pub fn register_returning_tabs(app: &mut App, kind: &'static str, restore: TabRestorer) {
    app.default_global::<TabRestorers>().0.insert(kind, restore);
}

/// Lets the tab that waits as `before` for its feature to open it be kept as `identifier` instead, unless something is open as that already ([`ReturningTab`]).
pub fn keep_waiting_tab_as(before: &Path, identifier: &Path, app: &mut App) {
    let Some(well) = main_document_well(app).filter(|well| well.read(app).find(identifier).is_none()) else { return };
    let Some(waiting) = well.read(app).find(before).and_then(DocumentEntry::waiting_tab) else { return };
    waiting.update(app, |tab, _| tab.keep_as(identifier.to_path_buf()));
    let renewed = DocumentEntry::new(&waiting, app);
    well.update(app, |documents, context| documents.replace(renewed, context));
}

/// Brings back the tab with `words` alone and shows it, as opening its solution does, for the tests of features. Returns whether there is one.
#[cfg(any(test, feature = "fixtures"))]
pub fn show_returning_tab(words: TabWords, app: &mut App) -> bool {
    let Some(well) = main_document_well(app) else { return false };
    let remembered = RememberedTab { words, index: 0, is_pinned: false, recency: 0, floating: None };
    let Some(entry) = bring_tab_back(remembered, &well, app).and_then(|tab| tab.entry) else { return false };
    well.update(app, |documents, context| documents.open(entry, context));
    true
}

/// Returns `remembered` as a document that comes back into `well`, or `None` when its feature is not there or makes nothing of its words.
pub(crate) fn bring_tab_back(remembered: RememberedTab, well: &Entity<DocumentWell>, app: &mut App) -> Option<ReturningDocument> {
    let RememberedTab { words, is_pinned, recency, floating, .. } = remembered;
    let floating = floating.as_ref().map(FloatingDocumentPlace::from_remembered);
    let restore = app.try_global::<TabRestorers>().and_then(|restorers| restorers.0.get(words.kind.as_str()).cloned());
    let Some(tab) = restore.and_then(|restore| restore(&words, app)) else {
        tracing::info!(kind = words.kind, "a tab that was open with the solution does not come back, because nothing makes a tab of its words");
        return None;
    };
    if let Some(open) = well.read(app).find(&tab.identifier) {
        return Some(ReturningDocument { path: open.path().to_path_buf(), is_pinned, recency, group: 0, floating, entry: None });
    }
    let path = tab.identifier.clone();
    let view = app.new(|context| WaitingTab::new(tab, words, context));
    Some(ReturningDocument { path, is_pinned, recency, group: 0, floating, entry: Some(DocumentEntry::new(&view, app)) })
}
