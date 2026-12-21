//! The [`SolutionExplorerProvider`] type: the extension point through which features give the Solution Explorer status glyphs, changed files and Git
//! submenu rows (GITLINK-001, GITLINK-002, GITLINK-020 to GITLINK-025).

use std::{
    fmt,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
};

use gpui::{App, AppContext as _, Entity, Global, Subscription};
use rustide_commands::MenuItem;
use rustide_workspace::NodeKind;

use crate::{RegistrationError, TreeStatus};

/// The application's Solution Explorer providers.
struct MainSolutionExplorerProviders(Entity<SolutionExplorerProviders>);

impl Global for MainSolutionExplorerProviders {}

/// The node of the Solution Explorer whose context menu is asked for (GITLINK-025).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TreeMenuNode<'node> {
    /// What the node stands for.
    pub kind: NodeKind,
    /// The node's file or folder on disk, if it has one.
    pub path: Option<&'node Path>,
}

/// Answers the status of a file for the Solution Explorer, or `None` when it has none to show (GITLINK-020, GITLINK-022).
pub type FileStatusFn = Rc<dyn Fn(&Path, &App) -> Option<TreeStatus>>;

/// Answers the absolute paths of the files with changes for the Solution Explorer, or `None` while there is no state to show (GITLINK-024).
pub type ChangedFilesFn = Rc<dyn Fn(&App) -> Option<Arc<[PathBuf]>>>;

/// Answers the rows that a provider adds to the "Git" submenu of a node's context menu (GITLINK-025).
pub type ContextMenuRowsFn = Rc<dyn Fn(TreeMenuNode<'_>, &App) -> Vec<MenuItem>>;

/// Registers a callback that a provider calls when its answers may have changed.
pub type ObserveFn = Rc<dyn Fn(&mut App, Rc<dyn Fn(&mut App)>) -> Subscription>;

/// A feature's contribution to the Solution Explorer: the status of files, the files with changes that the pending changes filter shows, and the rows of the
/// "Git" submenu of the context menus (specs/git/connections-to-other-features.md).
///
/// This is the Solution Explorer's provider extension point. Its contract:
///
/// # What a provider gives
///
/// - An identifier, unique among the providers of the application, such as `git`.
/// - [`file_status`](Self::file_status): the status of the file, folder, project file or solution file at a path, or `None` when it has none to show, as while
///   the first state is still being read or when the path lies outside the repository. It is asked only for the visible rows of the tree, each time they are
///   drawn or read, so it answers from memory and does no work that grows with the solution. The path is compared with the provider's paths as the operating
///   system compares paths: where disks usually ignore case, another spelling names the same file (GITLINK-020).
/// - [`changed_files`](Self::changed_files): the absolute paths of the files that have changes, which the pending changes filter shows with the nodes above
///   them, as `None` while there is no state to show. A provider returns the same shared value while its state has not changed, so that the Solution Explorer
///   can tell that nothing changed. The files are compared with the tree's paths as the operating system compares paths, the same way as `file_status`.
/// - [`context_menu_rows`](Self::context_menu_rows): the rows that the provider adds to the "Git" submenu of the context menu of a node. Their commands carry
///   the node's path as their arguments; the Solution Explorer draws and runs them as every menu row. A row whose command is not implemented yet is drawn in
///   the not-implemented red by the command registry (NOTDONE-001). A provider without a usable repository returns no rows, so the submenu stays empty as
///   without a provider (GITBASE-004, GITLINK-001).
/// - [`observe`](Self::observe): registers a callback that is called each time the provider's answers may have changed. The provider usually observes its own
///   entity with `gpui`'s observe.
///
/// # What it gets in return
///
/// - The Solution Explorer draws each status in the status slot of its row, with its tooltip and keeping the slot of every other row, and puts the state in the
///   `status` field of the row in the state `solution-explorer.tree` (GITLINK-022, GITLINK-023). Files, folders, projects and the solution are asked by their
///   own path: a folder shows the padlock while it is known and unchanged, and a project and the solution show the state of their own file only, so a file
///   changed inside a project leaves the folders and the solution with the padlock (GITLINK-021). Nodes that have no path, such as solution folders and
///   dependencies, show none.
/// - The pending changes filter of the toolbar shows only the files with changes and the nodes above them, following the provider as it changes, and search
///   works inside it (GITLINK-024). Nodes that stay keep what the user expanded or collapsed as the provider changes (GITBASE-015).
/// - The rows of the "Git" submenu appear in the context menus of the kinds of node that have that submenu and in the Solution Explorer's state.
/// - Agents read all of it through the commands and states, as people see it (AGENTS.md rules 61 and 62).
///
/// # What a provider may rely on
///
/// - Every answer is asked on the user interface thread and must return at once: no disk, no process and no waiting. Work that takes long belongs in the
///   provider's own background work, before it notifies its observers.
/// - Providers may register in any order, before or after the Solution Explorer is created, and the order of `context_menu_rows` rows follows the registration
///   order. Only the first provider that answers a file's status is used.
/// - Without any provider, or while every provider has no state to show, the Solution Explorer shows no status glyphs, the pending changes filter shows no
///   files and the "Git" submenu stays empty and is drawn as not implemented (GITBASE-004, GITLINK-001).
#[derive(Clone)]
pub struct SolutionExplorerProvider {
    /// The identifier of the provider, unique among the providers, such as `git`.
    pub id: &'static str,
    /// Returns the status of the file at the given path, or `None` when it has none to show (GITLINK-020, GITLINK-022).
    pub file_status: FileStatusFn,
    /// Returns the absolute paths of the files with changes, or `None` while there is no state to show (GITLINK-024).
    pub changed_files: ChangedFilesFn,
    /// Returns the rows that the provider adds to the "Git" submenu of the context menu of `node` (GITLINK-025).
    pub context_menu_rows: ContextMenuRowsFn,
    /// Registers `callback` to be called each time the provider's answers may have changed, for as long as the returned subscription is kept.
    pub observe: ObserveFn,
}

impl fmt::Debug for SolutionExplorerProvider {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("SolutionExplorerProvider").field("id", &self.id).finish_non_exhaustive()
    }
}

