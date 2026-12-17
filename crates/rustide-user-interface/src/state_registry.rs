//! The [`StateRegistry`] type.

use std::{collections::BTreeMap, fmt, rc::Rc};

use gpui::{App, Global};

/// Reads the current value of a state, as JSON.
pub type StateReader = Rc<dyn Fn(&App) -> serde_json::Value>;

/// Every piece of state that features show to the user, readable by identifier, so that agents and tests can see
/// what a human sees (AGENTS.md rule 61). Built-in features and extensions register theirs the same way.
#[derive(Default)]
pub struct StateRegistry {
    /// The description and reader of each state, by identifier.
    states: BTreeMap<&'static str, (&'static str, StateReader)>,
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
        let registry = app.default_global::<Self>();
        if registry.states.contains_key(id) {
            return Err(id);
        }
        registry.states.insert(id, (description, reader));
        Ok(())
    }

    /// Returns the identifier and description of every registered state, sorted by identifier.
    pub fn states(app: &App) -> Vec<(&'static str, &'static str)> {
        app.try_global::<Self>().map_or_else(Vec::new, |registry| registry.states.iter().map(|(id, (description, _))| (*id, *description)).collect())
    }

    /// Returns the current value of the state `id`, or `None` when no such state is registered.
    pub fn read(app: &App, id: &str) -> Option<serde_json::Value> {
        let reader = app.try_global::<Self>().and_then(|registry| registry.states.get(id).map(|(_, reader)| Rc::clone(reader)))?;
        Some(reader(app))
    }
}

#[cfg(test)]
#[path = "../tests/unit/state_registry.rs"]
mod tests;
