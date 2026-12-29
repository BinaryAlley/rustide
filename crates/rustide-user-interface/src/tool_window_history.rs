//! The [`ToolWindowHistory`] type.

use std::{collections::BTreeMap, fmt, rc::Rc};

use gpui::{App, Context, Entity, EntityId, Global, Subscription};
use rustide_commands::CommandOrigin;

use crate::{CommandDispatcher, TextHistory, ToolWindowId, ToolWindowInUse, UndoDirection};

/// Returns the history of a tool window.
type HistoryReader = Rc<dyn for<'a> Fn(&'a App) -> &'a TextHistory>;

/// Takes steps of a tool window's history.
type StepTaker = Rc<dyn Fn(UndoDirection, usize, &mut App)>;

/// Tells whoever is given whenever the history of a tool window has changed.
type HistoryObserver = Rc<dyn Fn(Rc<dyn Fn(&mut App)>, &mut App) -> Subscription>;

/// The history of the text that a user types in a tool window outside any text field, such as the last line of the Immediate window (UNDOREDO-010).
///
/// This is the history extension point of tool windows. Its contract:
///
/// - A tool window that is typed in is registered with it ([`crate::RegisteredToolWindow::with_history`]). While the user works in that tool window, Undo and
///   Redo act on this history, also when it is empty, and never on a document. A tool window without one leaves both commands to the active document.
/// - The feature keeps a [`TextHistory`], records each change of its text in it, and takes the steps it is asked for: the text and the selection are then what
///   the taken steps say.
/// - The entity that has the history notifies when that changes. The shell then reads it again and enables or disables the buttons and the rows of the menu.
/// - The history belongs to the user. An agent that undoes or redoes something while the user works there gets a refusal, whatever its permissions, and is told
///   of no step; with the path of a document its command acts on that document as always.
#[derive(Clone)]
pub struct ToolWindowHistory {
    /// The entity that has the history.
    owner: EntityId,
    /// Returns the history.
    reader: HistoryReader,
    /// Takes steps of it.
    taker: StepTaker,
    /// Follows it.
    observer: HistoryObserver,
}

impl fmt::Debug for ToolWindowHistory {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("ToolWindowHistory").field("owner", &self.owner).finish_non_exhaustive()
    }
}

/// The histories of the tool windows that registered one.
#[derive(Debug, Default)]
struct RegisteredHistories(BTreeMap<ToolWindowId, ToolWindowHistory>);

impl Global for RegisteredHistories {}

impl ToolWindowHistory {
    /// Creates the history that `read` returns of `owner`. `take` takes as many of its steps as it is told, or all when there are fewer.
    pub fn new<T: 'static>(owner: &Entity<T>, read: fn(&T) -> &TextHistory, take: fn(&mut T, UndoDirection, usize, &mut Context<'_, T>)) -> Self {
        let (read_from, taken_from, observed) = (owner.clone(), owner.clone(), owner.clone());
        Self {
            owner: owner.entity_id(),
            reader: Rc::new(move |app: &App| read(read_from.read(app))),
            taker: Rc::new(move |direction, count, app| taken_from.update(app, |this, context| take(this, direction, count, context))),
            observer: Rc::new(move |tell, app| app.observe(&observed, move |_, observer_app| tell(observer_app))),
        }
    }

    /// Returns the history of the tool window that the user works in, if it was registered with one.
    pub(crate) fn in_use(app: &App) -> Option<Self> {
        let id = ToolWindowInUse::current(app)?;
        app.try_global::<RegisteredHistories>()?.0.get(&id).cloned()
    }

    /// Makes `history` that of the tool window `id`.
    pub(crate) fn add_tool_window(app: &mut App, id: ToolWindowId, history: Self) {
        app.default_global::<RegisteredHistories>().0.insert(id, history);
    }

    /// Returns the id of the entity that has the history.
    pub(crate) const fn owner(&self) -> EntityId {
        self.owner
    }

    /// Returns the steps.
    pub(crate) fn read<'a>(&self, app: &'a App) -> &'a TextHistory {
        (self.reader)(app)
    }

    /// Checks whether whoever asks right now may take the steps and learn of them.
    ///
    /// # Errors
    ///
    /// Returns what an agent is told, which is the same whatever steps there are.
    pub(crate) fn check_steps(app: &App) -> Result<(), String> {
        match CommandDispatcher::origin(app) {
            CommandOrigin::Agent(_) => Err("Only the user can undo and redo what is typed in this tool window.".to_owned()),
            CommandOrigin::User | CommandOrigin::Rustide => Ok(()),
        }
    }

    /// Takes `count` steps in `direction`, or all when there are fewer.
    pub(crate) fn take_steps(&self, direction: UndoDirection, count: usize, app: &mut App) {
        (self.taker)(direction, count, app);
    }

    /// Calls `tell` whenever the history has changed, for as long as the subscription is kept.
    pub(crate) fn observe(&self, tell: Rc<dyn Fn(&mut App)>, app: &mut App) -> Subscription {
        (self.observer)(tell, app)
    }

    /// Returns whether `other` is the same history.
    pub(crate) fn is_same(&self, other: &Self) -> bool {
        self.owner == other.owner
    }
}
