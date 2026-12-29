//! The [`DominatorRows`], [`DominatorNode`] and [`DominatorChange`] types.

use std::{collections::HashSet, iter, mem, sync::Arc};

use rustide_heap_snapshot::{AnalysisProgress, DominatorBranch, HeapSnapshotError, TypeNumber, TypeTotal};
use rustide_user_interface::RowExpansion;
use rustide_workspace::{DominatorGroups, HeapSet, KeptHeap, MemoryQueryError};

use crate::{
    dominator_chart::{DominatorChart, LEVEL_COUNT},
    numbers::{to_number, to_place},
    type_text::TypeText,
};

/// The row that stands for the whole set.
pub(crate) const WHOLE_SET: u32 = 0;

/// What the first row is called.
const ALL_OBJECTS: &str = "All objects";

/// The tree of the dominators of a set (MEMPROF-070), with the chart beside it. The rows below one are found when it is opened or drawn. A clone costs nothing
/// until one of both changes.
#[derive(Debug, Clone)]
pub(crate) struct DominatorRows {
    /// The heap.
    heap: KeptHeap,
    /// The set.
    set: HeapSet,
    /// What holds what, once it is worked out.
    groups: Option<DominatorGroups>,
    /// The rows that were found. The first one is the whole set.
    #[expect(clippy::rc_buffer, reason = "Rows are added to it, which a shared slice does not allow; until then the clones share it.")]
    nodes: Arc<Vec<DominatorNode>>,
    /// The row in the middle of the chart.
    middle: u32,
    /// The row whose path is shown alone.
    only_path: Option<u32>,
    /// The chart.
    chart: Arc<DominatorChart>,
    /// What is to be changed when the rows are worked out next.
    changes: Vec<DominatorChange>,
    /// The row that is to be selected then.
    wanted: Option<u32>,
}

/// A row of the tree.
#[derive(Debug, Clone)]
pub(crate) struct DominatorNode {
    /// The row above it.
    parent: Option<u32>,
    /// The objects that it puts together, or `None` for the whole set.
    branch: Option<Arc<DominatorBranch>>,
    /// The rows below it, the largest first, once they were looked up.
    children: Option<Arc<[u32]>>,
    /// Whether those are shown.
    is_open: bool,
}

/// A change of the tree for the background.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DominatorChange {
    /// Opens or closes a row.
    Toggle(u32),
    /// Opens the tree down to a row and selects it (MEMPROF-072).
    Reveal(u32),
    /// Selects the outermost row of a type (MEMPROF-066).
    RevealType(TypeNumber),
    /// Puts a row in the middle of the chart (MEMPROF-072).
    Middle(u32),
    /// Shows only the path to a row, or all rows again (MEMPROF-072).
    OnlyPath(Option<u32>),
}

impl DominatorRows {
    /// Creates the tree of `set` in `heap`, without a row.
    pub(crate) fn new(heap: KeptHeap, set: HeapSet) -> Self {
        Self { heap, set, groups: None, nodes: Arc::default(), middle: WHOLE_SET, only_path: None, chart: Arc::default(), changes: Vec::new(), wanted: None }
    }

    /// Returns the heap.
    pub(crate) const fn heap(&self) -> &KeptHeap {
        &self.heap
    }

    /// Returns the tree with the heap as it is now, `heap`.
    pub(crate) fn with_heap(&self, heap: KeptHeap) -> Self {
        Self { heap, ..self.clone() }
    }

    /// Returns what holds what, once it is worked out.
    pub(crate) const fn groups(&self) -> Option<&DominatorGroups> {
        self.groups.as_ref()
    }

    /// Returns the row `number`.
    fn node(&self, number: u32) -> Option<&DominatorNode> {
        self.nodes.get(to_place(number))
    }

    /// Returns whether there is a row `number`, shown or not.
    pub(crate) fn has_row(&self, number: u32) -> bool {
        self.node(number).is_some()
    }

    /// Returns the objects that the row `number` puts together, unless it is the whole set.
    pub(crate) fn branch(&self, number: u32) -> Option<&Arc<DominatorBranch>> {
        self.node(number)?.branch.as_ref()
    }

    /// Returns the row in the middle of the chart.
    pub(crate) const fn middle(&self) -> u32 {
        self.middle
    }

    /// Returns the row above the one in the middle.
    pub(crate) fn above_middle(&self) -> Option<u32> {
        self.node(self.middle)?.parent
    }

