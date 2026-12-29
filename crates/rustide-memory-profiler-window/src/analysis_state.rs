//! What a document tells about itself: the line above the view, and its state for automation (MEMPROF-003, MEMPROF-141).

use rustide_user_interface::{ListRows as _, StatePart, group_digits, share_number};
use rustide_workspace::{MemoryComparisonState, MemorySnapshotId};
use serde_json::{Value, json};

use crate::{
    memory_analysis::{MemoryAnalysis, NO_SESSION},
    numbers::exact_size_text,
    profiled_session::{ProfiledSession, sentence},
    profiler_view::ProfilerView,
    program_list::ProgramList,
    shown_examples::ShownExamples,
    shown_object::ShownObject,
    shown_overview::ShownOverview,
    shown_table::ShownTable,
    snapshot_comparison::ChosenBars,
    snapshot_facts::{SnapshotMarks, sizes_before, snapshot_state},
    table_content::TableContent,
    table_kind::TableKind,
    table_menu::TableMenu,
    table_rows::RowKey,
    trail::TrailDirection,
    trail_block::{Subject, TrailBlock},
    type_text::TypeText,
};

/// Why the column Field is empty in a snapshot without contents (MEMPROF-112), behind another sentence.
const NO_FIELD_NAMES: &str = " The names of the fields are missing, because the runtime does not tell them.";

impl MemoryAnalysis {
    /// Returns the name of the snapshot `id`.
    fn snapshot_name(&self, id: MemorySnapshotId) -> String {
        self.snapshot(id).map_or_default(|known| known.name().to_owned())
    }

    /// Returns what the block `block` of the trail is called: a snapshot by its present name, and anything else by how the user came to it.
    pub(crate) fn block_name(&self, block: &TrailBlock) -> String {
        match &block.subject {
            Subject::Comparison([before, after]) => format!("{} and {}", self.snapshot_name(*before), self.snapshot_name(*after)),
            Subject::Set { snapshot, set, .. } if set.is_all() => self.snapshot_name(*snapshot),
            Subject::Programs | Subject::Set { .. } | Subject::Object { .. } => block.text.clone(),
        }
    }

    /// Returns what the view shows, in one line (MEMPROF-003, MEMPROF-051).
    pub(crate) fn line(&self) -> Option<String> {
        self.session.as_ref()?;
        let Some(block) = self.trail.present() else {
            return Some(if self.snapshots().is_empty() {
                "Take a snapshot to see which objects are in the memory of the program.".to_owned()
            } else {
                "Click the name of a snapshot to see what is in it, or check the boxes of two to compare them.".to_owned()
            });
        };
        let name = block.subject.snapshot().map_or_default(|id| self.snapshot_name(id));
        match (&block.subject, block.view) {
            (Subject::Programs, _) => None,
            (Subject::Comparison(_), _) => self.comparison_line(),
            (Subject::Object { .. }, view) => self.object_line(view, &name),
            (Subject::Set { set, kind, .. }, view) => Some(set_line((view, *kind), block, set.is_all(), &name)),
        }
    }

    /// Returns the line of the comparison.
    fn comparison_line(&self) -> Option<String> {
        let comparison = self.comparison()?;
        let (before, after) = (self.snapshot_name(comparison.before()), self.snapshot_name(comparison.after()));
        Some(match comparison.state() {
            MemoryComparisonState::Working => format!("{before} and {after} are being compared..."),
            MemoryComparisonState::Finished(_) => match comparison.objects() {
                Some(Err(reason)) => format!("What has changed from {before} to {after}, by type. {}", sentence(reason)),
                Some(Ok(_)) => format!("Which objects have survived from {before} to {after}, which are new and which are dead."),
                None => format!("What has changed from {before} to {after}, by type."),
            },
            MemoryComparisonState::Failed(error) => format!("{before} and {after} could not be compared. {}", sentence(error)),
        })
    }

    /// Returns the line of `view` of the present object, which is in the snapshot called `name`.
    fn object_line(&self, view: ProfilerView, name: &str) -> Option<String> {
        let shown = self.object()?;
        let type_name = shown.type_text(shown.object()).map_or_default(|text| text.full_name);
        let object = format!("the object {} of the type {type_name}", shown.address_text(shown.object()));
        let missing = if shown.heap().has_contents() { "" } else { NO_FIELD_NAMES };
        Some(match view {
            ProfilerView::Table(TableKind::RefersTo) => format!("What {object} refers to in {name}.{missing}"),
            ProfilerView::Table(TableKind::ReferredToBy) => format!("What refers to {object} in {name}.{missing}"),
            ProfilerView::Table(TableKind::PathSteps) => {
                let found = self.path_place().map_or_default(|(place, count)| {
                    let digits = |value: usize| group_digits(&value.to_string());
                    format!("Path {} of {}. ", digits(place.saturating_add(1)), digits(count))
                });
                format!("{found}A shortest way from {object} to a root in {name}, one for each object that a root holds.{missing}")
            }
            ProfilerView::Table(TableKind::MergedPaths) => format!("All shortest ways from {object} to the roots in {name}, merged where they meet."),
            ProfilerView::Overview | ProfilerView::Table(_) | ProfilerView::WhatHoldsIt => format!("What holds {object} in {name}."),
        })
    }

