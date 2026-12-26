//! The [`SaveService`] type: what Save Selected Items and Save All apply to right now (specs/shell/file-commands.md).

use std::{collections::BTreeMap, fmt, path::PathBuf, rc::Rc};

use gpui::{App, AppContext as _, Context, Entity, Global, SharedString, Subscription};
use rustide_commands::CommandOrigin;

use crate::{
    CommandDispatcher, DocumentEntry, DocumentWell, RegisteredToolWindow, SavableCheck, SelectedItems, ToolWindowId, ToolWindowSaving,
    changed_files::changed_files, tool_window_in_use::ToolWindowInUse,
};

/// The main window's save service, which registering a tool window finds.
struct MainSaving(Entity<SaveService>);

impl Global for MainSaving {}

/// What the save commands apply to: the selection of the tool window in use when its items can be saved, otherwise the
/// active document (FILECMD-020).
///
/// Its observers are told when the label or the enablement of Save Selected Items changes, not on every edit, so that the main
/// window draws its toolbar again exactly then (FILECMD-037).
#[derive(Debug)]
pub(crate) struct SaveService {
    /// The open documents.
    documents: Entity<DocumentWell>,
    /// The tool windows whose selected items can be saved, by identifier.
    tool_windows: BTreeMap<ToolWindowId, SavingToolWindow>,
    /// How many saves agents have started.
    agent_saves: u64,
    /// What the observers were last told.
    shown: ShownSaving,
    /// Follow the documents and the tool window in use.
    _subscriptions: Vec<Subscription>,
}

impl SaveService {
    /// The label of Save Selected Items while it names no item (FILECMD-025).
    pub(crate) const LABEL: &str = "Save Selected Items";

    /// Returns the main window's save service, or `None` before the shell's commands are registered.
    pub(crate) fn global(app: &App) -> Option<Entity<Self>> {
        app.try_global::<MainSaving>().map(|main| main.0.clone())
    }

