//! The [`TableRows`], [`RowKey`] and [`CellValue`] types.

use std::{cmp::Ordering, ops::Range, sync::Arc, time::UNIX_EPOCH};

use rustide_heap_snapshot::{ComparedObjects, HeapGeneration, ObjectNumber, ObjectShape, TypeComparison, TypeNumber, TypeTotal};
use rustide_user_interface::{ListRows, RowExpansion, SortDirection, group_digits, local_time_text};
use rustide_workspace::{KeptHeap, SetFigures};
use serde_json::{Map, Value, json};

use crate::{
    content_findings::quoted_text,
    dominator_rows::DominatorRows,
    numbers::{signed_text, to_place},
    reference_tree::{NodeKind, ReferenceTree},
    root_text::RootText,
    row_filter::RowFilter,
    row_order::{RowOrder, numbered},
    table_content::{GenerationList, PathSteps, TableContent, TypeList},
    table_kind::TableColumn,
    type_text::TypeText,
};

/// What the first row is called, which sums up all others.
const ALL_TYPES: &str = "All types";

/// What tells a row apart from every other of its table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum RowKey {
    /// The program with the process of this number.
    Program(u32),
    /// The first row, with the sum of all.
    Total,
    /// The type with this number in its snapshot.
    Type(u32),
    /// The object with this number in its snapshot.
    Object(u32),
    /// The type at this place of the comparison.
    Compared(u32),
    /// The group of types with this number.
    Group(u32),
    /// The part of the heap at this place.
    Generation(u32),
    /// The row of a tree of objects with this number.
    Node(u32),
    /// The object at this place of a path, or the root behind the last one.
    Step(u32),
    /// The group of similar objects with this number.
    Similar(u32),
}

/// What a cell says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum CellValue {
    /// A text.
    Text(String),
    /// The name of a type.
    Type(TypeText),
    /// A number, or `None` while it is not known.
    Number(Option<u64>),
    /// By how much something has grown, or shrunk when it is negative.
    Difference(i64),
    /// A part of a whole in thousandths.
    Share(u16),
}

/// The rows of a table: those of its content that the filter lets through, in the order that the user chose. They are worked out in the background.
#[derive(Debug, Clone)]
pub(crate) struct TableRows {
    /// What the table is about.
    content: TableContent,
    /// The filter that the rows have passed.
    filter: RowFilter,
    /// The rows below the first one with the sum.
    order: RowOrder,
}

/// What rows are sorted by.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum SortKey {
    /// A number.
    Number(i64),
    /// A text in small letters, and what decides between equal ones.
    Text(String, String),
}

impl RowKey {
    /// Returns how commands and states write it.
    pub(crate) fn text(self) -> String {
        match self {
            Self::Program(number) => format!("program-{number}"),
            Self::Total => "total".to_owned(),
            Self::Type(number) => format!("type-{number}"),
            Self::Object(number) => format!("object-{number}"),
            Self::Compared(number) => format!("compared-{number}"),
            Self::Group(number) => format!("group-{number}"),
            Self::Generation(number) => format!("generation-{number}"),
            Self::Node(number) => format!("node-{number}"),
            Self::Step(number) => format!("step-{number}"),
            Self::Similar(number) => format!("similar-{number}"),
        }
    }

    /// Returns the key that [`Self::text`] writes as `text`.
    pub(crate) fn from_text(text: &str) -> Option<Self> {
        if text == "total" {
            return Some(Self::Total);
        }
        let (kind, number) = text.split_once('-')?;
        let number = number.parse().ok()?;
        match kind {
            "program" => Some(Self::Program(number)),
            "type" => Some(Self::Type(number)),
            "object" => Some(Self::Object(number)),
            "compared" => Some(Self::Compared(number)),
            "group" => Some(Self::Group(number)),
            "generation" => Some(Self::Generation(number)),
            "node" => Some(Self::Node(number)),
            "step" => Some(Self::Step(number)),
            "similar" => Some(Self::Similar(number)),
            _ => None,
        }
    }
}

