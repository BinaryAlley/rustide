//! The [`SearchHistory`] type.

use rustide_workspace::{NodeKey, SearchQuery};
use serde_json::{Value, json};

/// What the Solution Explorer showed, oldest first, with one of the places current: what Back, Forward and Home move through (SESEARCH-090 to SESEARCH-099).
///
/// It starts with the full tree and always has a current place. The history has no limit, and everything done with it costs the same however many places it
/// holds, except that places that are dropped are freed one by one.
#[derive(Debug)]
pub(crate) struct SearchHistory {
    /// The places, oldest first.
    places: Vec<SearchPlace>,
    /// The index of the current place.
    current: usize,
}

/// A place of the search history.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SearchPlace {
    /// The full tree. Nothing of it is remembered, because it is always shown as it is now (SESEARCH-097).
    FullTree,
    /// The results of a search.
    Search {
        /// What is searched for.
        query: SearchQuery,
        /// The node that was selected in the results last, if any was (SESEARCH-096).
        selected: Option<NodeKey>,
    },
}

/// Which way Back and Forward go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SearchHistoryDirection {
    /// To the place before the current one.
    Back,
    /// To the place after the current one.
    Forward,
}

impl SearchHistory {
    /// Creates the history of a solution that was just opened: the full tree is its only place (SESEARCH-090).
    pub(crate) fn new() -> Self {
        Self { places: vec![SearchPlace::FullTree], current: 0 }
    }

    /// Returns whether anything was searched for since the solution was opened, which brings the buttons (SETOOL-016).
    pub(crate) const fn has_searches(&self) -> bool {
        self.places.len() > 1
    }

    /// Returns whether the current place is a search.
    pub(crate) fn is_at_search(&self) -> bool {
        matches!(self.places.get(self.current), Some(SearchPlace::Search { .. }))
    }

    /// Returns the node that was selected last in the results of the current place, if it is a search.
    pub(crate) fn selected(&self) -> Option<&NodeKey> {
        match self.places.get(self.current)? {
            SearchPlace::FullTree => None,
            SearchPlace::Search { selected, .. } => selected.as_ref(),
        }
    }

    /// Returns the place that going in `direction` leads to, or `None` when there is none (SESEARCH-093).
    pub(crate) fn neighbor(&self, direction: SearchHistoryDirection) -> Option<&SearchPlace> {
        self.neighbor_index(direction).and_then(|index| self.places.get(index))
    }

    /// Records the start of a search for `query` (SESEARCH-091): it takes the place of the search it starts from, or follows the full tree it starts from. The
    /// places ahead are dropped.
    pub(crate) fn record_search(&mut self, query: SearchQuery) {
        if self.is_at_search() {
            self.places.truncate(self.current);
            self.current = self.current.saturating_sub(1);
        }
        self.push(SearchPlace::Search { query, selected: None });
    }

    /// Records that the full tree is shown in place of a search (SESEARCH-094). The places ahead are dropped. Nothing changes when it is shown already.
    pub(crate) fn record_home(&mut self) {
        if self.is_at_search() {
            self.push(SearchPlace::FullTree);
        }
    }

    /// Makes the place that `direction` leads to current and returns it, or returns `None` and changes nothing when there is none (SESEARCH-093).
    pub(crate) fn go(&mut self, direction: SearchHistoryDirection) -> Option<&SearchPlace> {
        self.current = self.neighbor_index(direction)?;
        self.places.get(self.current)
    }

    /// Remembers that the node whose key is `key` is selected in the results of the current place.
    pub(crate) fn remember_selected(&mut self, key: &NodeKey) {
        if let Some(SearchPlace::Search { selected, .. }) = self.places.get_mut(self.current)
            && selected.as_ref() != Some(key)
        {
            *selected = Some(key.clone());
        }
    }

    /// Adds `place` after the current one, in place of everything ahead, and makes it current.
    fn push(&mut self, place: SearchPlace) {
        self.places.truncate(self.current.saturating_add(1));
        self.current = self.places.len();
        self.places.push(place);
    }

    /// Returns the index of the place that `direction` leads to, if there is one.
    fn neighbor_index(&self, direction: SearchHistoryDirection) -> Option<usize> {
        match direction {
            SearchHistoryDirection::Back => self.current.checked_sub(1),
            SearchHistoryDirection::Forward => self.current.checked_add(1).filter(|index| *index < self.places.len()),
        }
    }
}

impl SearchPlace {
    /// Returns the place as state (SESEARCH-081).
    pub(crate) fn to_json(&self) -> Value {
        match self {
            Self::FullTree => json!({ "kind": "fullTree" }),
            Self::Search { query, .. } => json!({ "kind": "search", "text": query.text() }),
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/search_history.rs"]
mod tests;