    /// Creates the service over `documents`, and makes it the one tool windows register with.
    pub(crate) fn create(app: &mut App, documents: &Entity<DocumentWell>) -> Entity<Self> {
        let service = app.new(|context: &mut Context<'_, Self>| {
            let subscriptions =
                vec![context.observe(documents, |this, _, context| this.refresh(context)), context.observe_global::<ToolWindowInUse>(Self::refresh)];
            let mut created = Self {
                documents: documents.clone(),
                tool_windows: BTreeMap::new(),
                agent_saves: 0,
                shown: ShownSaving::default(),
                _subscriptions: subscriptions,
            };
            created.shown = created.current(context);
            created
        });
        app.set_global(MainSaving(service.clone()));
        service
    }

    /// Makes Save Selected Items apply to the selection of the tool window `id` while it is in use, when `registered` says
    /// how that is saved.
    pub(crate) fn add_tool_window(app: &mut App, id: ToolWindowId, registered: &RegisteredToolWindow) {
        let (Some(service), Some(saving)) = (Self::global(app), registered.saving.clone()) else { return };
        let observing = service.downgrade();
        let selection_changed = Rc::new(move |changed_app: &mut App| {
            if observing.update(changed_app, Self::refresh).is_err() {
                tracing::debug!("a tool window's selection changed after the save service was gone");
            }
        });
        let subscription = registered.entry.observe(app, selection_changed);
        let added = SavingToolWindow { saving, savable_check: registered.savable_check.clone(), _subscription: subscription };
        service.update(app, |this, _| this.tool_windows.insert(id, added));
    }

    /// Returns the label of Save Selected Items: "Save " and the name of the one item it applies to, or the label that
    /// names none (FILECMD-025).
    pub(crate) fn label(&self, app: &App) -> SharedString {
        let name = match self.tool_window_in_use(app) {
            None => self.documents.read(app).active().map(|entry| entry.title(app)),
            Some(tool_window) if tool_window.savable_check.as_ref().is_some_and(|can_be_saved| !can_be_saved(app)) => None,
            Some(tool_window) => match (tool_window.saving.selected_items)(app) {
                SelectedItems::One { name } => Some(name),
                SelectedItems::Nothing | SelectedItems::Several => None,
            },
        };
        name.map_or_else(|| Self::LABEL.into(), |name| format!("Save {name}").into())
    }

    /// Returns whether Save Selected Items is enabled (FILECMD-023): there is an active document, changed or not, or the
    /// selection of the tool window in use stands for a changed one.
    pub(crate) fn can_save(&self, app: &App) -> bool {
        let well = self.documents.read(app);
        self.tool_window_in_use(app).map_or_else(
            || well.active().is_some(),
            |tool_window| well.documents().into_iter().any(|entry| entry.is_dirty(app) && (tool_window.saving.saves_file)(entry.path(), app)),
        )
    }

    /// Returns the documents Save Selected Items writes: the changed ones among those it applies to (FILECMD-021,
    /// FILECMD-022, FILECMD-024).
    pub(crate) fn documents_to_save(&self, app: &App) -> Vec<DocumentEntry> {
        match self.tool_window_in_use(app) {
            None => self.documents.read(app).active().map(|entry| entry.changed_by_commands(app)).filter(|entry| entry.is_dirty(app)).into_iter().collect(),
            Some(tool_window) => {
                changed_documents(&self.documents, app).into_iter().filter(|entry| (tool_window.saving.saves_file)(entry.path(), app)).collect()
            }
        }
    }

    /// Returns the paths of the changed files of other features that Save Selected Items covers (BUILDCONFIG-052): those that the saving of the tool window
    /// in use says its selected items stand for. With no savable tool window in use the active document is saved, which covers none of them.
    pub(crate) fn selected_changed_file_paths(&self, app: &App) -> Vec<PathBuf> {
        match self.tool_window_in_use(app) {
            Some(tool_window) => changed_files(app).into_iter().filter(|path| (tool_window.saving.saves_file)(path, app)).collect(),
            None => Vec::new(),
        }
    }

    /// Returns the number of the save that a command starts now when an agent runs it and `has_work` says that something is written: saving goes on after the
    /// command has returned, and an agent is told so (FILECMD-045). `None` for people, and when nothing has to be saved.
    pub(crate) fn number_for_agent(service: &Entity<Self>, has_work: bool, app: &mut App) -> Option<u64> {
        if !has_work || !matches!(CommandDispatcher::origin(app), CommandOrigin::Agent(_)) {
            return None;
        }
        service.update(app, |this, _| {
            this.agent_saves = this.agent_saves.saturating_add(1);
            Some(this.agent_saves)
        })
    }

    /// Returns the tool window in use when its selected items can be saved.
    fn tool_window_in_use(&self, app: &App) -> Option<&SavingToolWindow> {
        ToolWindowInUse::current(app).and_then(|id| self.tool_windows.get(&id))
    }

    /// Returns what the toolbar shows of the save commands now.
    fn current(&self, app: &App) -> ShownSaving {
        ShownSaving { label: self.label(app), can_save: self.can_save(app) }
    }

    /// Tells the observers when what the toolbar shows of the save commands changed.
    fn refresh(&mut self, context: &mut Context<'_, Self>) {
        let current = self.current(context);
        if current != self.shown {
            self.shown = current;
            context.notify();
        }
    }
}

/// A tool window whose selected items can be saved.
struct SavingToolWindow {
    /// What is selected in it, and the files that stands for.
    saving: ToolWindowSaving,
    /// Whether what is selected could ever be saved; `None` when every item could.
    savable_check: Option<SavableCheck>,
    /// Follows its selection.
    _subscription: Subscription,
}

impl fmt::Debug for SavingToolWindow {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("SavingToolWindow").field("saving", &self.saving).finish_non_exhaustive()
    }
}

/// What the toolbar shows of the save commands.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct ShownSaving {
    /// The label of Save Selected Items.
    label: SharedString,
    /// Whether Save Selected Items is enabled.
    can_save: bool,
}

/// Returns the ones of `documents` with unsaved changes, which are those that Save All writes (FILECMD-030).
pub(crate) fn changed_documents(documents: &Entity<DocumentWell>, app: &App) -> Vec<DocumentEntry> {
    documents.read(app).documents().into_iter().filter(|entry| entry.is_dirty(app)).cloned().collect()
}

#[cfg(test)]
#[path = "../tests/unit/save_service.rs"]
mod tests;