/// Returns what a person calls the part `generation` of the heap.
pub(crate) const fn generation_name(generation: HeapGeneration) -> &'static str {
    match generation {
        HeapGeneration::Generation0 => "Generation 0",
        HeapGeneration::Generation1 => "Generation 1",
        HeapGeneration::Generation2 => "Generation 2",
        HeapGeneration::Large => "Large objects",
        HeapGeneration::Pinned => "Pinned objects",
        HeapGeneration::Other => "Other",
    }
}

/// What the rows of a table say.
impl TableContent {
    /// Returns what the row `key` is sorted by in `column`. What is not known yet counts as its nearest neighbor: the own size for the retained one.
    pub(crate) fn sort_key(&self, key: RowKey, column: TableColumn) -> SortKey {
        let number = |value: u64| SortKey::Number(i64::try_from(value).unwrap_or(i64::MAX));
        if let (RowKey::Program(process), TableColumn::Process) = (key, column) {
            return SortKey::Number(i64::from(process));
        }
        if let (Self::Programs(programs), RowKey::Program(process), TableColumn::Start) = (self, key, column) {
            let start = programs.get(&process).and_then(|program| program.start);
            let since = start.and_then(|time| time.duration_since(UNIX_EPOCH).ok()).and_then(|time| i64::try_from(time.as_nanos()).ok());
            return SortKey::Number(since.unwrap_or(i64::MIN));
        }
        if let (Self::References(tree, _), RowKey::Node(node), TableColumn::Address) = (self, key, column) {
            // The numbers of the objects are in the order of their addresses.
            let object = tree.node(node).and_then(|known| if let NodeKind::Object(object) = known.kind { Some(object.get()) } else { None });
            return SortKey::Number(object.map_or(i64::MIN, i64::from));
        }
        match self.value(key, column) {
            CellValue::Text(text) => SortKey::Text(text.to_lowercase(), String::new()),
            CellValue::Type(text) => SortKey::Text(text.name.to_lowercase(), text.full_name.to_lowercase()),
            CellValue::Number(Some(value)) => number(value),
            CellValue::Number(None) => {
                let CellValue::Number(Some(value)) = self.value(key, TableColumn::Bytes) else { return SortKey::Number(i64::MIN) };
                number(value)
            }
            CellValue::Difference(value) => SortKey::Number(value),
            CellValue::Share(value) => SortKey::Number(i64::from(value)),
        }
    }

    /// Returns what `filter` finds in the row `key`: the column and the parts of its text, or `None` when the row does not match (MEMPROF-062).
    pub(crate) fn find(&self, key: RowKey, filter: &RowFilter) -> Option<(TableColumn, Vec<Range<usize>>)> {
        if !self.is_of_wanted_kind(key, filter) {
            return None;
        }
        if filter.text.is_empty() {
            return Some((TableColumn::Name, Vec::new()));
        }
        let in_text = |column| Some((column, filter.find(&self.value(key, column).text())?));
        let in_name = || {
            let CellValue::Type(text) = self.value(key, TableColumn::Name) else { return None };
            Some((TableColumn::Name, filter.find(&text.name)?))
        };
        match self {
            Self::Programs(_) => in_text(TableColumn::Name).or_else(|| in_text(TableColumn::Process)),
            Self::Objects(..) | Self::References(..) | Self::Path(_) => in_name().or_else(|| in_text(TableColumn::Address)),
            Self::Generations(_) => in_text(TableColumn::Name),
            Self::Types(_) | Self::Comparison { .. } | Self::Dominators(_) | Self::Similar(_) => in_name().or_else(|| {
                let CellValue::Type(text) = self.value(key, TableColumn::Name) else { return None };
                let behind = text.namespace_start();
                let parts = filter.find(&text.namespace)?;
                let moved = parts.into_iter().map(|part| part.start.saturating_add(behind)..part.end.saturating_add(behind)).collect();
                Some((TableColumn::Name, moved))
            }),
        }
    }

    /// Returns whether `filter` finds something in the row `key`, or in the text of the string in it. That text can be long, and is read into `buffer`.
    pub(crate) fn is_found(&self, key: RowKey, filter: &RowFilter, buffer: &mut String) -> bool {
        self.find(key, filter).is_some() || self.string_in(key).is_some_and(|(heap, object)| filter.texts.finds_text_of(heap, object, buffer))
    }

