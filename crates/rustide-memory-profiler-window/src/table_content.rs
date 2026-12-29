//! The [`TableContent`] type with what each kind of table is about, and how its rows are worked out.

use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    sync::Arc,
};

use rustide_heap_snapshot::{
    AnalysisProgress, GenerationFill, HeapGeneration, HeapSnapshotError, ObjectComparison, ObjectNumber, RetentionGroup, RootPaths, TypeComparison, TypeNumber,
    TypeTotal, room_for,
};
use rustide_user_interface::{ColumnSorting, RowExpansion, SortDirection};
use rustide_workspace::{HeapSet, KeptHeap, MemoryQueryError, ObjectListColumn, ProfiledProgram, SetFigures, SimilarRetention};

use crate::{
    dominator_rows::{DominatorChange, DominatorRows, WHOLE_SET},
    numbers::{to_number, to_place},
    ordered_keys::OrderedKeys,
    reference_tree::{NodeKind, ReferenceTree, TreeSource},
    row_filter::RowFilter,
    row_order::{RowOrder, TreeOrder},
    shown_object::field_names,
    table_kind::{TableColumn, TableKind},
    table_rows::{RowKey, TableRows, in_direction},
    type_groups::{TypeGrouping, TypeGroups},
    type_text::TypeText,
};

/// What a table is about, of which its rows show a part in an order. A clone is cheap.
#[derive(Debug, Clone)]
pub(crate) enum TableContent {
    /// The running programs by the numbers of their processes.
    Programs(Arc<BTreeMap<u32, ProfiledProgram>>),
    /// The types of a set.
    Types(TypeList),
    /// The objects of a set.
    Objects(KeptHeap, HeapSet),
    /// How the types have changed from the first of two snapshots to the second.
    Comparison {
        /// The older snapshot.
        before: KeptHeap,
        /// The newer one.
        after: KeptHeap,
        /// The types.
        types: Arc<[TypeComparison]>,
        /// Which objects are in both, when they were followed (MEMPROF-043).
        objects: Option<Arc<ObjectComparison>>,
    },
    /// The parts of the heap with the objects of a set.
    Generations(GenerationList),
    /// The objects around one, with the rows that are to be opened or closed.
    References(ReferenceTree, Vec<u32>),
    /// One path from an object to a root.
    Path(PathSteps),
    /// What each object of a set holds alone.
    Dominators(DominatorRows),
    /// The objects of a set by how they are held.
    Similar(SimilarList),
}

/// The groups of the objects of a set that are held in the same way (MEMPROF-075).
#[derive(Debug, Clone)]
pub(crate) struct SimilarList {
    /// The heap.
    pub(crate) heap: KeptHeap,
    /// The set.
    pub(crate) set: HeapSet,
    /// The groups, once they are worked out.
    pub(crate) retention: Option<SimilarRetention>,
}

/// The types of a set.
#[derive(Debug, Clone)]
pub(crate) struct TypeList {
    /// The heap.
    pub(crate) heap: KeptHeap,
    /// The set.
    pub(crate) set: HeapSet,
    /// How many objects of each type it has, once that is worked out.
    pub(crate) figures: Option<SetFigures>,
    /// How the types are grouped.
    pub(crate) grouping: TypeGrouping,
    /// The groups, once they are worked out.
    pub(crate) groups: Option<Arc<TypeGroups>>,
    /// The groups whose rows are shown, by their full names, which stay when the groups are worked out anew.
    pub(crate) opened: Arc<BTreeSet<String>>,
}

/// The parts of the heap with the objects of a set (MEMPROF-077).
#[derive(Debug, Clone)]
pub(crate) struct GenerationList {
    /// The heap.
    pub(crate) heap: KeptHeap,
    /// The set.
    pub(crate) set: HeapSet,
    /// How full each part is and the objects of the set in it, by [`HeapGeneration::place`], once that is worked out.
    pub(crate) rows: Option<Arc<[GenerationRow]>>,
}

/// A part of the heap.
#[derive(Debug, Clone)]
pub(crate) struct GenerationRow {
    /// The part.
    pub(crate) generation: HeapGeneration,
    /// How full it is, if the runtime told where it is.
    pub(crate) fill: Option<GenerationFill>,
    /// The objects of the set in it.
    pub(crate) total: TypeTotal,
}