    /// Returns which path is in view and how many there are, once that is known and there are any.
    pub(crate) fn path_place(&self) -> Option<(usize, usize)> {
        let TableContent::Path(steps) = self.table()?.content() else { return None };
        Some((steps.place, steps.path_count().filter(|count| *count > 0)?))
    }

    /// Returns what the view is about as state (MEMPROF-141).
    fn subject_state(&self) -> Value {
        let Some(block) = self.trail.present() else { return Value::Null };
        match &block.subject {
            Subject::Programs => Value::Null,
            Subject::Comparison([before, after]) => json!({ "before": before.get(), "after": after.get() }),
            Subject::Object { snapshot, .. } => self.object().map_or(Value::Null, |object| object.subject_state(Some(snapshot.get()))),
            Subject::Set { snapshot, set, kind } => {
                let heap = self.open_heap(*snapshot).ok();
                match heap.zip(*kind) {
                    Some((known, number)) => json!({ "snapshot": snapshot.get(), "type": TypeText::of(&known, number).full_name }),
                    None if set.is_all() => json!({ "snapshot": snapshot.get() }),
                    None => json!({ "snapshot": snapshot.get(), "set": block.text }),
                }
            }
        }
    }

    /// Returns the blocks of the trail as state (MEMPROF-060). Before there is a session there is none.
    fn trail_state(&self) -> Value {
        if self.session.is_none() {
            return json!([]);
        }
        let present = self.trail.present_id();
        let blocks = self.trail.shown().map(|(id, block)| {
            json!({
                "block": id,
                "name": self.block_name(block),
                "size": block.size_line(exact_size_text),
                "objects": block.total.map(|total| total.object_count),
                "bytes": block.total.map(|total| total.bytes),
                "view": block.view.name(),
                "isPresent": present == Some(id),
                // The blocks are numbered in the order in which they were opened.
                "isBelowPresent": present.is_none_or(|other| id > other),
            })
        });
        blocks.collect()
    }

    /// Returns the snapshots as state.
    fn snapshots_state(&self) -> Value {
        let snapshots = self.snapshots();
        let states = snapshots.iter().enumerate().map(|(place, snapshot)| {
            let id = snapshot.id();
            let marks = SnapshotMarks { is_chosen: self.is_chosen(id), is_renaming: self.renaming == Some(id), is_selected: self.selected == Some(id) };
            snapshot_state(snapshot, sizes_before(snapshots, place), marks)
        });
        states.collect()
    }

    /// Returns the comparison as state.
    fn comparison_state(&self) -> Value {
        let Some(comparison) = self.comparison() else { return Value::Null };
        let (state, problem) = match comparison.state() {
            MemoryComparisonState::Working => ("working", None),
            MemoryComparisonState::Finished(_) => ("finished", None),
            MemoryComparisonState::Failed(error) => ("failed", Some(sentence(error))),
        };
        let objects = comparison.objects();
        let sums = comparison.object_sums();
        json!({
            "before": comparison.before().get(),
            "after": comparison.after().get(),
            "state": state,
            "problem": problem,
            "isByObject": objects.map(|known| known.is_ok()),
            "byTypeBecause": objects.and_then(Result::err).map(|reason| sentence(reason)),
            "survivedBytes": sums.map(|known| known.survived_bytes),
            "newBytes": sums.map(|known| known.new_bytes),
            "deadBytes": sums.map(|known| known.dead_bytes),
        })
    }

    /// Returns what a person sees of the document but the rows of its table (MEMPROF-141).
    pub(crate) fn state(&self) -> Value {
        let refusal = self.session.as_ref().map(ProfiledSession::take_refusal);
        json!({
            "document": self.path.to_string_lossy(),
            "title": self.title(),
            "message": self.session.is_none().then_some(NO_SESSION),
            "programs": self.programs.as_ref().map(ProgramList::state),
            "session": self.session.as_ref().map(ProfiledSession::state),
            "takeSnapshot": refusal.map(|reason| json!({ "isEnabled": reason.is_none(), "reason": reason })),
            "snapshots": self.snapshots_state(),
            "choice": ChosenBars::of(self).map(|bars| bars.state()),
            "comparison": self.comparison_state(),
            "snapshotsShare": share_number(self.snapshots_share),
            "trail": self.trail_state(),
            "canGoBack": self.session.is_some() && self.trail.can_move(TrailDirection::Back),
            "canGoForward": self.session.is_some() && self.trail.can_move(TrailDirection::Forward),
            "isPageShown": self.is_page_shown(),
            "view": self.view().map(ProfilerView::name),
            "subject": self.subject_state(),
            "line": self.line(),
            "isOpening": self.opening.is_some(),
            "notice": self.notice,
            "menu": self.menu.map(TableMenu::name),
            "overview": self.overview().map(ShownOverview::state),
            "path": self.path_place().map(|(place, count)| json!({ "place": place, "count": count })),
            "chart": self.chart_state(),
            "examples": self.examples().map(ShownExamples::state),
            "viewShare": self.shown_share().map(share_number),
            "table": self.table().map(ShownTable::state),
            "holding": self.shown_object().map(ShownObject::state),
        })
    }