    /// Returns the parts that `filter` finds in the beginning of the text of the string in the row `key`, as they stand in what
    /// [`TypeText::shown_with`] returns for the row.
    fn find_in_text(&self, key: RowKey, filter: &RowFilter) -> Option<Vec<Range<usize>>> {
        let quoted = self.text_in(key).filter(|_| filter.tells_texts())?;
        let CellValue::Type(kind) = self.value(key, TableColumn::Name) else { return None };
        let text = quoted.strip_prefix('"')?;
        let parts = filter.texts.find(text.get(..text.rfind('"')?)?)?;
        // Two spaces and the quotation mark stand before it.
        let behind = kind.name.len().saturating_add(3);
        Some(parts.into_iter().map(|part| part.start.saturating_add(behind)..part.end.saturating_add(behind)).collect())
    }

    /// Returns the string in the row `key` of a table of objects with the heap that it is in. Without contents nothing is known to be one.
    fn string_in(&self, key: RowKey) -> Option<(&KeptHeap, ObjectNumber)> {
        let heap = if matches!(self, Self::Objects(..) | Self::References(..) | Self::Path(_)) { self.heap()? } else { return None };
        let object = self.object_in(key)?;
        heap.values_of(object).filter(|values| values.shape() == ObjectShape::Text).map(|_| (heap, object))
    }

    /// Returns the beginning of the text of the string in the row `key` in quotation marks (MEMPROF-084), which only who may read the memory of programs gets
    /// (MEMPROF-144).
    fn text_in(&self, key: RowKey) -> Option<String> {
        self.string_in(key).map(|(heap, object)| quoted_text(heap, object))
    }

    /// Returns whether the type of the row `key` is of the kinds that `filter` lists.
    fn is_of_wanted_kind(&self, key: RowKey, filter: &RowFilter) -> bool {
        match (self, key) {
            (Self::Types(list), RowKey::Type(number)) => filter.kinds.lets_through(&list.heap, TypeNumber::new(number)),
            (Self::Comparison { before, after, types, .. }, RowKey::Compared(number)) => numbered(types, number).is_none_or(|row| {
                let in_after = row.type_after.map(|kind| filter.kinds.lets_through(after, kind));
                in_after.or_else(|| row.type_before.map(|kind| filter.kinds.lets_through(before, kind))).unwrap_or(true)
            }),
            _ => true,
        }
    }

    /// Returns what the row `key` says in `column`.
    pub(crate) fn value(&self, key: RowKey, column: TableColumn) -> CellValue {
        match (self, key) {
            (Self::Programs(programs), RowKey::Program(process)) => {
                let program = programs.get(&process);
                CellValue::Text(if column == TableColumn::Process {
                    process.to_string()
                } else if column == TableColumn::Start {
                    program.and_then(|known| known.start).and_then(local_time_text).unwrap_or_default()
                } else {
                    program.map_or_default(|known| known.name.clone())
                })
            }
            (Self::Types(list), _) => type_value(list, key, column),
            (Self::Objects(heap, _), RowKey::Object(number)) => object_value(heap, ObjectNumber::new(number), column),
            (Self::Comparison { before, after, objects, .. }, RowKey::Total) => {
                let types = TypeComparison { type_before: None, type_after: None, before: before.total(), after: after.total() };
                compared_value(&types, objects.as_ref().map(|known| known.total()), column)
            }
            (Self::Comparison { before, after, types, objects }, RowKey::Compared(number)) => {
                let Some(row) = types.get(to_place(number)) else { return CellValue::Text(String::new()) };
                let named = || row.type_after.map(|kind| TypeText::of(after, kind)).or_else(|| Some(TypeText::of(before, row.type_before?)));
                if column == TableColumn::Name {
                    return named().map_or_else(|| CellValue::Text(String::new()), CellValue::Type);
                }
                compared_value(row, objects.as_ref().and_then(|known| known.row(to_place(number))), column)
            }
            (Self::Generations(list), RowKey::Generation(number)) => generation_value(list, number, column),
            (Self::References(tree, _), RowKey::Node(number)) => node_value(tree, number, column),
            (Self::Path(path), RowKey::Step(number)) => step_value(path, number, column),
            (Self::Dominators(rows), RowKey::Node(number)) => dominator_value(rows, number, column),
            (Self::Similar(list), RowKey::Similar(number)) => {
                let group = list.groups().get(to_place(number));
                if column == TableColumn::Name {
                    CellValue::Type(list.type_text(number))
                } else {
                    total_value(group.map(|known| known.total).unwrap_or_default(), None, column)
                }
            }
            _ => CellValue::Text(String::new()),
        }
    }

