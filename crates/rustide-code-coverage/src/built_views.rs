//! The [`BuiltTable`] and [`AgentViews`] types: what a background thread makes of the results for the window and for agents.

use std::{collections::HashSet, path::Path, sync::Arc};

use rustide_commands::CommandOrigin;
use rustide_platform::{PathDestination, PathMap};

use crate::{
    class_names::part_count,
    coverage_results::{AssemblyCoverage, CoverageResults},
    coverage_rows::{CoverageRows, FileMarks},
    coverage_service::RunCoverage,
    risk_hotspots::{HotspotChoices, HotspotRows},
    summary_rows::CoverageTotals,
    table_choices::TableChoices,
};

/// Says whether somebody may be told of a file, by its path and by where that leads.
pub(crate) type FileCheck<'check> = dyn Fn(&Path, &PathDestination) -> Result<(), String> + 'check;

/// The table of classes with what stands around it.
#[derive(Debug, Clone, Default)]
pub(crate) struct BuiltTable {
    /// The rows.
    pub(crate) rows: CoverageRows,
    /// The numbers of the whole run.
    pub(crate) totals: CoverageTotals,
    /// How many parts the longest namespace has, which is how many levels there are to group by.
    pub(crate) deepest: usize,
    /// The names of the assemblies with a class.
    pub(crate) assemblies: Arc<[String]>,
    /// Where each class is that is told of: the positions of its assembly in the results and of the class in that. So any part of the classes is found without
    /// going through those before it.
    pub(crate) places: Arc<[(usize, usize)]>,
}

impl BuiltTable {
    /// Returns the table for `results` as `choices` say, with what `files` says of the source files. This goes through all classes, so it belongs on a
    /// background thread.
    pub(crate) fn new(results: &CoverageResults, choices: &TableChoices, files: &FileMarks) -> Self {
        let told = |assembly: &&AssemblyCoverage| assembly.classes.iter().any(|class| files.may_tell(class));
        let assemblies: Vec<_> = results.assemblies().iter().filter(told).collect();
        let classes = assemblies.iter().flat_map(|assembly| &assembly.classes).filter(|class| files.may_tell(class));
        let places = results.assemblies().iter().enumerate().flat_map(|(assembly_index, assembly)| {
            let told_classes = assembly.classes.iter().enumerate().filter(|(_, class)| files.may_tell(class));
            told_classes.map(move |(class_index, _)| (assembly_index, class_index))
        });
        Self {
            rows: CoverageRows::new(results, choices, files),
            totals: CoverageTotals::new(results, files),
            deepest: classes.map(|class| part_count(class.namespace())).max().unwrap_or(0),
            assemblies: assemblies.iter().map(|assembly| assembly.name.clone()).collect(),
            places: places.collect(),
        }
    }
}

/// What the views of an agent are made of. They stay as long as this is the same.
#[derive(Debug, Clone)]
pub(crate) struct AgentSource {
    /// The run.
    pub(crate) run: Arc<RunCoverage>,
    /// What the user has chosen for the table.
    pub(crate) table: TableChoices,
    /// What the user has chosen for the hotspots.
    pub(crate) hotspots: HotspotChoices,
    /// The files that have changed since the run.
    pub(crate) changed: PathMap<()>,
    /// How many of them there are.
    pub(crate) changed_count: usize,
    /// Who is told. Each agent has folders of its own that it may use.
    pub(crate) origin: CommandOrigin,
}

/// The views without the classes in files whose text is closed to agents (COVERAGE-120).
#[derive(Debug, Clone)]
pub(crate) struct AgentViews {
    /// What they are made of.
    source: AgentSource,
    /// The numbers of the closed files.
    pub(crate) closed: Arc<HashSet<u32>>,
    /// The table.
    pub(crate) table: BuiltTable,
    /// The methods that are listed.
    pub(crate) hotspots: HotspotRows,
}

impl AgentViews {
    /// Returns the views made of `source` for an agent that may read the files that `check` lets pass, or `earlier` when nothing is different. This goes
    /// through all classes, so it belongs on a background thread.
    pub(crate) fn new(source: AgentSource, check: &FileCheck<'_>, earlier: Option<Self>) -> Self {
        let closed = closed_files(&source.run.results, check);
        if let Some(known) = earlier.filter(|known| known.is_of(&source) && *known.closed == closed) {
            return known;
        }
        let files = FileMarks { changed: source.changed.clone(), closed };
        let table = BuiltTable::new(&source.run.results, &source.table, &files);
        // An assembly of which the agent may not know was not chosen for it.
        let assembly = source.hotspots.assembly.clone().filter(|name| table.assemblies.contains(name));
        let hotspots = HotspotRows::new(&source.run.results, &HotspotChoices { assembly, ..source.hotspots.clone() }, &files);
        Self { source, closed: Arc::new(files.closed), table, hotspots }
    }

    /// Returns the views made of `source` for somebody who may read every file: `table` and `hotspots`, which are made already.
    pub(crate) fn whole(source: AgentSource, table: BuiltTable, hotspots: HotspotRows) -> Self {
        Self { source, closed: Arc::default(), table, hotspots }
    }

    /// Returns whether these are made of `source`.
    pub(crate) fn is_of(&self, source: &AgentSource) -> bool {
        Arc::ptr_eq(&self.source.run, &source.run)
            && self.source.origin == source.origin
            && self.source.changed_count == source.changed_count
            && self.source.table == source.table
            && self.source.hotspots == source.hotspots
    }
}

/// Returns the numbers of the files of `results` that `check` does not let pass.
fn closed_files(results: &CoverageResults, check: &FileCheck<'_>) -> HashSet<u32> {
    (0_u32..).zip(results.files()).filter(|(_, file)| check(&file.path, &file.destination).is_err()).map(|(number, _)| number).collect()
}

#[cfg(test)]
#[path = "../tests/unit/built_views.rs"]
mod tests;
