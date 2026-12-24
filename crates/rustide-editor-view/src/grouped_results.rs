//! The [`GroupedResults`] type: the places of an answer, made ready in the background for the Find Symbol Results window (GODEF-020).

use std::{collections::HashSet, sync::Arc};

use rustide_language::SymbolLocations;
use rustide_workspace::SolutionTree;

use crate::{
    symbol_results::grouped_entries,
    symbol_results_rows::{MISCELLANEOUS_PROJECT, SymbolResultEntry, SymbolResultGroup, SymbolResultsRows},
};

/// The places of a symbol, grouped by project and with the rows that show them while no group is collapsed: all that new results bring to the window.
#[derive(Debug)]
pub(crate) struct GroupedResults {
    /// The short name of the symbol.
    pub(crate) symbol: String,
    /// All places, in group order.
    pub(crate) entries: Arc<[SymbolResultEntry]>,
    /// All groups, in the order they show.
    pub(crate) groups: Arc<[SymbolResultGroup]>,
    /// The rows of all of them.
    pub(crate) rows: SymbolResultsRows,
}

impl GroupedResults {
    /// Groups the places of `found` by the projects of `tree`, or all under [`MISCELLANEOUS_PROJECT`] without an open solution. It looks at every file of the
    /// solution and at every place, so it is work for the background.
    pub(crate) fn new(found: &SymbolLocations, tree: Option<&SolutionTree>) -> Self {
        let index = tree.map(SolutionTree::project_index);
        let (entries, groups) = grouped_entries(&found.locations, |path| {
            let node_id = index.as_ref().and_then(|projects| projects.project_of(path));
            let project = tree.zip(node_id).and_then(|(solution, project_id)| solution.node(project_id));
            project.map_or_else(|| MISCELLANEOUS_PROJECT.to_owned(), |node| node.text().to_owned())
        });
        let (entries, groups): (Arc<[_]>, Arc<[_]>) = (Arc::from(entries), Arc::from(groups));
        let rows = SymbolResultsRows::new(Arc::clone(&entries), Arc::clone(&groups), &HashSet::new());
        Self { symbol: found.symbol.clone(), entries, groups, rows }
    }
}
