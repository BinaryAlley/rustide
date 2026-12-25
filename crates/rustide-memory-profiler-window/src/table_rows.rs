//! The [`TableRows`] and [`RowKey`] types.

use std::{cmp::Ordering, collections::BTreeMap, ops::Range, sync::Arc, time::UNIX_EPOCH};

use rustide_heap_snapshot::{AnalysisProgress, HeapSnapshotError, ObjectNumber, TypeComparison, TypeNumber, TypeTotal, room_for};
use rustide_user_interface::{ColumnSorting, ListRows, SortDirection, group_digits, local_time_text};
use rustide_workspace::{KeptHeap, MemoryQueryError, ObjectListColumn, ProfiledProgram};
use serde_json::{Map, Value, json};

use crate::{
    name_filter::NameFilter,
    numbers::{to_number, to_place},
    ordered_keys::OrderedKeys,
    table_kind::{TableColumn, TableKind},
    type_text::TypeText,
};

/// What the first row is called, which sums up all others.
const ALL_TYPES: &str = "All types";

/// What a table is about, of which its rows show a part in an order. A clone is cheap.
#[derive(Debug, Clone)]
pub(crate) enum TableContent {
    /// The running programs by the numbers of their processes.
    Programs(Arc<BTreeMap<u32, ProfiledProgram>>),
    /// The types of a snapshot.
    Types(KeptHeap),
    /// The objects of a type in a snapshot.
    Objects(KeptHeap, TypeNumber),
    /// How the types have changed from the first of two snapshots to the second.
    Comparison {
        /// The older snapshot.
        before: KeptHeap,
        /// The newer one.
        after: KeptHeap,
        /// The types.
        types: Arc<[TypeComparison]>,
    },
}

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
}

/// The rows of a table: those of its content that the filter lets through, in the order that the user chose. They are worked out in the background.
#[derive(Debug, Clone)]
pub(crate) struct TableRows {
    /// What the table is about.
    content: TableContent,
    /// The filter that the rows have passed.
    filter: NameFilter,
    /// The rows below the first one with the sum, by their numbers.
    order: OrderedKeys,
}

/// What rows are sorted by.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum SortKey {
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
            _ => None,
        }
    }
}

impl TableContent {
    /// Returns what the rows are.
    pub(crate) const fn kind(&self) -> TableKind {
        match self {
            Self::Programs(_) => TableKind::Programs,
            Self::Types(_) => TableKind::Types,
            Self::Objects(..) => TableKind::Objects,
            Self::Comparison { .. } => TableKind::Comparison,
        }
    }

    /// Returns whether the first row sums up all.
    const fn has_total(&self) -> bool {
        matches!(self, Self::Types(_) | Self::Comparison { .. })
    }

    /// Returns the key of the row with `number`.
    const fn key(&self, number: u32) -> RowKey {
        match self {
            Self::Programs(_) => RowKey::Program(number),
            Self::Types(_) => RowKey::Type(number),
            Self::Objects(..) => RowKey::Object(number),
            Self::Comparison { .. } => RowKey::Compared(number),
        }
    }