/// One of the shortest paths from an object to the objects that roots hold (MEMPROF-083).
#[derive(Debug, Clone)]
pub(crate) struct PathSteps {
    /// The heap.
    pub(crate) heap: KeptHeap,
    /// The object.
    pub(crate) object: ObjectNumber,
    /// All of the paths, once they are found.
    pub(crate) paths: Option<Arc<RootPaths>>,
    /// Which of them is shown.
    pub(crate) place: usize,
    /// The objects on that one.
    pub(crate) steps: Arc<[ObjectNumber]>,
    /// For each of them the name of the field through which it refers to the one before, in a snapshot with contents.
    pub(crate) fields: Arc<[Option<String>]>,
}

impl TypeList {
    /// Creates the list of the types of `set` in `heap`.
    pub(crate) fn new(heap: KeptHeap, set: HeapSet) -> Self {
        Self { heap, set, figures: None, grouping: TypeGrouping::default(), groups: None, opened: Arc::default() }
    }
}

impl SimilarList {
    /// Returns the groups, or none before they are worked out.
    pub(crate) fn groups(&self) -> &[RetentionGroup] {
        self.retention.as_ref().map_or(&[], SimilarRetention::groups)
    }

    /// Returns how the type of the group with the number `number` is written.
    pub(crate) fn type_text(&self, number: u32) -> TypeText {
        TypeText::of(&self.heap, self.groups().get(to_place(number)).map_or(TypeNumber::new(u32::MAX), |group| group.kind))
    }
}

impl PathSteps {
    /// Returns how many paths there are, once they are found.
    pub(crate) fn path_count(&self) -> Option<usize> {
        self.paths.as_ref().map(|paths| paths.path_count())
    }
}

impl TableContent {
    /// Returns what the rows are.
    pub(crate) const fn kind(&self) -> TableKind {
        match self {
            Self::Programs(_) => TableKind::Programs,
            Self::Types(_) => TableKind::Types,
            Self::Objects(..) => TableKind::Objects,
            Self::Comparison { objects: Some(_), .. } => TableKind::ComparedObjects,
            Self::Comparison { objects: None, .. } => TableKind::Comparison,
            Self::Generations(_) => TableKind::Generations,
            Self::References(tree, _) => match tree.source() {
                TreeSource::RefersTo => TableKind::RefersTo,
                TreeSource::ReferredToBy => TableKind::ReferredToBy,
                TreeSource::MergedPaths => TableKind::MergedPaths,
            },
            Self::Path(_) => TableKind::PathSteps,
            Self::Dominators(_) => TableKind::Dominators,
            Self::Similar(_) => TableKind::Similar,
        }
    }

    /// Returns the key of the row with `number` in a table that is no tree.
    pub(crate) const fn key(&self, number: u32) -> RowKey {
        match self {
            Self::Programs(_) => RowKey::Program(number),
            Self::Types(_) => RowKey::Type(number),
            Self::Objects(..) => RowKey::Object(number),
            Self::Comparison { .. } => RowKey::Compared(number),
            Self::Generations(_) => RowKey::Generation(number),
            Self::References(..) | Self::Dominators(_) => RowKey::Node(number),
            Self::Path(_) => RowKey::Step(number),
            Self::Similar(_) => RowKey::Similar(number),
        }
    }

    /// Returns the heap of a table that is about one.
    pub(crate) const fn heap(&self) -> Option<&KeptHeap> {
        match self {
            Self::Programs(_) | Self::Comparison { .. } => None,
            Self::Types(list) => Some(&list.heap),
            Self::Objects(heap, _) => Some(heap),
            Self::Generations(list) => Some(&list.heap),
            Self::References(tree, _) => Some(tree.heap()),
            Self::Path(steps) => Some(&steps.heap),
            Self::Dominators(rows) => Some(rows.heap()),
            Self::Similar(list) => Some(&list.heap),
        }
    }

