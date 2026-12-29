//! The [`WatchLists`] type: what the windows Watch 1 to Watch 4 and the dialog Quick Watch hold, and which watch is being evaluated.

use gpui::{Entity, Subscription, Task};
use rustide_user_interface::{DockingService, EffectsRule, ExpressionNeed, ExpressionService};
use rustide_workspace::{RememberedWatches, SolutionStateFolder};

use crate::{
    node_numbers::{NodeId, NodeNumbers},
    variables_service::ShownFrame,
    watch::{Watch, WatchNeed},
    watch_holder::WatchHolder,
    watch_memory::WatchMemory,
    watch_number::{PerWatch, WatchNumber},
};

/// Where a watch is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct WatchPlace {
    /// The window, or the dialog.
    pub(crate) holder: WatchHolder,
    /// The watch.
    pub(crate) id: NodeId,
}

/// The watch that is being evaluated. There is one at a time (VARIABLES-120).
#[derive(Debug)]
pub(crate) struct RunningWatch {
    /// The number that the evaluation has.
    pub(crate) number: u64,
    /// The watch.
    pub(crate) place: WatchPlace,
    /// The moment for which it is evaluated.
    pub(crate) moment: u64,
    /// Whether it is evaluated whatever that does.
    pub(crate) rule: EffectsRule,
    /// Whether the watch is still the one that was asked with: it was neither changed nor removed meanwhile.
    pub(crate) is_wanted: bool,
    /// Whether it has taken so long that its row says so (VARIABLES-126).
    pub(crate) is_slow: bool,
    /// Waits until it has.
    pub(crate) _patience: Task<()>,
}

/// The state folder of the open solution, which keeps the watches.
#[derive(Debug)]
pub(crate) struct WatchedSolution {
    /// The folder.
    pub(crate) folder: SolutionStateFolder,
    /// Reads what was kept; `None` once that is done. Nothing is written before.
    pub(crate) reading: Option<Task<()>>,
    /// Whether what was added before that was handed over to be kept, so that it is not kept twice.
    pub(crate) is_handed_over: bool,
    /// Waits for the end of the load to say how many watches are left out; `None` when there is nothing to say (VARIABLES-139).
    pub(crate) telling: Option<Subscription>,
}

/// What the watches need of the rest of Rustide.
#[derive(Debug)]
pub(crate) struct WatchServices {
    /// What evaluates them.
    pub(crate) expressions: Entity<ExpressionService>,
    /// The tool windows, which know which of the four are in view.
    pub(crate) docking: Entity<DockingService>,
    /// What reads and writes what a solution keeps.
    pub(crate) memory: WatchMemory,
    /// The subscriptions to these and to the open solution.
    pub(crate) _subscriptions: [Subscription; 4],
}

/// The watches of the four windows and of the dialog.
#[derive(Debug, Default)]
pub(crate) struct WatchLists {
    /// The watches of each window and of the dialog, top down.
    pub(crate) lists: PerWatch<Vec<Watch>>,
    /// Whether the lists cannot be changed, because the program runs (VARIABLES-089).
    pub(crate) is_locked: bool,
    /// The numbers of the watches and of the members below them.
    pub(crate) numbers: NodeNumbers,
    /// How many watches there were so far.
    count: u32,
    /// The number of the present moment (VARIABLES-125).
    pub(crate) moment: u64,
    /// The newest call that was shown last.
    pub(crate) newest_call: Option<ShownFrame>,
    /// The watch that is being evaluated.
    pub(crate) running: Option<RunningWatch>,
    /// The watch whose evaluation has just changed the program. It stays bright.
    pub(crate) changer: Option<NodeId>,
    /// What is in view: the windows, and the dialog while it is open.
    pub(crate) in_view: PerWatch<bool>,
    /// The Watch that was used last.
    pub(crate) last_used: WatchNumber,
    /// Keeps the language service ready while one of the windows is in view.
    pub(crate) need: Option<ExpressionNeed>,
    /// The open solution, when things are remembered about it.
    pub(crate) solution: Option<WatchedSolution>,
    /// The rest of Rustide, once the windows are registered.
    pub(crate) services: Option<WatchServices>,
}

impl WatchLists {
    /// Creates a watch of `expression`, which has to be evaluated as `need` says. It is in no list yet.
    pub(crate) fn create(&mut self, expression: String, need: WatchNeed) -> Watch {
        // Each has a place of its own, so that the same expression twice is two watches.
        let id = self.numbers.number(None, "", self.count);
        self.count = self.count.saturating_add(1);
        Watch::new(id, expression, need)
    }

    /// Returns the watch at `place`.
    pub(crate) fn watch(&self, place: WatchPlace) -> Option<&Watch> {
        self.lists.of(place.holder).iter().find(|watch| watch.id == place.id)
    }

    /// Returns the watch at `place`, to change it.
    pub(crate) fn watch_mut(&mut self, place: WatchPlace) -> Option<&mut Watch> {
        self.lists.of_mut(place.holder).iter_mut().find(|watch| watch.id == place.id)
    }

    /// Returns every watch, to change it.
    pub(crate) fn all_mut(&mut self) -> impl Iterator<Item = &mut Watch> {
        self.lists.iter_mut().flatten()
    }

    /// Returns the watch that is evaluated next, with whether it is evaluated whatever that does: first those that the user asked for, then those of the
    /// windows in view (VARIABLES-126).
    pub(crate) fn next(&self) -> Option<(WatchPlace, EffectsRule)> {
        let find = |need: WatchNeed, holder: WatchHolder| {
            let watch = self.lists.of(holder).iter().find(|watch| watch.need == need)?;
            Some(WatchPlace { holder, id: watch.id })
        };
        let requested = WatchHolder::ALL.into_iter().find_map(|holder| find(WatchNeed::Run, holder));
        let in_view = || WatchHolder::ALL.into_iter().filter(|holder| *self.in_view.of(*holder)).find_map(|holder| find(WatchNeed::Look, holder));
        requested.map(|place| (place, EffectsRule::Run)).or_else(|| in_view().map(|place| (place, EffectsRule::Skip)))
    }

    /// Returns whether something of `holder` is evaluated or fetched, or will be in this pause.
    pub(crate) fn is_fetching(&self, holder: WatchHolder) -> bool {
        let is_in_view = *self.in_view.of(holder);
        let is_awaited = |watch: &Watch| watch.need == WatchNeed::Run || (watch.need == WatchNeed::Look && is_in_view) || watch.shown.is_fetching();
        self.running.as_ref().is_some_and(|running| running.place.holder == holder) || self.lists.of(holder).iter().any(is_awaited)
    }

    /// Returns the expressions as a solution keeps them.
    pub(crate) fn to_remember(&self) -> RememberedWatches {
        let expressions = |window: WatchNumber| self.lists.of(window).iter().map(|watch| watch.expression.clone()).collect();
        RememberedWatches { windows: WatchNumber::ALL.map(expressions) }
    }
}
