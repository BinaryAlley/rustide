//! The [`StateRegistry`] type.

use std::{collections::BTreeMap, fmt, rc::Rc};

use gpui::{App, Global, Task};
use serde_json::Value;

use crate::StatePart;

/// Reads the current value of a state, as JSON.
pub type StateReader = Rc<dyn Fn(&App) -> Value>;

/// Reads the current value of a long state, as JSON, with the given part of its list.
///
/// The value holds the items of that part, as many as there are, and next to them the number of items of the whole list, the start of the part as it was asked
/// for, and every other field in full (LONGSTATE-020). The work for it must not grow with the length of the list or the position of the part (LONGSTATE-030).
/// It makes its list with [`StatePart::read_items`], which keeps the answer small enough to send (LONGSTATE-012).
pub type LongStateReader = Rc<dyn Fn(&App, StatePart) -> Value>;

/// Does in the background what a state needs before an agent reads it, for the agent on whose behalf it is called. The task ends when that is done.
///
/// A state is read on the user interface thread, which never waits. A feature whose answer for agents depends on the disk, such as on where a link leads now,
/// looks there with this and keeps what it found for the reading that follows. Automation waits for the task before each reading by an agent. Nobody else
/// does, so a reader has to be on the safe side when nothing was prepared.
pub type StatePreparation = Rc<dyn Fn(&mut App) -> Task<()>>;

/// Every piece of state that features show to the user, readable by identifier, so that agents and tests can see
/// what a human sees (AGENTS.md rule 61). Built-in features and extensions register theirs the same way.
///
/// A state with a list that can grow with the solution is registered as long: its list is read in parts, so that no read keeps the user interface thread busy
/// or makes an answer that is too large to send.
#[derive(Default)]
pub struct StateRegistry {
    /// The states, by identifier.
    states: BTreeMap<&'static str, RegisteredState>,
}

/// A registered state.
struct RegisteredState {
    /// What the state shows, in a sentence.
    description: &'static str,
    /// What reads it.
    reader: RegisteredReader,
    /// What is done before an agent reads it, if something is.
    preparation: Option<StatePreparation>,
}

/// What reads a registered state.
#[derive(Clone)]
enum RegisteredReader {
    /// The state is always read whole.
    Whole(StateReader),
    /// The state is long and read in parts.
    Long(LongStateReader),
}

impl fmt::Debug for StateRegistry {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("StateRegistry").field("states", &self.states.keys().collect::<Vec<_>>()).finish()
    }
}

impl Global for StateRegistry {}

impl StateRegistry {
    /// Registers the state `id`, described by `description`, read by `reader`.
    ///
    /// # Errors
    ///
    /// Returns the identifier when a state with it is already registered.
    pub fn register(app: &mut App, id: &'static str, description: &'static str, reader: StateReader) -> Result<(), &'static str> {
        Self::insert(app, id, RegisteredState { description, reader: RegisteredReader::Whole(reader), preparation: None })
    }

    /// Registers the long state `id`, described by `description`, whose parts are read by `reader` (LONGSTATE-001).
    ///
    /// # Errors
    ///
    /// Returns the identifier when a state with it is already registered.
    pub fn register_long(app: &mut App, id: &'static str, description: &'static str, reader: LongStateReader) -> Result<(), &'static str> {
        Self::insert(app, id, RegisteredState { description, reader: RegisteredReader::Long(reader), preparation: None })
    }

    /// Lets `preparation` run before each reading of the state `id` by an agent. It replaces an earlier one, and does nothing when no such state is registered.
    pub fn set_preparation(app: &mut App, id: &str, preparation: StatePreparation) {
        if let Some(state) = app.default_global::<Self>().states.get_mut(id) {
            state.preparation = Some(preparation);
        }
    }

    /// Prepares the state `id` for the agent on whose behalf this happens. The task ends when it can be read, which is at once for a state that needs nothing.
    pub fn prepare(app: &mut App, id: &str) -> Task<()> {
        let preparation = app.try_global::<Self>().and_then(|registry| registry.states.get(id)?.preparation.clone());
        preparation.map_or_else(|| Task::ready(()), |prepare| prepare(app))
    }

    /// Returns the identifier and description of every registered state, sorted by identifier.
    pub fn states(app: &App) -> Vec<(&'static str, &'static str)> {
        app.try_global::<Self>().map_or_else(Vec::new, |registry| registry.states.iter().map(|(id, state)| (*id, state.description)).collect())
    }

    /// Returns whether the state `id` is registered as long.
    pub fn is_long(app: &App, id: &str) -> bool {
        matches!(Self::reader(app, id), Some(RegisteredReader::Long(_)))
    }

    /// Returns the current value of the state `id`, with the default part of its list when it is long, or `None` when no such state is registered.
    pub fn read(app: &App, id: &str) -> Option<Value> {
        Some(match Self::reader(app, id)? {
            RegisteredReader::Whole(reader) => reader(app),
            RegisteredReader::Long(reader) => reader(app, StatePart::default()),
        })
    }

    /// Returns the current value of the long state `id` with the part `part` of its list, or `None` when no long state is registered as `id`.
    pub fn read_part(app: &App, id: &str, part: StatePart) -> Option<Value> {
        match Self::reader(app, id)? {
            RegisteredReader::Whole(_) => None,
            RegisteredReader::Long(reader) => Some(reader(app, part)),
        }
    }

    /// Adds `state` as `id`, or returns the identifier when it is taken.
    fn insert(app: &mut App, id: &'static str, state: RegisteredState) -> Result<(), &'static str> {
        let registry = app.default_global::<Self>();
        if registry.states.contains_key(id) {
            return Err(id);
        }
        registry.states.insert(id, state);
        Ok(())
    }

    /// Returns what reads the state `id`, if it is registered.
    fn reader(app: &App, id: &str) -> Option<RegisteredReader> {
        app.try_global::<Self>().and_then(|registry| registry.states.get(id)).map(|state| state.reader.clone())
    }
}

#[cfg(test)]
#[path = "../tests/unit/state_registry.rs"]
mod tests;