    /// Returns the content with the heap as it is now, `heap`, when that knows more than the one before did, or `None` when the rows stay as they are.
    pub(crate) fn with_heap(&self, heap: &KeptHeap) -> Option<Self> {
        let old = self.heap()?;
        let has_links = heap.has_links() && !old.has_links();
        let has_sizes = heap.type_retained_sizes().is_some() && old.type_retained_sizes().is_none();
        if !has_links && !has_sizes {
            return None;
        }
        Some(match self {
            Self::Programs(_) | Self::Comparison { .. } => return None,
            Self::Types(list) => Self::Types(TypeList { heap: heap.clone(), figures: None, groups: None, ..list.clone() }),
            Self::Objects(_, set) => Self::Objects(heap.clone(), set.clone()),
            Self::Generations(list) => Self::Generations(GenerationList { heap: heap.clone(), ..list.clone() }),
            Self::References(tree, toggled) => Self::References(tree.with_heap(heap.clone()), toggled.clone()),
            Self::Path(steps) => Self::Path(PathSteps { heap: heap.clone(), ..steps.clone() }),
            Self::Dominators(rows) => Self::Dominators(rows.with_heap(heap.clone())),
            Self::Similar(list) => Self::Similar(SimilarList { heap: heap.clone(), ..list.clone() }),
        })
    }

    /// Opens or closes the row `key` when the rows are worked out next.
    ///
    /// # Errors
    ///
    /// Returns that the row has none below it.
    pub(crate) fn toggle(&mut self, key: RowKey) -> Result<(), String> {
        match (self, key) {
            (Self::Types(list), RowKey::Group(number)) => {
                let name = list.groups.as_ref().and_then(|groups| groups.group(number)).map(|group| group.full_name.clone());
                let name = name.ok_or("There is no such group.")?;
                let opened = Arc::make_mut(&mut list.opened);
                if !opened.remove(&name) {
                    opened.insert(name);
                }
                Ok(())
            }
            (Self::References(tree, toggled), RowKey::Node(number)) if tree.expansion(number) != RowExpansion::None => {
                toggled.push(number);
                Ok(())
            }
            (Self::Dominators(rows), RowKey::Node(number)) if rows.expansion(number) != RowExpansion::None => {
                rows.change(DominatorChange::Toggle(number));
                Ok(())
            }
            _ => Err("The row has no rows below it.".to_owned()),
        }
    }

    /// Returns the rows that `filter` lets through in the order `sorting`. This takes long, so it runs in the background (MEMPROF-130).
    ///
    /// # Errors
    ///
    /// Returns a [`MemoryQueryError`] when `progress` was canceled, there is too little memory, or the snapshot does not know yet what the rows need.
    pub(crate) fn arrange(mut self, mut filter: RowFilter, sorting: ColumnSorting, progress: &AnalysisProgress) -> Result<TableRows, MemoryQueryError> {
        self.prepare(progress)?;
        filter.prepare();
        if filter.texts.problem().is_some() {
            return Ok(TableRows::new(self, filter, RowOrder::default()));
        }
        let sorting = (self.kind().column(sorting.column).unwrap_or(TableColumn::Name), sorting.direction);
        let flat = |numbers| RowOrder::Flat(OrderedKeys::new(numbers));
        let order = match &self {
            Self::Objects(heap, set) => flat(arranged_objects((heap, set), sorting, &filter, progress)?),
            Self::Programs(programs) => flat(self.arranged(programs.keys().copied(), sorting, &filter, progress)?),
            Self::Types(list) => self.arranged_types(list, sorting, &filter, progress)?,
            Self::Comparison { types, .. } => flat(self.arranged(0..to_number(types.len()), sorting, &filter, progress)?),
            Self::Generations(list) => {
                let rows = list.rows.as_deref().unwrap_or_default().iter().zip(0_u32..);
                let is_listed = |row: &GenerationRow| row.generation != HeapGeneration::Other || row.total.object_count > 0;
                flat(rows.filter(|(row, _)| is_listed(row)).map(|(_, number)| number).collect())
            }
            Self::References(tree, _) => self.arranged_tree(tree, sorting, &filter),
            Self::Dominators(rows) => self.arranged_dominators(rows, sorting, &filter),
            Self::Similar(list) => flat(self.arranged(0..to_number(list.groups().len()), sorting, &filter, progress)?),
            Self::Path(steps) => {
                // The root stands in a row of its own behind the last object.
                let count = if steps.steps.is_empty() { 0 } else { to_number(steps.steps.len()).saturating_add(1) };
                flat((0..count).collect())
            }
        };
        if progress.is_canceled() { Err(HeapSnapshotError::Canceled.into()) } else { Ok(TableRows::new(self, filter, order)) }
    }

