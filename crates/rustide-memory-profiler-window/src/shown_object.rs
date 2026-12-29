//! The [`ShownObject`] type.

use std::{collections::BTreeMap, sync::Arc};

use rustide_heap_snapshot::{AnalysisProgress, HeapSnapshotError, HoldingPaths, ObjectNumber};
use rustide_user_interface::{StatePart, group_digits};
use rustide_workspace::{KeptHeap, MemoryQueryError};
use serde_json::{Value, json};

use crate::{
    background_work::BackgroundWork,
    holding_box::{HoldingBox, HoldingStretch},
    holding_picture::{HoldingPicture, OPENED_AT_ONCE, PictureSizes, StretchParts},
    holding_spot::HoldingSpot,
    numbers::exact_size_text,
    object_state::SHORT_TEXT_LENGTH,
    profiled_session::sentence,
    profiler_view::ProfilerView,
    root_text::RootText,
    type_text::TypeText,
};

/// What stands below the drawing of a snapshot without contents (MEMPROF-059, MEMPROF-112).
const FIELD_NOTE: &str = "The names of the fields along the arrows are missing, because the runtime does not tell them.";

/// What stands there when the names were not looked for, which they are only for the object that is open.
const EXAMPLE_NOTE: &str = "The names of the fields along the arrows are in What Holds It of the object.";

/// What stands in place of the drawing before the retained sizes are known (MEMPROF-034).
const WAITING: &str = "What holds the object is shown as soon as the retained sizes of the snapshot are worked out.";

/// What stands there while the paths are searched.
const WORKING: &str = "Rustide is looking for what holds the object...";

/// What stands there for an object that is in memory although nothing holds it.
const NOT_HELD: &str = "No root holds the object. The next garbage collection that looks at it can free it.";

/// One object that was opened, and what holds it (MEMPROF-056). The paths are found in the background.
#[derive(Debug)]
pub(crate) struct ShownObject {
    /// The heap that it is in.
    heap: KeptHeap,
    /// The object.
    object: ObjectNumber,
    /// What is known of the paths to its roots.
    holding: Holding,
    /// The selected box, or the row in place of those that are left out.
    selected: HoldingSpot,
    /// How many more boxes than at first are shown of a stretch, for those where the user asked for more.
    opened_counts: BTreeMap<HoldingStretch, usize>,
    /// Up to which character its text is shown when it is a string (MEMPROF-084).
    text_end: u64,
}

/// What is known of the paths to the roots of an object.
#[derive(Debug)]
enum Holding {
    /// The heap does not know yet what the search needs.
    Waiting,
    /// They are being searched.
    Searching(#[expect(dead_code, reason = "it is only held, and cancels the search when it is dropped")] BackgroundWork),
    /// They were found.
    Found(NamedPaths),
    /// They could not be found, for this reason.
    Failed(String),
}

/// The paths to the roots of an object with the names of the fields along them.
#[derive(Debug)]
pub(crate) struct NamedPaths {
    /// The paths.
    paths: HoldingPaths,
    /// For each object of the shared stretch and then of each way the name of the field through which it refers to the one before it. `None` when they were
    /// not looked for.
    fields: Option<Vec<Vec<Option<String>>>>,
}

/// Returns for each of `path` the name of the field through which it refers to the one before it, or the first one to `held`. A snapshot without contents has
/// no names. This can take long.
///
/// # Errors
///
/// Returns that `progress` was canceled.
pub(crate) fn field_names(
    heap: &KeptHeap,
    held: Option<ObjectNumber>,
    path: &[ObjectNumber],
    progress: &AnalysisProgress,
) -> Result<Vec<Option<String>>, MemoryQueryError> {
    if !heap.has_contents() {
        return Ok(Vec::new());
    }
    let mut before = held;
    let mut names = Vec::new();
    for holder in path {
        if progress.is_canceled() {
            return Err(HeapSnapshotError::Canceled.into());
        }
        names.push(before.and_then(|object| heap.reference_name(*holder, object)));
        before = Some(*holder);
    }
    Ok(names)
}

/// A search for the background.
#[derive(Debug)]
pub(crate) struct HoldingRequest {
    /// The heap.
    heap: KeptHeap,
    /// The object.
    object: ObjectNumber,
    /// The way to cancel it.
    pub(crate) progress: Arc<AnalysisProgress>,
}

impl HoldingRequest {
    /// Searches the paths. This takes long.
    ///
    /// # Errors
    ///
    /// Returns a [`MemoryQueryError`] when the search was canceled or the snapshot contradicts itself.
    pub(crate) fn search(&self) -> Result<NamedPaths, MemoryQueryError> {
        let paths = self.heap.what_holds(self.object, &self.progress)?;
        let mut fields = vec![field_names(&self.heap, None, &paths.shared, &self.progress)?];
        for way in &paths.ways {
            fields.push(field_names(&self.heap, paths.shared.last().copied(), way, &self.progress)?);
        }
        Ok(NamedPaths { paths, fields: Some(fields) })
    }
}

impl ShownObject {
    /// Creates the view of `object` in `heap`. The paths are searched once [`Self::request`] gives something to search.
    pub(crate) const fn new(heap: KeptHeap, object: ObjectNumber) -> Self {
        let selected = HoldingSpot::Object(HoldingBox::SUBJECT);
        Self { heap, object, holding: Holding::Waiting, selected, opened_counts: BTreeMap::new(), text_end: SHORT_TEXT_LENGTH }
    }