    /// Returns the rows that `filter` lets through in the order `sorting`. This takes long, so it runs in the background (MEMPROF-130).
    ///
    /// # Errors
    ///
    /// Returns a [`MemoryQueryError`] when `progress` was canceled or there is too little memory to sort the objects of a type.
    pub(crate) fn arrange(self, filter: NameFilter, sorting: ColumnSorting, progress: &AnalysisProgress) -> Result<TableRows, MemoryQueryError> {
        let column = self.kind().column(sorting.column).unwrap_or(TableColumn::Name);
        let numbers = match &self {
            Self::Objects(heap, kind) => arranged_objects(heap, *kind, (column, sorting.direction), &filter, progress)?,
            Self::Programs(programs) => self.arranged(programs.keys().copied(), (column, sorting.direction), &filter, progress)?,
            Self::Types(heap) => {
                let used = heap.type_totals().iter().zip(0_u32..).filter(|(total, _)| total.object_count > 0).map(|(_, number)| number);
                self.arranged(used, (column, sorting.direction), &filter, progress)?
            }
            Self::Comparison { types, .. } => self.arranged(0..to_number(types.len()), (column, sorting.direction), &filter, progress)?,
        };
        let order = OrderedKeys::new(numbers);
        if progress.is_canceled() { Err(HeapSnapshotError::Canceled.into()) } else { Ok(TableRows { content: self, filter, order }) }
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
        filter: &NameFilter,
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

    /// Returns what the row `key` is sorted by in `column`. What is not known yet counts as its nearest neighbor: the own size for the retained one.
    fn sort_key(&self, key: RowKey, column: TableColumn) -> SortKey {
        let number = |value: u64| SortKey::Number(i64::try_from(value).unwrap_or(i64::MAX));
        if let (RowKey::Program(process), TableColumn::Process) = (key, column) {
            return SortKey::Number(i64::from(process));
        }
        if let (Self::Programs(programs), RowKey::Program(process), TableColumn::Start) = (self, key, column) {
            let start = programs.get(&process).and_then(|program| program.start);
            let since = start.and_then(|time| time.duration_since(UNIX_EPOCH).ok()).and_then(|time| i64::try_from(time.as_nanos()).ok());
            return SortKey::Number(since.unwrap_or(i64::MIN));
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
        }
    }

    /// Returns what `filter` finds in the row `key`: the column and the parts of its text, or `None` when the row does not match (MEMPROF-062).
    fn find(&self, key: RowKey, filter: &NameFilter) -> Option<(TableColumn, Vec<Range<usize>>)> {
        if filter.is_empty() {
            return Some((TableColumn::Name, Vec::new()));
        }
        let in_text = |column| Some((column, filter.find(&self.value(key, column).text())?));
        match self {
            Self::Programs(_) => in_text(TableColumn::Name).or_else(|| in_text(TableColumn::Process)),
            Self::Objects(..) => in_text(TableColumn::Address),
            Self::Types(_) | Self::Comparison { .. } => {
                let CellValue::Type(text) = self.value(key, TableColumn::Name) else { return None };
                let in_namespace = || {
                    let behind = text.namespace_start();
                    let parts = filter.find(&text.namespace)?;
                    Some(parts.into_iter().map(|part| part.start.saturating_add(behind)..part.end.saturating_add(behind)).collect())
                };
                Some((TableColumn::Name, filter.find(&text.name).or_else(in_namespace)?))
            }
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
            (Self::Types(heap), RowKey::Total) => total_value(heap.total(), heap.held_bytes(), column),
            (Self::Types(heap), RowKey::Type(number)) => {
                let place = to_place(number);
                let total = heap.type_totals().get(place).copied().unwrap_or_default();
                let retained = heap.type_retained_sizes().and_then(|sizes| sizes.get(place)).copied();
                if column == TableColumn::Name { CellValue::Type(TypeText::of(heap, TypeNumber::new(number))) } else { total_value(total, retained, column) }
            }
            (Self::Objects(heap, kind), RowKey::Object(number)) => {
                let object = ObjectNumber::new(number);
                if column == TableColumn::Address {
                    CellValue::Text(heap.address_of(object).map_or_default(|address| format!("0x{address:X}")))
                } else if column == TableColumn::Bytes {
                    CellValue::Number(Some(heap.size_of(object)))
                } else if column == TableColumn::RetainedBytes {
                    CellValue::Number(heap.retained_size_of(object))
                } else {
                    CellValue::Type(TypeText::of(heap, *kind))
                }
            }
            (Self::Comparison { before, after, .. }, RowKey::Total) => {
                compared_value(&TypeComparison { type_before: None, type_after: None, before: before.total(), after: after.total() }, column)
            }
            (Self::Comparison { before, after, types }, RowKey::Compared(number)) => {
                let Some(row) = types.get(to_place(number)) else { return CellValue::Text(String::new()) };
                let named = || row.type_after.map(|kind| TypeText::of(after, kind)).or_else(|| Some(TypeText::of(before, row.type_before?)));
                if column == TableColumn::Name { named().map_or_else(|| CellValue::Text(String::new()), CellValue::Type) } else { compared_value(row, column) }
            }
            _ => CellValue::Text(String::new()),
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
            Self::Difference(difference) => {
                let digits = group_digits(&difference.unsigned_abs().to_string());
                match difference.cmp(&0) {
                    Ordering::Less => format!("-{digits}"),
                    Ordering::Equal => digits,
                    Ordering::Greater => format!("+{digits}"),
                }
            }
        }
    }

    /// Returns what automation reads: numbers as numbers, and null for one that is not known.
    fn state(&self) -> Value {
        match self {
            Self::Text(text) => json!(text),
            Self::Type(text) => json!(text.name),
            Self::Number(number) => json!(number),
            Self::Difference(difference) => json!(difference),
        }
    }
}

impl TableRows {
    /// Returns the rows of nothing.
    pub(crate) fn none() -> Self {
        Self { content: TableContent::Programs(Arc::default()), filter: NameFilter::default(), order: OrderedKeys::default() }
    }

    /// Returns what the table is about.
    pub(crate) const fn content(&self) -> &TableContent {
        &self.content
    }

    /// Returns how many rows there are without the one with the sum.
    pub(crate) fn found_count(&self) -> usize {
        self.order.len()
    }

    /// Returns whether the first row sums up all. Without any row there is nothing to sum up.
    fn has_total(&self) -> bool {
        self.content.has_total() && self.order.len() > 0
    }