    /// Works out what the rows need that is not known yet.
    ///
    /// # Errors
    ///
    /// Returns what [`Self::arrange`] does.
    fn prepare(&mut self, progress: &AnalysisProgress) -> Result<(), MemoryQueryError> {
        match self {
            Self::Programs(_) | Self::Objects(..) | Self::Comparison { .. } => {}
            Self::Types(list) => {
                if list.figures.is_none() {
                    list.figures = Some(list.heap.figures_of(&list.set, progress)?);
                }
                if let (TypeGrouping::Namespace, None, Some(figures)) = (list.grouping, &list.groups, &list.figures) {
                    list.groups = Some(Arc::new(TypeGroups::work_out(&list.heap, &list.set, figures, progress)?));
                }
            }
            Self::Generations(list) => {
                if list.rows.is_none() {
                    let mut fills = list.heap.fill(progress)?;
                    let totals = list.heap.generation_totals(&list.set, progress)?;
                    let rows = HeapGeneration::ALL.into_iter().zip(totals).map(|(generation, total)| {
                        let place = fills.iter().position(|fill| fill.generation == generation);
                        GenerationRow { generation, fill: place.map(|found| fills.swap_remove(found)), total }
                    });
                    list.rows = Some(rows.collect());
                }
            }
            Self::References(tree, toggled) => {
                tree.work_out(toggled, progress)?;
                toggled.clear();
            }
            Self::Dominators(rows) => rows.work_out(progress)?,
            Self::Similar(list) => {
                if list.retention.is_none() {
                    list.retention = Some(list.heap.similar_retention(&list.set, progress)?);
                }
            }
            Self::Path(steps) => {
                let paths = match &steps.paths {
                    Some(known) => Arc::clone(known),
                    None => Arc::new(steps.heap.paths_to_roots(steps.object, progress)?),
                };
                steps.steps = paths.path(steps.place).unwrap_or_default().into();
                steps.fields = field_names(&steps.heap, None, &steps.steps, progress)?.into();
                steps.paths = Some(paths);
            }
        }
        Ok(())
    }

    /// Returns those of the rows `numbers` that `filter` lets through, sorted by `column` in `direction`, and equal ones by their numbers.
    ///
    /// # Errors
    ///
    /// Returns that `progress` was canceled.
    fn arranged(
        &self,
        numbers: impl Iterator<Item = u32>,
        (column, direction): (TableColumn, SortDirection),
        filter: &RowFilter,
        progress: &AnalysisProgress,
    ) -> Result<Vec<u32>, MemoryQueryError> {
        let mut found = Vec::new();
        for number in numbers {
            if progress.is_canceled() {
                return Err(HeapSnapshotError::Canceled.into());
            }
            let key = self.key(number);
            if self.find(key, filter).is_some() {
                found.push((self.sort_key(key, column), number));
            }
        }
        found.sort_unstable_by(|(left, left_number), (right, right_number)| in_direction(left.cmp(right), direction).then(left_number.cmp(right_number)));
        Ok(found.into_iter().map(|(_, number)| number).collect())
    }

    /// Returns the types of `list` as [`Self::arranged`] does, below their groups when there are any.
    ///
    /// # Errors
    ///
    /// Returns that `progress` was canceled.
    fn arranged_types(
        &self,
        list: &TypeList,
        sorting: (TableColumn, SortDirection),
        filter: &RowFilter,
        progress: &AnalysisProgress,
    ) -> Result<RowOrder, MemoryQueryError> {
        let totals = list.figures.as_ref().map_or(&[][..], SetFigures::totals);
        let used = totals.iter().zip(0_u32..).filter(|(total, _)| total.object_count > 0).map(|(_, number)| number);
        let types = self.arranged(used, sorting, filter, progress)?;
        let Some(groups) = &list.groups else { return Ok(RowOrder::Flat(OrderedKeys::new(types))) };
        let ranks: BTreeMap<u32, usize> = types.iter().enumerate().map(|(rank, number)| (*number, rank)).collect();
        let is_shown = groups.with_listed(|number| ranks.contains_key(&number));
        let sorted = |numbers: Vec<u32>| {
            let shown = numbers.into_iter().filter(|number| is_shown.get(to_place(*number)).copied().unwrap_or_default());
            let keys = shown.map(RowKey::Group).collect();
            self.sorted_rows(keys, sorting)
        };
        let is_open = |number: u32| !filter.is_empty() || groups.group(number).is_some_and(|group| list.opened.contains(&group.full_name));
        let expansion = |key| match key {
            RowKey::Group(number) if is_open(number) => RowExpansion::Expanded,
            RowKey::Group(_) => RowExpansion::Collapsed,
            RowKey::Program(_)
            | RowKey::Total
            | RowKey::Type(_)
            | RowKey::Object(_)
            | RowKey::Compared(_)
            | RowKey::Generation(_)
            | RowKey::Node(_)
            | RowKey::Step(_)
            | RowKey::Similar(_) => RowExpansion::None,
        };
        let children = |key| {
            let RowKey::Group(number) = key else { return Vec::new() };
            let Some(group) = groups.group(number) else { return Vec::new() };
            let mut own: Vec<(usize, u32)> = group.types.iter().filter_map(|found| Some((*ranks.get(found)?, *found))).collect();
            own.sort_unstable();
            sorted(group.groups.clone()).into_iter().chain(own.into_iter().map(|(_, found)| RowKey::Type(found))).collect()
        };
        Ok(RowOrder::Tree(TreeOrder::new(sorted(groups.outermost().collect()), expansion, children)))
    }