    /// Returns up to which character its text is shown when it is a string.
    pub(crate) const fn text_end(&self) -> u64 {
        self.text_end
    }

    /// Shows as many characters more as are shown at first.
    pub(crate) const fn show_more_text(&mut self) {
        self.text_end = self.text_end.saturating_add(SHORT_TEXT_LENGTH);
    }

    /// Creates the view of `object` in `heap` with `path`, the shortest one from it to a root, as the only way (MEMPROF-075).
    pub(crate) fn with_path(heap: KeptHeap, object: ObjectNumber, path: Vec<ObjectNumber>) -> Self {
        let is_held = path.last().and_then(|last| heap.roots_of(*last)).is_some_and(|roots| !roots.is_empty());
        // A way without objects leads from the end of the shared stretch to its root.
        let ways = if is_held { vec![Vec::new()] } else { Vec::new() };
        let paths = HoldingPaths { shared: path, ways, has_more: false };
        Self { holding: Holding::Found(NamedPaths { paths, fields: None }), ..Self::new(heap, object) }
    }

    /// Returns the object.
    pub(crate) const fn object(&self) -> ObjectNumber {
        self.object
    }

    /// Returns the heap that it is in.
    pub(crate) const fn heap(&self) -> &KeptHeap {
        &self.heap
    }

    /// Takes the heap as it is now, `heap`, if that is needed for the search.
    pub(crate) fn take_heap(&mut self, heap: &KeptHeap) {
        if matches!(self.holding, Holding::Waiting) {
            self.heap = heap.clone();
        }
    }

    /// Returns the search that is to be started now, if the paths are not known yet and the heap knows what it needs.
    pub(crate) fn request(&self) -> Option<HoldingRequest> {
        let can_search = matches!(self.holding, Holding::Waiting) && self.heap.type_retained_sizes().is_some();
        can_search.then(|| HoldingRequest { heap: self.heap.clone(), object: self.object, progress: Arc::default() })
    }

    /// Ends a search that goes on, because the object is not to be seen for now.
    pub(crate) fn rest(&mut self) {
        if matches!(self.holding, Holding::Searching(_)) {
            self.holding = Holding::Waiting;
        }
    }

    /// Takes note of the `search`.
    pub(crate) fn begin(&mut self, search: BackgroundWork) {
        self.holding = Holding::Searching(search);
    }

