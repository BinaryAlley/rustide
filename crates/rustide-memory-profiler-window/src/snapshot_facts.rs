//! What the tile of a snapshot says, as values and as state (MEMPROF-030, MEMPROF-033, MEMPROF-034, MEMPROF-141).

use rustide_user_interface::group_digits;
use rustide_workspace::{KeptHeap, MemorySnapshot, MemorySnapshotError, MemorySnapshotProgress, MemorySnapshotStage, MemorySnapshotState};
use serde_json::{Value, json};

use crate::profiled_session::sentence;

/// The sizes of a snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SnapshotSizes {
    /// The bytes of the whole process, if the operating system tells them.
    pub(crate) process_bytes: Option<u64>,
    /// The bytes of the heap.
    pub(crate) heap_bytes: u64,
    /// The bytes of the objects in it.
    pub(crate) object_bytes: u64,
    /// How many objects there are.
    pub(crate) objects: u64,
}

/// By how much the sizes of a snapshot differ from those of the one before.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SizeChanges {
    /// The difference in the bytes of the process, if both are known.
    pub(crate) process_bytes: Option<i64>,
    /// The difference in the bytes of the heap.
    pub(crate) heap_bytes: i64,
    /// The difference in the bytes of the objects.
    pub(crate) object_bytes: i64,
    /// The difference in the number of objects.
    pub(crate) objects: i64,
}

/// What the user does with a snapshot in the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SnapshotMarks {
    /// Whether its box is checked, for a comparison.
    pub(crate) is_chosen: bool,
    /// Whether its name is being changed.
    pub(crate) is_renaming: bool,
    /// Whether its tile is selected.
    pub(crate) is_selected: bool,
}

impl SnapshotSizes {
    /// Returns the sizes of `snapshot` as soon as it can be opened.
    pub(crate) fn of(snapshot: &MemorySnapshot) -> Option<Self> {
        let heap = snapshot.heap()?;
        let total = heap.total();
        Some(Self { process_bytes: snapshot.process_bytes(), heap_bytes: heap.heap_bytes(), object_bytes: total.bytes, objects: total.object_count })
    }

    /// Returns by how much they differ from `before`.
    pub(crate) fn since(self, before: Self) -> SizeChanges {
        SizeChanges {
            process_bytes: self.process_bytes.zip(before.process_bytes).map(|(now, then)| difference(now, then)),
            heap_bytes: difference(self.heap_bytes, before.heap_bytes),
            object_bytes: difference(self.object_bytes, before.object_bytes),
            objects: difference(self.objects, before.objects),
        }
    }
}

/// Returns `now` less `then`, or the nearest number that can be written.
fn difference(now: u64, then: u64) -> i64 {
    now.checked_signed_diff(then).unwrap_or(if now > then { i64::MAX } else { i64::MIN })
}

/// Returns the sizes of the last of `snapshots` before the one at `place` that has any.
pub(crate) fn sizes_before(snapshots: &[MemorySnapshot], place: usize) -> Option<SnapshotSizes> {
    snapshots.iter().take(place).rev().find_map(SnapshotSizes::of)
}

/// Returns how far the work on a snapshot is, as `progress` tells.
pub(crate) fn progress_text(progress: &MemorySnapshotProgress) -> String {
    let share = progress.done.saturating_mul(100).checked_div(progress.total);
    let percent = share.map_or_default(|part| format!(" ({}%)", part.min(100)));
    let step = match progress.stage {
        MemorySnapshotStage::Starting => "Asking the program for its objects".to_owned(),
        MemorySnapshotStage::Collecting => "The program collects its garbage".to_owned(),
        MemorySnapshotStage::Telling => format!("The program stands still and tells its objects: {} so far", group_digits(&progress.object_count.to_string())),
        MemorySnapshotStage::WritingDump => "The program stands still while its memory is written to a file".to_owned(),
        MemorySnapshotStage::ReadingDump => format!("Reading the memory of the program: {} objects so far", group_digits(&progress.object_count.to_string())),
        MemorySnapshotStage::ReadingObjects => format!("Reading the objects{percent}"),
        MemorySnapshotStage::CountingTypes => format!("Counting the types{percent}"),
        MemorySnapshotStage::LinkingObjects => format!("Linking the objects{percent}"),
        MemorySnapshotStage::FindingHolders => format!("Working out what holds the objects{percent}"),
        MemorySnapshotStage::WritingFile => "Writing the snapshot to its file".to_owned(),
    };
    format!("{step}, {} s", progress.elapsed.as_secs())
}