    /// Returns the object in the row `key`, if there is one.
    pub(crate) fn object_in(&self, key: RowKey) -> Option<ObjectNumber> {
        match (self, key) {
            (Self::Objects(..), RowKey::Object(number)) => Some(ObjectNumber::new(number)),
            (Self::References(tree, _), RowKey::Node(number)) => match tree.node(number)?.kind {
                NodeKind::Object(object) => Some(object),
                NodeKind::Group(..) | NodeKind::Root(_) | NodeKind::Cut(_) => None,
            },
            (Self::Path(path), RowKey::Step(number)) => numbered(&path.steps, number).copied(),
            (Self::Dominators(rows), RowKey::Node(number)) => rows.groups()?.only_member(rows.branch(number)?),
            _ => None,
        }
    }
}

impl CellValue {
    /// Returns what a person reads.
    pub(crate) fn text(&self) -> String {
        match self {
            Self::Text(text) => text.clone(),
            Self::Type(text) => text.shown(),
            Self::Number(Some(number)) => group_digits(&number.to_string()),
            Self::Number(None) => "…".to_owned(),
            Self::Difference(difference) => signed_text(*difference, &group_digits(&difference.unsigned_abs().to_string())),
            Self::Share(thousandths) => format!("{:.1} %", f64::from(*thousandths) / 10.0),
        }
    }

    /// Returns what automation reads: numbers as numbers, and null for one that is not known.
    fn state(&self) -> Value {
        match self {
            Self::Text(text) => json!(text),
            Self::Type(text) => json!(text.name),
            Self::Number(number) => json!(number),
            Self::Difference(difference) => json!(difference),
            Self::Share(thousandths) => json!(f64::from(*thousandths) / 10.0),
        }
    }
}

impl TableRows {
    /// Creates the rows of `content` that `filter` lets through in `order`.
    pub(crate) const fn new(content: TableContent, filter: RowFilter, order: RowOrder) -> Self {
        Self { content, filter, order }
    }

    /// Returns the rows of nothing.
    pub(crate) fn none() -> Self {
        Self { content: TableContent::Programs(Arc::default()), filter: RowFilter::default(), order: RowOrder::default() }
    }

    /// Returns what the table is about.
    pub(crate) const fn content(&self) -> &TableContent {
        &self.content
    }

    /// Returns how many rows there are without the one with the sum.
    pub(crate) fn found_count(&self) -> usize {
        self.order.count()
    }

    /// Returns whether the first row sums up all. Without any row there is nothing to sum up.
    fn has_total(&self) -> bool {
        matches!(self.content, TableContent::Types(_) | TableContent::Comparison { .. }) && self.order.count() > 0
    }

    /// Returns what the row at `position` says in `column`.
    pub(crate) fn value_at(&self, position: usize, column: TableColumn) -> Option<CellValue> {
        Some(self.content.value(self.key_at(position)?, column))
    }

    /// Returns how far the row at `position` is indented and how it is folded, or `None` when the rows are no tree.
    pub(crate) fn tree_place(&self, position: usize) -> Option<(usize, RowExpansion)> {
        let tree = self.order.tree()?;
        let Some(place) = position.checked_sub(usize::from(self.has_total())) else { return Some((0, RowExpansion::None)) };
        tree.row(place).map(|row| (row.level, row.expansion))
    }

    /// Returns how the row `key` is folded.
    pub(crate) fn expansion_of(&self, key: RowKey) -> RowExpansion {
        self.position(key).and_then(|position| self.tree_place(position)).map_or(RowExpansion::None, |(_, expansion)| expansion)
    }

    /// Returns the row that the row `key` is under, in a tree.
    pub(crate) fn parent_of(&self, key: RowKey) -> Option<RowKey> {
        self.order.tree()?.parent_of(key)
    }