    /// Returns the rows of `tree` that are open, those below each one sorted. The filter leaves out what neither matches nor has a match below it.
    fn arranged_tree(&self, tree: &ReferenceTree, sorting: (TableColumn, SortDirection), filter: &RowFilter) -> RowOrder {
        let open_children = |number| if tree.expansion(number) == RowExpansion::Expanded { tree.children(number).to_vec() } else { Vec::new() };
        let found = if filter.is_empty() { HashSet::new() } else { self.found_in_tree(tree.top(), open_children, filter) };
        let listed = |numbers: &[u32]| {
            let is_kept = |number: &u32| filter.is_empty() || found.contains(number);
            let shown = numbers.iter().copied().filter(is_kept);
            let (mut objects, mut first, mut last) = (Vec::new(), Vec::new(), Vec::new());
            for number in shown {
                match tree.node(number).map(|node| node.kind) {
                    Some(NodeKind::Object(_)) => objects.push(RowKey::Node(number)),
                    Some(NodeKind::Cut(_)) => last.push(RowKey::Node(number)),
                    Some(NodeKind::Group(..) | NodeKind::Root(_)) | None => first.push(RowKey::Node(number)),
                }
            }
            first.extend(self.sorted_rows(objects, sorting));
            first.extend(last);
            first
        };
        let expansion = |key| if let RowKey::Node(number) = key { tree.expansion(number) } else { RowExpansion::None };
        let children = |key| if let RowKey::Node(number) = key { listed(tree.children(number)) } else { Vec::new() };
        RowOrder::Tree(TreeOrder::new(listed(tree.top()), expansion, children))
    }

    /// Returns the rows of the dominators that are open, as [`Self::arranged_tree`] does.
    fn arranged_dominators(&self, rows: &DominatorRows, sorting: (TableColumn, SortDirection), filter: &RowFilter) -> RowOrder {
        let top: Vec<u32> = [WHOLE_SET].into_iter().filter(|number| rows.has_row(*number)).collect();
        let open_children = |number| if rows.expansion(number) == RowExpansion::Expanded { rows.children(number) } else { Vec::new() };
        let found = if filter.is_empty() { HashSet::new() } else { self.found_in_tree(&top, open_children, filter) };
        let listed = |numbers: Vec<u32>| {
            let shown = numbers.into_iter().filter(|number| filter.is_empty() || found.contains(number));
            self.sorted_rows(shown.map(RowKey::Node).collect(), sorting)
        };
        let expansion = |key| if let RowKey::Node(number) = key { rows.expansion(number) } else { RowExpansion::None };
        let children = |key| if let RowKey::Node(number) = key { listed(rows.children(number)) } else { Vec::new() };
        RowOrder::Tree(TreeOrder::new(listed(top), expansion, children))
    }