    /// Takes what the search has `found`.
    pub(crate) fn finish(&mut self, found: Result<NamedPaths, MemoryQueryError>) {
        self.holding = match found {
            Ok(paths) => Holding::Found(paths),
            Err(error) => Holding::Failed(sentence(&error)),
        };
    }

    /// Returns the paths, once they are found.
    const fn paths(&self) -> Option<&HoldingPaths> {
        match &self.holding {
            Holding::Found(found) => Some(&found.paths),
            Holding::Waiting | Holding::Searching(_) | Holding::Failed(_) => None,
        }
    }

    /// Returns the name of the field through which the object in the box `place` refers to the one above it, if that is known (MEMPROF-059).
    pub(crate) fn field_of(&self, place: HoldingBox) -> Option<&str> {
        let Holding::Found(found) = &self.holding else { return None };
        let stretch = match place.stretch {
            HoldingStretch::Shared => 0,
            HoldingStretch::Way(number) => number.saturating_add(1),
        };
        found.fields.as_ref()?.get(stretch)?.get(place.place)?.as_deref()
    }

    /// Returns what stands below the drawing: why the names of the fields are missing, if they are.
    pub(crate) fn note(&self) -> Option<&'static str> {
        match &self.holding {
            _ if !self.heap.has_contents() => Some(FIELD_NOTE),
            Holding::Found(NamedPaths { fields: None, .. }) => Some(EXAMPLE_NOTE),
            Holding::Waiting | Holding::Searching(_) | Holding::Found(_) | Holding::Failed(_) => None,
        }
    }

    /// Returns the objects of `stretch`, if there is one.
    fn objects_of(&self, stretch: HoldingStretch) -> Option<&[ObjectNumber]> {
        let paths = self.paths()?;
        match stretch {
            HoldingStretch::Shared => Some(&paths.shared),
            HoldingStretch::Way(place) => paths.ways.get(place).map(Vec::as_slice),
        }
    }

    /// Returns the object in the box `place`. The object itself is always there.
    pub(crate) fn object_in(&self, place: HoldingBox) -> Option<ObjectNumber> {
        if place == HoldingBox::SUBJECT {
            return Some(self.object);
        }
        self.objects_of(place.stretch)?.get(place.place).copied()
    }

    /// Returns the box that commands call `name`, with its object.
    ///
    /// # Errors
    ///
    /// Returns that there is none.
    pub(crate) fn find_box(&self, name: &str) -> Result<(HoldingBox, ObjectNumber), String> {
        let found = HoldingBox::from_text(name).and_then(|place| Some((place, self.object_in(place)?)));
        found.ok_or_else(|| format!("The drawing has no object {name}."))
    }

    /// Returns the selected box, or the row in place of those that are left out.
    pub(crate) const fn selected(&self) -> HoldingSpot {
        self.selected
    }

    /// Selects the box or the row that commands call `name` (MEMPROF-059, MEMPROF-069).
    ///
    /// # Errors
    ///
    /// Returns that there is none.
    pub(crate) fn select(&mut self, name: &str) -> Result<(), String> {
        self.selected = match HoldingSpot::from_text(name) {
            Some(HoldingSpot::LeftOut(stretch)) if self.left_out_of(stretch) > 0 => HoldingSpot::LeftOut(stretch),
            _ => HoldingSpot::Object(self.find_box(name)?.0),
        };
        Ok(())
    }

    /// Returns how many objects of `stretch` are left out.
    fn left_out_of(&self, stretch: HoldingStretch) -> usize {
        self.parts_of(stretch).map_or(0, |parts| parts.left_out)
    }

    /// Shows more boxes of the stretch that commands call `name`.
    ///
    /// # Errors
    ///
    /// Returns that there is no such stretch, or that all of its boxes are shown.
    pub(crate) fn show_left_out(&mut self, name: &str) -> Result<(), String> {
        let found = HoldingStretch::from_text(name).and_then(|stretch| Some((stretch, self.parts_of(stretch)?)));
        let (stretch, parts) = found.ok_or_else(|| format!("The drawing has no stretch {name}."))?;
        if parts.left_out == 0 {
            return Err("All objects of the stretch are shown.".to_owned());
        }
        let opened = self.opened_counts.entry(stretch).or_default();
        *opened = opened.saturating_add(OPENED_AT_ONCE);
        if self.selected == HoldingSpot::LeftOut(stretch) {
            // The selection stays where it is, which is at the first of those that are shown now.
            self.selected = HoldingSpot::Object(HoldingBox { stretch, place: parts.first_left_out() });
        }
        Ok(())
    }