    /// Returns the row whose path is shown alone.
    pub(crate) const fn only_path(&self) -> Option<u32> {
        self.only_path
    }

    /// Returns the chart.
    pub(crate) fn chart(&self) -> &DominatorChart {
        &self.chart
    }

    /// Takes the row that is to be selected now.
    pub(crate) const fn take_wanted(&mut self) -> Option<u32> {
        self.wanted.take()
    }

    /// Makes `change` when the rows are worked out next.
    pub(crate) fn change(&mut self, change: DominatorChange) {
        self.changes.push(change);
    }

    /// Returns how many objects the row `number` stands for, and how large they are.
    pub(crate) fn total(&self, number: u32) -> TypeTotal {
        match self.node(number).map(|node| &node.branch) {
            Some(Some(branch)) => branch.total(),
            Some(None) => self.groups.as_ref().map_or_default(DominatorGroups::total),
            None => TypeTotal::default(),
        }
    }

    /// Returns the type in the row `number` with how many objects it puts together, or `None` for the whole set (MEMPROF-070).
    pub(crate) fn type_text(&self, number: u32) -> Option<TypeText> {
        let branch = self.branch(number)?;
        let text = TypeText::of(&self.heap, branch.kind());
        Some(if branch.member_count() == 1 { text } else { text.with_count(branch.member_count()) })
    }

    /// Returns what the row `number` is called.
    pub(crate) fn text(&self, number: u32) -> String {
        self.type_text(number).map_or_else(|| ALL_OBJECTS.to_owned(), |text| text.name)
    }

    /// Returns what the row `number` is, how large it is, which `write` writes, and what part that is of the middle, for the line below the chart.
    pub(crate) fn description(&self, number: u32, write: fn(u64) -> String) -> String {
        let (bytes, whole) = (self.total(number).bytes, self.total(self.middle).bytes);
        let thousandths = u128::from(bytes).saturating_mul(1_000).checked_div(u128::from(whole)).unwrap_or_default();
        let share = f64::from(u32::try_from(thousandths).unwrap_or(u32::MAX)) / 10.0;
        let name = self.type_text(number).map_or_else(|| ALL_OBJECTS.to_owned(), |text| text.full_name);
        format!("{name}: {} retained, {share:.1} %", write(bytes))
    }

    /// Returns whether anything is below the row `number`.
    pub(crate) fn has_rows_below(&self, number: u32) -> bool {
        self.node(number).is_some_and(|node| node.branch.as_ref().is_none_or(|branch| branch.has_branches()))
    }

    /// Returns how the row `number` is folded.
    pub(crate) fn expansion(&self, number: u32) -> RowExpansion {
        let is_open = match self.only_path {
            Some(last) => number != last,
            None => self.node(number).is_some_and(|node| node.is_open),
        };
        match (self.has_rows_below(number), is_open) {
            (false, _) => RowExpansion::None,
            (true, false) => RowExpansion::Collapsed,
            (true, true) => RowExpansion::Expanded,
        }
    }

    /// Returns the rows that are shown below the row `number` when it is open.
    pub(crate) fn children(&self, number: u32) -> Vec<u32> {
        let children = self.node(number).and_then(|node| node.children.as_deref()).unwrap_or_default();
        let Some(last) = self.only_path else { return children.to_vec() };
        let path: HashSet<u32> = self.path_to(last).collect();
        children.iter().copied().filter(|child| path.contains(child)).collect()
    }

    /// Returns the rows from the row `number` up to the first one.
    fn path_to(&self, number: u32) -> impl Iterator<Item = u32> {
        iter::successors(self.node(number).map(|_| number), |present| self.node(*present)?.parent)
    }

    /// Works out what holds what if that is not known yet, makes the changes, and draws the chart. This takes long.
    ///
    /// # Errors
    ///
    /// Returns a [`MemoryQueryError`] when the dominators are not known yet, `progress` was canceled, or there is too little memory.
    pub(crate) fn work_out(&mut self, progress: &AnalysisProgress) -> Result<(), MemoryQueryError> {
        if self.groups.is_none() {
            self.groups = Some(self.heap.dominator_groups(&self.set, progress)?);
        }
        if self.nodes.is_empty() && self.total_objects() > 0 {
            self.nodes = Arc::new(vec![DominatorNode { parent: None, branch: None, children: None, is_open: true }]);
            self.look_below(WHOLE_SET, progress)?;
        }
        for change in mem::take(&mut self.changes) {
            self.make(change, progress)?;
        }
        self.draw(progress)
    }