    /// Returns what the row at `position` says in `column`.
    pub(crate) fn value_at(&self, position: usize, column: TableColumn) -> Option<CellValue> {
        Some(self.content.value(self.key_at(position)?, column))
    }

    /// Returns the parts of the text in `column` of the row at `position` that the filter has found.
    pub(crate) fn matches_at(&self, position: usize, column: TableColumn) -> Vec<Range<usize>> {
        let key = self.key_at(position).filter(|key| *key != RowKey::Total);
        let found = key.and_then(|known| self.content.find(known, &self.filter)).filter(|(place, _)| *place == column);
        found.map_or_default(|(_, parts)| parts)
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
        Some(Value::Object(state))
    }
}

impl ListRows for TableRows {
    type Key = RowKey;

    fn row_count(&self) -> usize {
        self.order.len().saturating_add(usize::from(self.has_total()))
    }

    fn key_at(&self, position: usize) -> Option<RowKey> {
        match (self.has_total(), position) {
            (true, 0) => Some(RowKey::Total),
            (true, _) => self.order.key_at(position.saturating_sub(1)).map(|number| self.content.key(number)),
            (false, _) => self.order.key_at(position).map(|number| self.content.key(number)),
        }
    }

    fn position(&self, key: RowKey) -> Option<usize> {
        let number = match key {
            RowKey::Total => return self.has_total().then_some(0),
            RowKey::Program(number) | RowKey::Type(number) | RowKey::Object(number) | RowKey::Compared(number) => number,
        };
        let place = self.order.place_of(number).filter(|_| self.content.key(number) == key)?;
        Some(place.saturating_add(usize::from(self.has_total())))
    }
}

/// Returns `order` when the smallest comes first, or the reverse.
const fn in_direction(order: Ordering, direction: SortDirection) -> Ordering {
    match direction {
        SortDirection::Up => order,
        SortDirection::Down => order.reverse(),
    }
}

/// Returns the objects of the type `kind` in `heap` whose address matches `filter`, sorted. While the retained sizes are not known, the own sizes take their
/// place.
///
/// # Errors
///
/// Returns a [`MemoryQueryError`] when `progress` was canceled or there is too little memory.
fn arranged_objects(
    heap: &KeptHeap,
    kind: TypeNumber,
    (column, direction): (TableColumn, SortDirection),
    filter: &NameFilter,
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
    let objects = heap.objects_of_type(kind, sorted_by, order, progress)?;
    let is_found =
        |object: &ObjectNumber| filter.is_empty() || heap.address_of(*object).is_some_and(|address| filter.find(&format!("0x{address:X}")).is_some());
    let mut found = room_for(objects.len())?;
    for object in objects {
        if progress.is_canceled() {
            return Err(HeapSnapshotError::Canceled.into());
        }
        if is_found(&object) {
            found.push(object.get());
        }
    }
    Ok(found)
}

/// Returns what a row with `total` and the retained size `retained` says in `column`.
fn total_value(total: TypeTotal, retained: Option<u64>, column: TableColumn) -> CellValue {
    match column {
        TableColumn::Objects => CellValue::Number(Some(total.object_count)),
        TableColumn::Bytes => CellValue::Number(Some(total.bytes)),
        TableColumn::RetainedBytes => CellValue::Number(retained),
        TableColumn::Name
        | TableColumn::Process
        | TableColumn::Start
        | TableColumn::Address
        | TableColumn::ObjectsBefore
        | TableColumn::ObjectsAfter
        | TableColumn::ObjectsDifference
        | TableColumn::BytesBefore
        | TableColumn::BytesAfter
        | TableColumn::BytesDifference => CellValue::Text(ALL_TYPES.to_owned()),
    }
}

/// Returns what the row `types` of a comparison says in a `column` with a number.
fn compared_value(types: &TypeComparison, column: TableColumn) -> CellValue {
    match column {
        TableColumn::ObjectsBefore => CellValue::Number(Some(types.before.object_count)),
        TableColumn::ObjectsAfter => CellValue::Number(Some(types.after.object_count)),
        TableColumn::ObjectsDifference => CellValue::Difference(types.object_difference()),
        TableColumn::BytesBefore => CellValue::Number(Some(types.before.bytes)),
        TableColumn::BytesAfter => CellValue::Number(Some(types.after.bytes)),
        TableColumn::BytesDifference => CellValue::Difference(types.byte_difference()),
        TableColumn::Name
        | TableColumn::Process
        | TableColumn::Start
        | TableColumn::Address
        | TableColumn::Objects
        | TableColumn::Bytes
        | TableColumn::RetainedBytes => CellValue::Text(ALL_TYPES.to_owned()),
    }
}