    /// Returns which boxes of `stretch` are shown, if there is one.
    fn parts_of(&self, stretch: HoldingStretch) -> Option<StretchParts> {
        let opened_count = self.opened_counts.get(&stretch).copied().unwrap_or_default();
        Some(StretchParts::new(self.objects_of(stretch)?.len(), opened_count))
    }

    /// Returns the parts of all ways.
    fn way_parts(&self) -> Vec<StretchParts> {
        let count = self.paths().map_or(0, |paths| paths.ways.len());
        (0..count).filter_map(|place| self.parts_of(HoldingStretch::Way(place))).collect()
    }

    /// Returns the drawing with parts as large as `sizes` say, or `None` while there is a text in its place.
    pub(crate) fn picture(&self, sizes: PictureSizes) -> Option<HoldingPicture> {
        let ways = self.way_parts();
        if ways.is_empty() {
            return None;
        }
        Some(HoldingPicture::new(self.parts_of(HoldingStretch::Shared)?, ways, sizes))
    }

    /// Returns the line with the number of ways (MEMPROF-056, MEMPROF-057).
    pub(crate) fn ways_text(&self) -> Option<String> {
        let paths = self.paths()?;
        Some(match (paths.ways.len(), paths.has_more) {
            (0, _) => return None,
            (1, false) => "One way leads to a root.".to_owned(),
            (count, false) => format!("{count} ways lead to roots."),
            (count, true) => format!("{count} ways lead to roots. There are more."),
        })
    }

    /// Returns the text in place of the drawing (MEMPROF-034, MEMPROF-058).
    pub(crate) fn message(&self) -> Option<&str> {
        match &self.holding {
            Holding::Waiting => Some(WAITING),
            Holding::Searching(_) => Some(WORKING),
            Holding::Found(found) => found.paths.ways.is_empty().then_some(NOT_HELD),
            Holding::Failed(reason) => Some(reason),
        }
    }

    /// Returns the name of the type of `object`.
    pub(crate) fn type_text(&self, object: ObjectNumber) -> Option<TypeText> {
        self.heap.type_of(object).map(|number| TypeText::of(&self.heap, number))
    }

    /// Returns the address of `object` as it is written.
    pub(crate) fn address_text(&self, object: ObjectNumber) -> String {
        self.heap.address_of(object).map_or_default(|address| format!("0x{address:X}"))
    }

    /// Returns what the selected box is: the full name of its type, its address and its sizes, which `write` writes (MEMPROF-059), or for the row in place of
    /// others how many.
    pub(crate) fn selected_text(&self, write: fn(u64) -> String) -> Option<String> {
        let object = match self.selected {
            HoldingSpot::Object(place) => self.object_in(place)?,
            HoldingSpot::LeftOut(stretch) => {
                return Some(format!("{} objects are left out here. Enter shows more of them.", group_digits(&self.left_out_of(stretch).to_string())));
            }
        };
        let (type_text, address) = (self.type_text(object)?, self.address_text(object));
        let retained = self.heap.retained_size_of(object).map_or_default(|size| format!(", {} retained", write(size)));
        Some(format!("{} at {address}, {}{retained}", type_text.full_name, write(self.heap.size_of(object))))
    }

    /// Returns how the root at the end of the way at `place` is written.
    pub(crate) fn root_text(&self, place: usize) -> Option<RootText> {
        let way = self.objects_of(HoldingStretch::Way(place))?;
        // A way without objects means that a root holds the end of the shared stretch itself.
        let last = way.last().or_else(|| self.paths()?.shared.last())?;
        let roots = self.heap.roots_of(*last)?;
        Some(RootText::of(&self.heap, roots.first()?, roots.len().saturating_sub(1)))
    }