    /// Returns how many objects of the set anything holds.
    fn total_objects(&self) -> u64 {
        self.groups.as_ref().map_or(0, |groups| groups.total().object_count)
    }

    /// Makes `change`. A row that is not there changes nothing.
    fn make(&mut self, change: DominatorChange, progress: &AnalysisProgress) -> Result<(), MemoryQueryError> {
        match change {
            DominatorChange::Toggle(number) => {
                // The other rows come back, so that what is opened can be seen.
                let is_open = self.expansion(number) == RowExpansion::Expanded;
                self.only_path = None;
                self.look_below(number, progress)?;
                self.set_open(number, !is_open);
            }
            DominatorChange::Reveal(number) => self.reveal(number),
            DominatorChange::RevealType(kind) => {
                let rows = self.node(WHOLE_SET).and_then(|node| node.children.clone()).unwrap_or_default();
                if let Some(found) = rows.iter().find(|row| self.branch(**row).is_some_and(|branch| branch.kind() == kind)) {
                    self.reveal(*found);
                }
            }
            DominatorChange::Middle(number) if self.has_row(number) => self.middle = number,
            DominatorChange::Middle(_) => {}
            DominatorChange::OnlyPath(last) => {
                self.only_path = last.filter(|number| self.has_row(*number));
                match self.only_path {
                    Some(number) => self.wanted = Some(number),
                    None => {
                        if let Some(number) = self.wanted {
                            self.reveal(number);
                        }
                    }
                }
            }
        }
        Ok(())
    }

    /// Opens the tree down to the row `number`, which is selected then.
    fn reveal(&mut self, number: u32) {
        if !self.has_row(number) {
            return;
        }
        let above: Vec<u32> = self.path_to(number).skip(1).collect();
        for row in above {
            self.set_open(row, true);
        }
        (self.only_path, self.wanted) = (None, Some(number));
    }

    /// Opens or closes the row `number`.
    fn set_open(&mut self, number: u32, is_open: bool) {
        if let Some(node) = Arc::make_mut(&mut self.nodes).get_mut(to_place(number)) {
            node.is_open = is_open;
        }
    }

    /// Returns the rows below the row `number`, which are looked up the first time.
    fn look_below(&mut self, number: u32, progress: &AnalysisProgress) -> Result<Arc<[u32]>, MemoryQueryError> {
        let Some((node, groups)) = self.node(number).zip(self.groups.as_ref()) else { return Ok(Arc::default()) };
        if let Some(known) = &node.children {
            return Ok(Arc::clone(known));
        }
        let found = match &node.branch {
            Some(branch) if branch.has_branches() => groups.below(branch, progress)?,
            Some(_) => Vec::new(),
            None => groups.outermost(progress)?,
        };
        let nodes = Arc::make_mut(&mut self.nodes);
        let first = to_number(nodes.len());
        nodes.extend(found.into_iter().map(|branch| DominatorNode { parent: Some(number), branch: Some(Arc::new(branch)), children: None, is_open: false }));
        let children: Arc<[u32]> = (first..to_number(nodes.len())).collect();
        if let Some(opened) = nodes.get_mut(to_place(number)) {
            opened.children = Some(Arc::clone(&children));
        }
        Ok(children)
    }

    /// Draws the levels around the middle (MEMPROF-071).
    fn draw(&mut self, progress: &AnalysisProgress) -> Result<(), MemoryQueryError> {
        let whole = self.total(self.middle).bytes;
        let mut chart = DominatorChart::default();
        let mut level = vec![(None, self.middle)];
        for _ in 0..LEVEL_COUNT {
            let mut next = Vec::new();
            for (part, row) in level {
                if progress.is_canceled() {
                    return Err(HeapSnapshotError::Canceled.into());
                }
                let children = self.look_below(row, progress)?;
                let sizes: Vec<(u32, u64)> = children.iter().map(|child| (*child, self.total(*child).bytes)).collect();
                next.extend(chart.add_level(part, &sizes, whole).into_iter().filter_map(|added| Some((Some(added), added.row?))));
            }
            level = next;
        }
        self.chart = Arc::new(chart);
        Ok(())
    }
}