/// Returns what is wrong with `snapshot`, if anything is (MEMPROF-036, MEMPROF-107, MEMPROF-125).
pub(crate) fn problem_text(snapshot: &MemorySnapshot) -> Option<String> {
    match snapshot.state() {
        MemorySnapshotState::Working | MemorySnapshotState::Complete => None,
        MemorySnapshotState::WithoutRetainedSizes { missing } => Some(missing_text(*missing, snapshot.attempt_error())),
        MemorySnapshotState::Failed(error) => Some(sentence(error)),
    }
}

/// Returns why there are no retained sizes: `missing` bytes were not free, and when somebody has tried it all the same, `attempt_error` says why that has
/// failed.
fn missing_text(missing: u64, attempt_error: Option<&MemorySnapshotError>) -> String {
    let megabytes = group_digits(&missing.div_ceil(1024 * 1024).to_string());
    let text = format!("Too little memory is free to work out the retained sizes: {megabytes} MB more are needed.");
    match attempt_error {
        None => text,
        Some(error) => format!("{text} Trying it all the same has failed. {}", sentence(error)),
    }
}

/// Returns how long the program stood still for `snapshot`, once that is known (MEMPROF-033).
pub(crate) fn standstill_text(snapshot: &MemorySnapshot) -> Option<String> {
    let time = snapshot.standstill()?;
    let text = if time.as_secs() < 1 { format!("{} ms", time.as_millis()) } else { format!("{:.1} s", time.as_secs_f64()) };
    Some(format!("The program stood still for {text}."))
}

/// Returns how many references of `snapshot` were left out because they lead to no object, if there are any (MEMPROF-124).
pub(crate) fn left_out_text(snapshot: &MemorySnapshot) -> Option<String> {
    let count = snapshot.heap()?.unknown_address_count().filter(|count| *count > 0)?;
    Some(format!("{} references that lead to no object are left out.", group_digits(&count.to_string())))
}

/// Returns `snapshot` as state, compared with the sizes `before` it.
pub(crate) fn snapshot_state(snapshot: &MemorySnapshot, before: Option<SnapshotSizes>, marks: SnapshotMarks) -> Value {
    let sizes = SnapshotSizes::of(snapshot);
    let changes = sizes.zip(before).map(|(now, then)| now.since(then));
    let state = match snapshot.state() {
        MemorySnapshotState::Working => "working",
        MemorySnapshotState::Complete => "complete",
        MemorySnapshotState::WithoutRetainedSizes { .. } => "withoutRetainedSizes",
        MemorySnapshotState::Failed(_) => "failed",
    };
    json!({
        "snapshot": snapshot.id().get(),
        "name": snapshot.name(),
        "state": state,
        "canOpen": sizes.is_some(),
        "canRetry": state == "failed",
        "progress": snapshot.progress().map(|progress| json!({
            "stage": stage_name(progress.stage),
            "text": progress_text(&progress),
            "objects": progress.object_count,
            "done": progress.done,
            "total": progress.total,
        })),
        "problem": problem_text(snapshot),
        "isInFile": snapshot.is_in_file(),
        "notKeptBecause": snapshot.storage_error().map(|error| sentence(error)),
        "standstill": standstill_text(snapshot),
        "leftOut": left_out_text(snapshot),
        "hasContents": snapshot.heap().map(KeptHeap::has_contents),
        "missingContentBytes": snapshot.heap().and_then(KeptHeap::missing_bytes),
        "sizes": sizes.map(|known| json!({
            "processBytes": known.process_bytes,
            "heapBytes": known.heap_bytes,
            "objectBytes": known.object_bytes,
            "objects": known.objects,
        })),
        "changes": changes.map(|known| json!({
            "processBytes": known.process_bytes,
            "heapBytes": known.heap_bytes,
            "objectBytes": known.object_bytes,
            "objects": known.objects,
        })),
        "isChosen": marks.is_chosen,
        "isRenaming": marks.is_renaming,
        "isSelected": marks.is_selected,
    })
}

/// Returns what the state calls `stage`.
const fn stage_name(stage: MemorySnapshotStage) -> &'static str {
    match stage {
        MemorySnapshotStage::Starting => "starting",
        MemorySnapshotStage::Collecting => "collecting",
        MemorySnapshotStage::Telling => "telling",
        MemorySnapshotStage::WritingDump => "writingDump",
        MemorySnapshotStage::ReadingDump => "readingDump",
        MemorySnapshotStage::ReadingObjects => "readingObjects",
        MemorySnapshotStage::CountingTypes => "countingTypes",
        MemorySnapshotStage::LinkingObjects => "linkingObjects",
        MemorySnapshotStage::FindingHolders => "findingHolders",
        MemorySnapshotStage::WritingFile => "writingFile",
    }
}

#[cfg(test)]
#[path = "../tests/unit/snapshot_facts.rs"]
mod tests;