    /// Returns the object as the subject of the view.
    pub(crate) fn subject_state(&self, snapshot: Option<u64>) -> Value {
        json!({ "snapshot": snapshot, "type": self.type_text(self.object).map(|text| text.full_name), "address": self.address_text(self.object) })
    }

    /// Returns what a person sees of the drawing but its boxes (MEMPROF-141).
    pub(crate) fn state(&self) -> Value {
        let state = match self.holding {
            Holding::Waiting => "waiting",
            Holding::Searching(_) => "working",
            Holding::Found(_) => "found",
            Holding::Failed(_) => "failed",
        };
        let stretch_state = |stretch: HoldingStretch| {
            let parts = self.parts_of(stretch)?;
            Some(json!({ "stretch": stretch.text(), "objects": parts.object_count, "leftOut": parts.left_out }))
        };
        let way_count = self.paths().map_or(0, |paths| paths.ways.len());
        json!({
            "state": state,
            "message": self.message(),
            "shared": stretch_state(HoldingStretch::Shared),
            "ways": (0..way_count).filter_map(|place| stretch_state(HoldingStretch::Way(place))).collect::<Vec<_>>(),
            "waysText": self.ways_text(),
            "hasMoreWays": self.paths().is_some_and(|paths| paths.has_more),
            "selected": self.selected_text(exact_size_text),
            "note": self.note(),
        })
    }

    /// Returns `part` of all objects on the paths and their roots, from the object itself on (MEMPROF-141).
    pub(crate) fn rows_state(&self, part: StatePart) -> Value {
        let ways = self.paths().map_or(&[][..], |paths| &paths.ways);
        let shared_count = self.objects_of(HoldingStretch::Shared).map_or(1, <[ObjectNumber]>::len);
        let row_count = ways.iter().fold(shared_count, |sum, way| sum.saturating_add(way.len()).saturating_add(1));
        let positions = (0..row_count).skip(part.start()).take(part.count());
        let rows = part.read_items(positions.filter_map(|position| self.row_state(position, shared_count, ways)));
        let view = ProfilerView::WhatHoldsIt.name();
        json!({ "table": view, "rows": rows, "firstRow": part.start(), "rowCount": row_count, "selectedRow": self.selected.text() })
    }

    /// Returns the row at `position`, where the shared stretch has `shared_count` rows and `ways` follow, each with a row more for its root.
    fn row_state(&self, position: usize, shared_count: usize, ways: &[Vec<ObjectNumber>]) -> Option<Value> {
        let Some(mut place) = position.checked_sub(shared_count) else {
            return self.box_state(HoldingBox { stretch: HoldingStretch::Shared, place: position });
        };
        for (number, way) in ways.iter().enumerate() {
            let stretch = HoldingStretch::Way(number);
            if place < way.len() {
                return self.box_state(HoldingBox { stretch, place });
            }
            if place == way.len() {
                return Some(self.root_text(number)?.state(&format!("{}-root", stretch.text())));
            }
            place = place.checked_sub(way.len().saturating_add(1))?;
        }
        None
    }

    /// Returns the object in the box `place` as state. Only a snapshot with contents knows through which field it holds the one before (MEMPROF-112).
    fn box_state(&self, place: HoldingBox) -> Option<Value> {
        let object = self.object_in(place)?;
        let text = self.type_text(object)?;
        Some(json!({
            "row": place.text(),
            "name": text.name,
            "namespace": text.namespace,
            "full-name": text.full_name,
            "address": self.address_text(object),
            "bytes": self.heap.size_of(object),
            "retained-bytes": self.heap.retained_size_of(object),
            "field": self.field_of(place),
        }))
    }
}

#[cfg(test)]
#[path = "../tests/unit/shown_object.rs"]
mod tests;