    /// Returns the parts of the text in `column` of the row at `position` that the filter has found.
    pub(crate) fn matches_at(&self, position: usize, column: TableColumn) -> Vec<Range<usize>> {
        let Some(key) = self.key_at(position).filter(|key| !matches!(key, RowKey::Total | RowKey::Group(_))) else { return Vec::new() };
        match self.content.find(key, &self.filter) {
            Some((place, parts)) if place == column => parts,
            None if column == TableColumn::Name => self.content.find_in_text(key, &self.filter).unwrap_or_default(),
            Some(_) | None => Vec::new(),
        }
    }

    /// Returns the beginning of the text of the string in the row at `position` in quotation marks, if there is one (MEMPROF-084, MEMPROF-144).
    pub(crate) fn text_at(&self, position: usize) -> Option<String> {
        self.content.text_in(self.key_at(position)?)
    }

    /// Returns why there are no rows, if the filter cannot be used.
    pub(crate) fn problem(&self) -> Option<&str> {
        self.filter.texts.problem()
    }

    /// Returns whether which rows there are tells something of the texts of strings (MEMPROF-144).
    pub(crate) fn tells_texts(&self) -> bool {
        self.filter.tells_texts()
    }

    /// Returns the row at `position` as state: what commands call it, and what it says in each column.
    pub(crate) fn state_at(&self, position: usize) -> Option<Value> {
        let key = self.key_at(position)?;
        let mut state = Map::new();
        state.insert("row".to_owned(), json!(key.text()));
        for column in self.content.kind().columns() {
            let value = self.content.value(key, *column);
            state.insert(column.id().to_owned(), value.state());
            if let CellValue::Type(text) = value {
                state.insert("namespace".to_owned(), json!(text.namespace));
                state.insert("full-name".to_owned(), json!(text.full_name));
            }
        }
        if let RowKey::Program(process) = key {
            state.insert(TableColumn::Process.id().to_owned(), json!(process));
        }
        if let Some((level, expansion)) = self.tree_place(position) {
            state.insert("level".to_owned(), json!(level));
            let is_open = match expansion {
                RowExpansion::None => None,
                RowExpansion::Collapsed => Some(false),
                RowExpansion::Expanded => Some(true),
            };
            state.insert("isOpen".to_owned(), json!(is_open));
        }
        Some(Value::Object(state))
    }
}

impl ListRows for TableRows {
    type Key = RowKey;

    fn row_count(&self) -> usize {
        self.order.count().saturating_add(usize::from(self.has_total()))
    }

    fn key_at(&self, position: usize) -> Option<RowKey> {
        let Some(place) = position.checked_sub(usize::from(self.has_total())) else { return Some(RowKey::Total) };
        self.order.key_at(place, |number| self.content.key(number))
    }

    fn position(&self, key: RowKey) -> Option<usize> {
        let number = match key {
            RowKey::Total => return self.has_total().then_some(0),
            RowKey::Program(number)
            | RowKey::Type(number)
            | RowKey::Object(number)
            | RowKey::Compared(number)
            | RowKey::Group(number)
            | RowKey::Generation(number)
            | RowKey::Node(number)
            | RowKey::Step(number)
            | RowKey::Similar(number) => number,
        };
        let place = self.order.place_of(key, number)?;
        let is_same = self.order.tree().is_some() || self.content.key(number) == key;
        is_same.then(|| place.saturating_add(usize::from(self.has_total())))
    }
}

/// Returns `order` when the smallest comes first, or the reverse.
pub(crate) const fn in_direction(order: Ordering, direction: SortDirection) -> Ordering {
    match direction {
        SortDirection::Up => order,
        SortDirection::Down => order.reverse(),
    }
}

/// Returns how the address of `object` in `heap` is written.
fn address_text(heap: &KeptHeap, object: ObjectNumber) -> String {
    heap.address_of(object).map_or_default(|address| format!("0x{address:X}"))
}