    /// Returns the left side's part of the width of a view with two sides.
    fn shown_share(&self) -> Option<f32> {
        let Some(ProfilerView::Table(kind @ (TableKind::Dominators | TableKind::Similar))) = self.view() else { return None };
        Some(self.view_share(kind))
    }

    /// Returns the present object while What Holds It is in view.
    fn shown_object(&self) -> Option<&ShownObject> {
        self.object().filter(|_| self.view() == Some(ProfilerView::WhatHoldsIt))
    }

    /// Returns `part` of the rows of the table in view, or of the paths in What Holds It (MEMPROF-141). `withheld` is what an agent is told that may not read
    /// the texts in the memory of a program: it gets neither these nor the rows of a filter that has looked through them (MEMPROF-144).
    pub(crate) fn rows_state(&self, part: StatePart, withheld: Option<&str>) -> Value {
        if let Some(object) = self.shown_object() {
            return object.rows_state(part);
        }
        let Some(table) = self.table() else { return Value::Null };
        let kind = table.kind().name();
        if let Some(reason) = withheld.filter(|_| table.tells_texts()) {
            return json!({ "table": kind, "withheld": reason });
        }
        let rows = table.rows();
        let row_state = |position| {
            let mut state = rows.state_at(position)?;
            if let (Value::Object(fields), Some(text), None) = (&mut state, rows.text_at(position), withheld) {
                fields.insert("text".to_owned(), text.into());
            }
            Some(state)
        };
        let positions = (0..rows.row_count()).skip(part.start()).take(part.count());
        let shown = part.read_items(positions.filter_map(row_state));
        let selected = table.selected().map(RowKey::text);
        let mut state = json!({ "table": kind, "rows": shown, "firstRow": part.start(), "rowCount": rows.row_count(), "selectedRow": selected });
        if let (Value::Object(fields), Some(reason), true) = (&mut state, withheld, table.has_texts()) {
            fields.insert("texts".to_owned(), json!({ "withheld": reason }));
        }
        state
    }
}

/// Returns the line of the view and type in `shown` of the set in `block`, which is the whole snapshot called `name` when it `is_all`.
fn set_line(shown: (ProfilerView, Option<rustide_heap_snapshot::TypeNumber>), block: &TrailBlock, is_all: bool, name: &str) -> String {
    let text = &block.text;
    match shown {
        (ProfilerView::Table(TableKind::Types), _) if is_all => format!(
            "All objects of {name} by type. Retained Bytes is at least what would be freed if all objects of the type were gone: what several of them hold only together is not counted."
        ),
        (ProfilerView::Table(TableKind::Types), _) => format!("{text}: these objects of {name} by type."),
        (ProfilerView::Table(TableKind::Objects), Some(_)) => {
            let type_name = text.split_once(": ").map_or(text.as_str(), |(_, type_name)| type_name);
            format!("The objects of the type {type_name} in {name}.")
        }
        (ProfilerView::Table(TableKind::Objects), None) if is_all => format!("All objects of {name}."),
        (ProfilerView::Table(TableKind::Objects), None) => format!("{text}: these objects of {name}."),
        (ProfilerView::Table(TableKind::Generations), _) => {
            let objects = if is_all { format!("the objects of {name}") } else { format!("these objects of {name} ({text})") };
            format!("In which parts of the heap {objects} are. Few are left in generation 0, because the program collects its garbage before a snapshot.")
        }
        (ProfilerView::Table(TableKind::Dominators), _) if is_all => {
            format!("What each object of {name} holds alone. Everything below a row would be freed with it.")
        }
        (ProfilerView::Table(TableKind::Dominators), _) => {
            format!("{text}: what holds these objects of {name} alone. Only these are counted, and only what leads to them is listed.")
        }
        (ProfilerView::Table(TableKind::Similar), _) => {
            let objects = if is_all { format!("The objects of {name}") } else { format!("{text}: these objects of {name}") };
            format!("{objects} in groups of one type that is held in the same way.")
        }
        _ => format!("What stands out in {name}."),
    }
}