    /// Returns the rows of a tree that `filter` finds, and all above them. The tree begins with `top`, and `open_children` gives the rows shown below one.
    fn found_in_tree(&self, top: &[u32], open_children: impl Fn(u32) -> Vec<u32>, filter: &RowFilter) -> HashSet<u32> {
        let mut found = HashSet::new();
        let mut parents: BTreeMap<u32, u32> = BTreeMap::new();
        let mut waiting = top.to_vec();
        let mut buffer = String::new();
        while let Some(number) = waiting.pop() {
            if self.is_found(RowKey::Node(number), filter, &mut buffer) {
                // What is above a row that was found before is there already.
                let mut above = Some(number);
                while let Some(row) = above.filter(|row| found.insert(*row)) {
                    above = parents.get(&row).copied();
                }
            }
            for child in open_children(number) {
                parents.insert(child, number);
                waiting.push(child);
            }
        }
        found
    }

    /// Returns `keys` sorted by `column` in `direction`. Equal ones stay as they are.
    fn sorted_rows(&self, keys: Vec<RowKey>, (column, direction): (TableColumn, SortDirection)) -> Vec<RowKey> {
        let mut sorted: Vec<_> = keys.into_iter().map(|key| (self.sort_key(key, column), key)).collect();
        sorted.sort_by(|(left, _), (right, _)| in_direction(left.cmp(right), direction));
        sorted.into_iter().map(|(_, key)| key).collect()
    }
}

/// Returns the place of each of `names` when they are sorted.
fn name_ranks(names: &[TypeText]) -> Vec<usize> {
    let mut by_name: Vec<usize> = (0..names.len()).collect();
    by_name.sort_by_key(|place| names.get(*place).map(|name| (name.name.to_lowercase(), name.full_name.to_lowercase())));
    let mut ranks = vec![0_usize; names.len()];
    for (rank, place) in by_name.into_iter().enumerate() {
        if let Some(own) = ranks.get_mut(place) {
            *own = rank;
        }
    }
    ranks
}

/// Returns the objects of `set` in `heap` whose address, type or text matches `filter`, sorted. While the retained sizes are not known, the own sizes take
/// their place.
///
/// # Errors
///
/// Returns a [`MemoryQueryError`] when `progress` was canceled or there is too little memory.
fn arranged_objects(
    (heap, set): (&KeptHeap, &HeapSet),
    (column, direction): (TableColumn, SortDirection),
    filter: &RowFilter,
    progress: &AnalysisProgress,
) -> Result<Vec<u32>, MemoryQueryError> {
    let sorted_by = if column == TableColumn::RetainedBytes && heap.type_retained_sizes().is_some() {
        ObjectListColumn::RetainedSize
    } else if matches!(column, TableColumn::Bytes | TableColumn::RetainedBytes) {
        ObjectListColumn::Size
    } else {
        ObjectListColumn::Address
    };
    let order = match direction {
        SortDirection::Up => rustide_heap_snapshot::SortDirection::Ascending,
        SortDirection::Down => rustide_heap_snapshot::SortDirection::Descending,
    };
    let objects = heap.objects_of_set(set, sorted_by, order, progress)?;
    // Each type is written once and not once for each of its objects, of which there can be millions.
    let names: Vec<TypeText> = if filter.text.is_empty() && column != TableColumn::Name {
        Vec::new()
    } else {
        (0..to_number(heap.types().len())).map(|number| TypeText::of(heap, TypeNumber::new(number))).collect()
    };
    let matching: Vec<bool> = names.iter().map(|name| filter.find(&name.name).is_some()).collect();
    let place_of = |object: ObjectNumber| heap.type_of(object).map_or(usize::MAX, |number| to_place(number.get()));
    let mut buffer = String::new();
    let mut is_found = |object: ObjectNumber| {
        let has_address = || heap.address_of(object).is_some_and(|address| filter.find(&format!("0x{address:X}")).is_some());
        let is_named = filter.text.is_empty() || matching.get(place_of(object)).copied().unwrap_or_default() || has_address();
        is_named || filter.texts.finds_text_of(heap, object, &mut buffer)
    };
    let mut found = room_for(objects.len())?;
    for object in objects {
        if progress.is_canceled() {
            return Err(HeapSnapshotError::Canceled.into());
        }
        if is_found(object) {
            found.push(object.get());
        }
    }
    if column == TableColumn::Name {
        let ranks = name_ranks(&names);
        let rank_of = |number: &u32| ranks.get(place_of(ObjectNumber::new(*number))).copied().unwrap_or(usize::MAX);
        found.sort_by(|left, right| in_direction(rank_of(left).cmp(&rank_of(right)), direction));
    }
    Ok(found)
}