/// The providers that features registered for the Solution Explorer.
///
/// A view of the Solution Explorer observes the service, which notifies when a provider registers or tells its observers that it changed. See
/// [`SolutionExplorerProvider`] for the contract of the extension point.
#[derive(Debug, Default)]
pub struct SolutionExplorerProviders {
    /// The providers, in the order they registered.
    providers: Vec<SolutionExplorerProvider>,
    /// The subscriptions that keep the providers observed.
    subscriptions: Vec<Subscription>,
}

impl SolutionExplorerProviders {
    /// Returns the service of `app`, which has none until it is needed.
    pub fn global(app: &mut App) -> Entity<Self> {
        if let Some(main) = app.try_global::<MainSolutionExplorerProviders>() {
            return main.0.clone();
        }
        let service = app.new(|_| Self::default());
        app.set_global(MainSolutionExplorerProviders(service.clone()));
        service
    }

    /// Returns the registered providers, in the order they registered.
    pub fn all(&self) -> &[SolutionExplorerProvider] {
        &self.providers
    }
}

/// Registers `provider`, whose rows, statuses and changed files the Solution Explorer then uses. See [`SolutionExplorerProvider`] for the contract of the
/// extension point.
///
/// # Errors
///
/// Returns [`RegistrationError::DuplicateProvider`] when a provider with the same identifier is registered already; nothing changes then.
pub fn register_solution_explorer_provider(app: &mut App, provider: SolutionExplorerProvider) -> Result<(), RegistrationError> {
    let service = SolutionExplorerProviders::global(app);
    if service.read(app).providers.iter().any(|registered| registered.id == provider.id) {
        return Err(RegistrationError::DuplicateProvider { id: provider.id });
    }
    let observing = service.downgrade();
    let notify = Rc::new(move |notified_app: &mut App| {
        if observing.update(notified_app, |_, context| context.notify()).is_err() {
            tracing::debug!("a Solution Explorer provider changed after the service was gone");
        }
    });
    let subscription = (provider.observe)(app, notify);
    service.update(app, |this, context| {
        this.providers.push(provider);
        this.subscriptions.push(subscription);
        context.notify();
    });
    Ok(())
}