/// Returns what the row of `object` in `heap` says in `column`.
fn object_value(heap: &KeptHeap, object: ObjectNumber, column: TableColumn) -> CellValue {
    if column == TableColumn::Address {
        CellValue::Text(address_text(heap, object))
    } else if column == TableColumn::Bytes {
        CellValue::Number(Some(heap.size_of(object)))
    } else if column == TableColumn::RetainedBytes {
        CellValue::Number(heap.retained_size_of(object))
    } else if column == TableColumn::Name {
        heap.type_of(object).map_or_else(|| CellValue::Text(String::new()), |number| CellValue::Type(TypeText::of(heap, number)))
    } else {
        CellValue::Text(String::new())
    }
}

/// Returns what the row `key` of the types in `list` says in `column`.
fn type_value(list: &TypeList, key: RowKey, column: TableColumn) -> CellValue {
    let figures = list.figures.as_ref();
    match key {
        RowKey::Type(number) => {
            if column == TableColumn::Name {
                return CellValue::Type(TypeText::of(&list.heap, TypeNumber::new(number)));
            }
            let total = figures.and_then(|known| numbered(known.totals(), number)).copied().unwrap_or_default();
            total_value(total, figures.and_then(SetFigures::retained_sizes).and_then(|sizes| numbered(sizes, number)).copied(), column)
        }
        RowKey::Group(number) => {
            let Some((groups, group)) = list.groups.as_ref().and_then(|groups| Some((groups, groups.group(number)?))) else {
                return CellValue::Text(String::new());
            };
            if column == TableColumn::Name { CellValue::Text(group.name.clone()) } else { total_value(group.total, groups.retained(number), column) }
        }
        RowKey::Program(_)
        | RowKey::Total
        | RowKey::Object(_)
        | RowKey::Compared(_)
        | RowKey::Generation(_)
        | RowKey::Node(_)
        | RowKey::Step(_)
        | RowKey::Similar(_) => total_value(figures.map_or_default(SetFigures::total), figures.and_then(SetFigures::retained_total), column),
    }
}

/// Returns what the row `number` of the parts of the heap in `list` says in `column`.
fn generation_value(list: &GenerationList, number: u32, column: TableColumn) -> CellValue {
    let Some(row) = list.rows.as_deref().and_then(|rows| numbered(rows, number)) else { return CellValue::Text(String::new()) };
    let whole = row.fill.as_ref().map_or(0, |fill| fill.total_bytes);
    // How the free memory is split is a matter of the heap and not of some objects in it.
    let of_all = |value: fn(&rustide_heap_snapshot::GenerationFill) -> u64| {
        if list.set.is_all() { CellValue::Number(Some(row.fill.as_ref().map_or(0, value))) } else { CellValue::Text(String::new()) }
    };
    match column {
        TableColumn::TotalBytes => CellValue::Number(Some(whole)),
        TableColumn::ShareUsed => {
            let thousandths = u128::from(row.total.bytes).saturating_mul(1000).checked_div(u128::from(whole)).unwrap_or_default();
            CellValue::Share(u16::try_from(thousandths.min(1000)).unwrap_or(1000))
        }
        TableColumn::Objects => CellValue::Number(Some(row.total.object_count)),
        TableColumn::UsedBytes => CellValue::Number(Some(row.total.bytes)),
        TableColumn::FreePieces => of_all(|fill| fill.free_piece_count),
        TableColumn::LargestFreePiece => of_all(|fill| fill.largest_free_piece),
        TableColumn::Name
        | TableColumn::Process
        | TableColumn::Start
        | TableColumn::Address
        | TableColumn::Bytes
        | TableColumn::RetainedBytes
        | TableColumn::RetainedObjects
        | TableColumn::ObjectsBefore
        | TableColumn::ObjectsAfter
        | TableColumn::ObjectsDifference
        | TableColumn::BytesBefore
        | TableColumn::BytesAfter
        | TableColumn::BytesDifference
        | TableColumn::SurvivingObjects
        | TableColumn::NewObjects
        | TableColumn::DeadObjects
        | TableColumn::SurvivingBytes
        | TableColumn::NewBytes
        | TableColumn::DeadBytes
        | TableColumn::Field
        | TableColumn::References
        | TableColumn::Roots => CellValue::Text(generation_name(row.generation).to_owned()),
    }
}

