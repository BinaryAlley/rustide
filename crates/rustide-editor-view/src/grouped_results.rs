//! The [`GroupedResults`] type: the places of an answer, made ready in the background for the Find Symbol Results window (GODEF-020).

use std::sync::Arc;

use rustide_commands::ReadingNeeds;
use rustide_language::SymbolLocations;
use rustide_workspace::SolutionTree;

use crate::{
    symbol_result_arrangement::SymbolResultArrangement,
    symbol_results::grouped_entries,
    symbol_results_rows::{MISCELLANEOUS_PROJECT, SymbolResultEntry},
};

/// The places of a symbol, grouped by project: all that new results bring to the window.
#[derive(Debug)]
pub(crate) struct GroupedResults {
    /// The short name of the symbol.
    pub(crate) symbol: String,
    /// What an agent needs to read that name, which was taken from the file that the question was asked in (MCPOPTIONS-054).
    pub(crate) symbol_needs: ReadingNeeds,
    /// All places, in group order.
    pub(crate) entries: Arc<[SymbolResultEntry]>,
    /// Their order and their groups.
    pub(crate) arrangement: SymbolResultArrangement,
}

impl GroupedResults {
    /// Groups the places of `found` by the projects of `tree`, or all under [`MISCELLANEOUS_PROJECT`] without an open solution. Whoever reads the name of the
    /// symbol needs `symbol_needs`. It looks at every file of the solution and at every place, so it is work for the background.
    pub(crate) fn new(found: &SymbolLocations, symbol_needs: ReadingNeeds, tree: Option<&SolutionTree>) -> Self {
        let index = tree.map(SolutionTree::project_index);
        let (entries, groups) = grouped_entries(&found.locations, |path| {
            let node_id = index.as_ref().and_then(|projects| projects.project_of(path));
            let project = tree.zip(node_id).and_then(|(solution, project_id)| solution.node(project_id));
            project.map_or_else(|| MISCELLANEOUS_PROJECT.to_owned(), |node| node.text().to_owned())
        });
        let arrangement = SymbolResultArrangement::in_groups(&entries, groups);
        Self { symbol: found.symbol.clone(), symbol_needs, entries: Arc::from(entries), arrangement }
    }
}