/// Returns what the row `number` of `tree` says in `column`.
fn node_value(tree: &ReferenceTree, number: u32, column: TableColumn) -> CellValue {
    let Some(node) = tree.node(number) else { return CellValue::Text(String::new()) };
    let count = |value: usize| CellValue::Number(Some(u64::try_from(value).unwrap_or(u64::MAX)));
    match node.kind {
        NodeKind::Object(_) if column == TableColumn::Field => CellValue::Text(node.field.clone().unwrap_or_default()),
        NodeKind::Object(object) if column == TableColumn::Roots => CellValue::Number(tree.root_count(object)),
        NodeKind::Object(_) | NodeKind::Group(..) if column == TableColumn::References => count(node.reference_count),
        NodeKind::Object(object) => object_value(tree.heap(), object, column),
        NodeKind::Group(..) | NodeKind::Cut(_) if column == TableColumn::Name => CellValue::Text(tree.note(number).unwrap_or_default()),
        NodeKind::Root(root) if column == TableColumn::Name => CellValue::Text(RootText::of(tree.heap(), &root, 0).shown()),
        NodeKind::Group(..) | NodeKind::Cut(_) | NodeKind::Root(_) => CellValue::Text(String::new()),
    }
}

/// Returns what the row `number` of `path` says in `column`. The one behind the last object is the root.
fn step_value(path: &PathSteps, number: u32, column: TableColumn) -> CellValue {
    if let Some(object) = numbered(&path.steps, number) {
        if column == TableColumn::Field {
            return CellValue::Text(numbered(&path.fields, number).cloned().flatten().unwrap_or_default());
        }
        return object_value(&path.heap, *object, column);
    }
    let roots = path.steps.last().and_then(|object| path.heap.roots_of(*object)).unwrap_or_default();
    let shown = roots.first().filter(|_| column == TableColumn::Name).map(|root| RootText::of(&path.heap, root, roots.len().saturating_sub(1)).shown());
    CellValue::Text(shown.unwrap_or_default())
}

/// Returns what the row `number` of the dominators in `rows` says in `column`.
fn dominator_value(rows: &DominatorRows, number: u32, column: TableColumn) -> CellValue {
    if column == TableColumn::RetainedBytes {
        CellValue::Number(Some(rows.total(number).bytes))
    } else if column == TableColumn::RetainedObjects {
        CellValue::Number(Some(rows.total(number).object_count))
    } else {
        rows.type_text(number).map_or_else(|| CellValue::Text(rows.text(number)), CellValue::Type)
    }
}

/// Returns what a row with `total` and the retained size `retained` says in `column`.
fn total_value(total: TypeTotal, retained: Option<u64>, column: TableColumn) -> CellValue {
    if column == TableColumn::Objects {
        CellValue::Number(Some(total.object_count))
    } else if column == TableColumn::Bytes {
        CellValue::Number(Some(total.bytes))
    } else if column == TableColumn::RetainedBytes {
        CellValue::Number(retained)
    } else {
        CellValue::Text(ALL_TYPES.to_owned())
    }
}

/// Returns what the row `types` of a comparison says in a `column` with a number. `objects` are those of its objects that survived, are new and are dead.
fn compared_value(types: &TypeComparison, objects: Option<&ComparedObjects>, column: TableColumn) -> CellValue {
    if let Some((change, is_bytes)) = column.compared_set() {
        let total = objects.map(|known| known.of(change));
        CellValue::Number(total.map(|known| if is_bytes { known.bytes } else { known.object_count }))
    } else if column == TableColumn::ObjectsBefore {
        CellValue::Number(Some(types.before.object_count))
    } else if column == TableColumn::ObjectsAfter {
        CellValue::Number(Some(types.after.object_count))
    } else if column == TableColumn::ObjectsDifference {
        CellValue::Difference(types.object_difference())
    } else if column == TableColumn::BytesBefore {
        CellValue::Number(Some(types.before.bytes))
    } else if column == TableColumn::BytesAfter {
        CellValue::Number(Some(types.after.bytes))
    } else if column == TableColumn::BytesDifference {
        CellValue::Difference(types.byte_difference())
    } else {
        CellValue::Text(ALL_TYPES.to_owned())
    }
}
