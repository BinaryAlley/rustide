//! The [`MergeResult`] type: what is decided about each block of a merge, and the one history of clicks and typing (MERGEEDITOR-030 to MERGEEDITOR-053).

use std::{mem, ops::Range, sync::Arc};

use gpui::SharedString;
use rustide_editor::StepId;
use rustide_text::{ByteOffset, LineEnding, LineIndex, LineMerge, MergeBlock, MergeBlockKind, MergeSide, TextEdit, TextSnapshot};

use crate::{BlockChoice, BlockDirection, ResultPlace, TakenSides, segment_lengths::SegmentLengths};

/// How the box in the heading of a side looks (MERGEEDITOR-037).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeadingBox {
    /// No conflict is taken from the side.
    Empty,
    /// Some are.
    Partial,
    /// All are.
    Ticked,
}

impl HeadingBox {
    /// Returns the name that the state has for it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Empty => "none",
            Self::Partial => "some",
            Self::Ticked => "all",
        }
    }
}

/// What is known of a stretch of the result: unchanged lines, or a block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SegmentState {
    /// Which sides are taken. Nothing in unchanged lines.
    pub taken: TakenSides,
    /// Whether nobody has decided yet. Only a conflict can be open.
    pub is_open: bool,
    /// Whether somebody has written in it since it was last filled.
    pub is_edited: bool,
    /// How many bytes at its start and at its end nobody has touched, once somebody has written in it.
    pub untouched: Option<(usize, usize)>,
}

impl SegmentState {
    /// Returns the state after the `length` bytes of the stretch were changed between `start` and `end`.
    fn written(self, (start, end): (usize, usize), length: usize) -> Self {
        let (above, below) = self.untouched.unwrap_or((length, length));
        let untouched = (above.min(start), below.min(length.saturating_sub(end)));
        Self { is_open: false, is_edited: true, untouched: Some(untouched), ..self }
    }
}

/// How a stretch was before a step and is after it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SegmentChange {
    /// The stretch.
    segment: usize,
    /// What was known of it before, and its length.
    before: (SegmentState, usize),
    /// What is known of it after, and its length.
    after: (SegmentState, usize),
}

/// A step of the history.
#[derive(Debug, Clone)]
struct MergeStep {
    /// The step in the history of the text, or `None` when the text did not change.
    text_step: Option<StepId>,
    /// What it is called.
    name: SharedString,
    /// The stretches that it changed.
    changes: Vec<SegmentChange>,
}

/// What a click will do, until the text has changed.
#[derive(Debug)]
pub struct PlannedClick {
    /// What the step is called.
    name: SharedString,
    /// The edits of the text, in order.
    edits: Vec<TextEdit>,
    /// The first block that changes.
    first_block: usize,
    /// The stretches that change.
    changes: Vec<SegmentChange>,
}

impl PlannedClick {
    /// Returns what the step is called.
    pub const fn name(&self) -> &SharedString {
        &self.name
    }

    /// Returns the edits of the text, in order.
    pub fn edits(&self) -> &[TextEdit] {
        &self.edits
    }

    /// Returns the first block that changes.
    pub const fn first_block(&self) -> usize {
        self.first_block
    }
}

/// The steps that are undone or redone next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StepsToTake {
    /// How many there are.
    pub count: usize,
    /// How many of them are steps of the text.
    pub text_count: usize,
}

/// What is decided about each block of a merge. The text itself is that of an editor: this knows how long each stretch of it is, tells how to change it, and
/// follows what somebody writes in it.
#[derive(Debug)]
pub struct MergeResult {
    /// Both versions with the common text.
    merge: Arc<LineMerge>,
    /// The unchanged lines and the blocks in turn: the block `n` is the stretch `2 * n + 1`.
    segments: Vec<SegmentState>,
    /// How long each of them is in the text.
    lengths: SegmentLengths,
    /// Grows whenever other lines are taken or written, so that the texts are to be laid out anew. Typing on where something was written changes nothing here.
    layout_version: u64,
    /// How many conflicts there are.
    conflict_count: usize,
    /// How many of them are open.
    open_count: usize,
    /// How many of them are taken from the incoming side.
    incoming_count: usize,
    /// How many of them are taken from the current side.
    current_count: usize,
    /// The steps that can be undone, the newest last.
    undone_next: Vec<MergeStep>,
    /// The steps that can be redone, the one undone last at the end.
    redone_next: Vec<MergeStep>,
}

impl MergeResult {
    /// Returns the result of `merge` before anything is decided, with its text: the common one, in which the differences that are no conflict are merged
    /// (MERGEEDITOR-013). It takes the longer the longer the text is, so it belongs on a background thread.
    pub fn new(merge: Arc<LineMerge>) -> (Self, String) {
        let count = merge.blocks().len();
        let mut text = merge.unchanged_text(0);
        let mut lengths = Vec::with_capacity(count.saturating_mul(2).saturating_add(1));
        let mut segments = Vec::with_capacity(lengths.capacity());
        let unchanged = SegmentState { taken: TakenSides::Nothing, is_open: false, is_edited: false, untouched: None };
        lengths.push(text.len());
        segments.push(unchanged);
        for (index, block) in merge.blocks().iter().enumerate() {
            let taken = match block.kind {
                MergeBlockKind::Conflict => TakenSides::Nothing,
                MergeBlockKind::Incoming | MergeBlockKind::Both => TakenSides::One(MergeSide::Incoming),
                MergeBlockKind::Current => TakenSides::One(MergeSide::Current),
            };
            segments.push(SegmentState { taken, is_open: block.kind == MergeBlockKind::Conflict, ..unchanged });
            segments.push(unchanged);
            for piece in [taken_text(&merge, block, taken), merge.unchanged_text(index.saturating_add(1))] {
                lengths.push(piece.len());
                text.push_str(&piece);
            }
        }
        let conflict_count = merge.blocks().iter().filter(|block| block.kind == MergeBlockKind::Conflict).count();
        let result = Self {
            merge,
            segments,
            lengths: SegmentLengths::new(lengths),
            layout_version: 0,
            conflict_count,
            open_count: conflict_count,
            incoming_count: 0,
            current_count: 0,
            undone_next: Vec::new(),
            redone_next: Vec::new(),
        };
        (result, text)
    }

    /// Returns both versions with the common text.
    pub fn merge(&self) -> &LineMerge {
        &self.merge
    }

    /// Returns a number that is another one whenever other lines are taken or written than before. The count of the lines can change without that.
    pub const fn layout_version(&self) -> u64 {
        self.layout_version
    }

    /// Returns what is known of the block `index`.
    pub fn state(&self, index: usize) -> Option<SegmentState> {
        self.segments.get(segment_of(index)).copied()
    }

    /// Returns whether somebody has written in the unchanged lines above the block `index`, or below the last one (MERGEEDITOR-042).
    pub fn has_edit_above(&self, index: usize) -> bool {
        self.segments.get(index.saturating_mul(2)).is_some_and(|segment| segment.is_edited)
    }

    /// Returns the part of the text that was written there, from the first byte that somebody has touched to the last one, or `None` when nobody has. It is
    /// empty where something was only removed.
    pub fn edited_above(&self, index: usize) -> Option<Range<ByteOffset>> {
        let segment = index.saturating_mul(2);
        let (above, below) = self.segments.get(segment)?.untouched?;
        let start = self.lengths.start(segment);
        let first = start.saturating_add(above);
        let end = start.saturating_add(self.lengths.length(segment)).saturating_sub(below).max(first);
        Some(ByteOffset::new(first)..ByteOffset::new(end))
    }

    /// Returns the lines that the block `index` has in `text`, which is that of the result.
    pub fn lines(&self, index: usize, text: &TextSnapshot) -> Range<LineIndex> {
        let range = self.range(index);
        let (start, end) = (text.line_of(range.start), text.position_of(range.end));
        let is_inside_line = end.offset_in_line.get() > 0 && range.start != range.end;
        start..if is_inside_line { LineIndex::new(end.line.get().saturating_add(1)) } else { end.line }
    }

    /// Returns where the block `index` is in the text of the result.
    pub fn range(&self, index: usize) -> Range<ByteOffset> {
        let segment = segment_of(index);
        let start = self.lengths.start(segment);
        ByteOffset::new(start)..ByteOffset::new(start.saturating_add(self.lengths.length(segment)))
    }

    /// Returns how many conflicts there are.
    pub const fn conflict_count(&self) -> usize {
        self.conflict_count
    }

    /// Returns how many conflicts are open.
    pub const fn open_count(&self) -> usize {
        self.open_count
    }

    /// Returns how many blocks of `kind` there are.
    pub fn count_of(&self, kind: MergeBlockKind) -> usize {
        self.merge.blocks().iter().filter(|block| block.kind == kind).count()
    }

    /// Returns how the box in the heading of `side` looks.
    pub const fn heading(&self, side: MergeSide) -> HeadingBox {
        let count = match side {
            MergeSide::Incoming => self.incoming_count,
            MergeSide::Current => self.current_count,
        };
        if count == 0 {
            HeadingBox::Empty
        } else if count == self.conflict_count {
            HeadingBox::Ticked
        } else {
            HeadingBox::Partial
        }
    }

    /// Returns where `offset` of the text is.
    pub fn place_at(&self, offset: ByteOffset) -> ResultPlace {
        let segment = self.lengths.at(offset.get());
        if segment.is_multiple_of(2) { ResultPlace::AboveBlock(segment / 2) } else { ResultPlace::InBlock(segment / 2) }
    }

    /// Returns the next of the `chosen` blocks from `place` in `direction`, or `None` beyond the last one (MERGEEDITOR-050).
    pub fn neighbor(&self, place: ResultPlace, direction: BlockDirection, chosen: BlockChoice) -> Option<usize> {
        let blocks = self.merge.blocks();
        let is_chosen = |index: &usize| chosen == BlockChoice::Every || blocks.get(*index).is_some_and(|block| block.kind == MergeBlockKind::Conflict);
        match (direction, place) {
            (BlockDirection::Next, ResultPlace::InBlock(index)) => (index.saturating_add(1)..blocks.len()).find(is_chosen),
            (BlockDirection::Next, ResultPlace::AboveBlock(index)) => (index..blocks.len()).find(is_chosen),
            (BlockDirection::Previous, ResultPlace::InBlock(index) | ResultPlace::AboveBlock(index)) => (0..index).rfind(is_chosen),
        }
    }

    /// Returns what a click on the box of `side` at the block `index` does (MERGEEDITOR-031 to MERGEEDITOR-036, MERGEEDITOR-041).
    ///
    /// # Errors
    ///
    /// Returns that there is no such block, or no such box.
    pub fn plan_toggle(&self, index: usize, side: MergeSide) -> Result<PlannedClick, String> {
        let block = self.merge.blocks().get(index).ok_or_else(|| "There is no such difference.".to_owned())?;
        if !block.offers(side) {
            return Err(format!("The {} side did not change these lines.", side_name(side)));
        }
        let state = self.state(index).ok_or_else(|| "There is no such difference.".to_owned())?;
        let taken = state.taken.toggled(side, block);
        let verb = if taken.has(side) { "Take" } else { "Leave Out" };
        Ok(self.plan(format!("{verb} {}", side_label(side)).into(), &[(index, taken)]))
    }

    /// Returns what a click on the box in the heading of `side` does (MERGEEDITOR-037).
    ///
    /// # Errors
    ///
    /// Returns that there are no conflicts.
    pub fn plan_all(&self, side: MergeSide) -> Result<PlannedClick, String> {
        if self.conflict_count == 0 {
            return Err("There are no conflicts.".to_owned());
        }
        let is_ticking = self.heading(side) != HeadingBox::Ticked;
        let conflicts = self.merge.blocks().iter().enumerate().filter(|(_, block)| block.kind == MergeBlockKind::Conflict);
        let changed: Vec<(usize, TakenSides)> = conflicts
            .filter_map(|(index, block)| {
                let taken = self.state(index)?.taken;
                (taken.has(side) != is_ticking).then(|| (index, taken.toggled(side, block)))
            })
            .collect();
        let verb = if is_ticking { "Take All" } else { "Leave Out All" };
        Ok(self.plan(format!("{verb} {}", side_label(side)).into(), &changed))
    }

    /// Returns the click called `name` that fills each block of `decided` with what is taken of it from then on. They are in order.
    fn plan(&self, name: SharedString, decided: &[(usize, TakenSides)]) -> PlannedClick {
        let mut edits = Vec::with_capacity(decided.len());
        let mut changes = Vec::with_capacity(decided.len());
        for (index, taken) in decided {
            let segment = segment_of(*index);
            let Some((block, before)) = self.merge.blocks().get(*index).zip(self.segments.get(segment)) else { continue };
            let text = taken_text(&self.merge, block, *taken);
            let after = SegmentState { taken: *taken, is_open: false, is_edited: false, untouched: None };
            changes.push(SegmentChange { segment, before: (*before, self.lengths.length(segment)), after: (after, text.len()) });
            edits.push(TextEdit::new(self.range(*index), text));
        }
        PlannedClick { name, edits, first_block: decided.first().map_or(0, |(index, _)| *index), changes }
    }

    /// Notes that `click` was made. `text_step` is the step in the history of the text, or `None` when that was the same already.
    pub fn note_click(&mut self, click: PlannedClick, text_step: Option<StepId>) {
        for change in &click.changes {
            self.put(change.segment, change.after);
        }
        self.redone_next.clear();
        self.undone_next.push(MergeStep { text_step, name: click.name, changes: click.changes });
    }

    /// Notes that somebody has changed the text as `edits` say, which are in order and in the text as this knows it. They belong to the step `text_step` of the
    /// text's history, called `name`: when that is the newest step already, typing goes on in it (MERGEEDITOR-040, MERGEEDITOR-042, MERGEEDITOR-043).
    pub fn note_edits(&mut self, edits: &[TextEdit], text_step: Option<StepId>, name: SharedString) {
        let mut changes: Vec<SegmentChange> = Vec::new();
        // From the bottom, so that the places above are still those of the text before.
        for edit in edits.iter().rev() {
            let (start, end) = (edit.range.start.get(), edit.range.end.get());
            let first = self.lengths.at(start);
            let last = if end > start { self.lengths.at(end.saturating_sub(1)) } else { first };
            for segment in (first..=last).rev() {
                let (from, length) = (self.lengths.start(segment), self.lengths.length(segment));
                let removed = end.min(from.saturating_add(length)).saturating_sub(start.max(from));
                let added = if segment == first { edit.text.len() } else { 0 };
                if removed == 0 && added == 0 {
                    continue;
                }
                let Some(before) = self.segments.get(segment).copied() else { continue };
                let touched = start.max(from).saturating_sub(from);
                let state = before.written((touched, touched.saturating_add(removed)), length);
                let after = (state, length.saturating_sub(removed).saturating_add(added));
                self.put(segment, after);
                // From the bottom, so only the stretch noted last can be this one.
                match changes.last_mut().filter(|known| known.segment == segment) {
                    Some(known) => known.after = after,
                    None => changes.push(SegmentChange { segment, before: (before, length), after }),
                }
            }
        }
        self.redone_next.clear();
        match self.undone_next.last_mut().filter(|step| text_step.is_some() && step.text_step == text_step) {
            Some(step) => {
                step.name = name;
                for change in changes {
                    note_change(&mut step.changes, change);
                }
            }
            None => self.undone_next.push(MergeStep { text_step, name, changes }),
        }
    }

    /// Returns how many steps can be undone.
    pub const fn undo_count(&self) -> usize {
        self.undone_next.len()
    }

    /// Returns how many steps can be redone.
    pub const fn redo_count(&self) -> usize {
        self.redone_next.len()
    }

    /// Returns the names of the steps that can be undone, the newest first.
    pub fn undo_names(&self) -> impl Iterator<Item = &SharedString> {
        self.undone_next.iter().rev().map(|step| &step.name)
    }

    /// Returns the names of the steps that can be redone, the one undone last first.
    pub fn redo_names(&self) -> impl Iterator<Item = &SharedString> {
        self.redone_next.iter().rev().map(|step| &step.name)
    }

    /// Returns which steps of the text can be undone, the newest first.
    pub fn undo_ids(&self) -> impl Iterator<Item = StepId> {
        self.undone_next.iter().rev().filter_map(|step| step.text_step)
    }

    /// Returns which steps of the text can be redone, the one undone last first.
    pub fn redo_ids(&self) -> impl Iterator<Item = StepId> {
        self.redone_next.iter().rev().filter_map(|step| step.text_step)
    }

    /// Returns what undoing `count` steps takes, or `None` when there are not so many.
    pub fn steps_to_undo(&self, count: usize) -> Option<StepsToTake> {
        steps_to_take(&self.undone_next, count)
    }

    /// Returns what redoing `count` steps takes, or `None` when there are not so many.
    pub fn steps_to_redo(&self, count: usize) -> Option<StepsToTake> {
        steps_to_take(&self.redone_next, count)
    }

    /// Notes that the newest `count` steps were undone in the text, and returns the uppermost block that the last of them had changed.
    pub fn note_undone(&mut self, count: usize) -> Option<usize> {
        let mut changed = None;
        for _ in 0..count {
            let Some(step) = self.undone_next.pop() else { break };
            for change in &step.changes {
                self.put(change.segment, change.before);
            }
            changed = first_block(&step.changes);
            self.redone_next.push(step);
        }
        changed
    }

    /// Notes that the `count` steps undone last were redone in the text, and returns the uppermost block that the last of them has changed.
    pub fn note_redone(&mut self, count: usize) -> Option<usize> {
        let mut changed = None;
        for _ in 0..count {
            let Some(step) = self.redone_next.pop() else { break };
            for change in &step.changes {
                self.put(change.segment, change.after);
            }
            changed = first_block(&step.changes);
            self.undone_next.push(step);
        }
        changed
    }

    /// Makes `state` and `length` those of the stretch `segment`, and counts the conflicts anew.
    fn put(&mut self, segment: usize, (state, length): (SegmentState, usize)) {
        self.lengths.set(segment, length);
        let is_conflict = segment
            .checked_sub(1)
            .and_then(|before| self.merge.blocks().get(before / 2))
            .is_some_and(|block| !segment.is_multiple_of(2) && block.kind == MergeBlockKind::Conflict);
        let Some(known) = self.segments.get_mut(segment) else { return };
        let before = mem::replace(known, state);
        if (before.taken, before.untouched) != (state.taken, state.untouched) {
            self.layout_version = self.layout_version.saturating_add(1);
        }
        if !is_conflict {
            return;
        }
        let counted = |count: usize, was: bool, is: bool| count.saturating_add(usize::from(is)).saturating_sub(usize::from(was));
        self.open_count = counted(self.open_count, before.is_open, state.is_open);
        self.incoming_count = counted(self.incoming_count, before.taken.has(MergeSide::Incoming), state.taken.has(MergeSide::Incoming));
        self.current_count = counted(self.current_count, before.taken.has(MergeSide::Current), state.taken.has(MergeSide::Current));
    }
}

/// Returns the stretch that the block `index` is.
const fn segment_of(index: usize) -> usize {
    index.saturating_mul(2).saturating_add(1)
}

/// Returns the uppermost block among `changes`, if a block is among them.
fn first_block(changes: &[SegmentChange]) -> Option<usize> {
    changes.iter().filter(|change| !change.segment.is_multiple_of(2)).map(|change| change.segment / 2).min()
}

/// Adds `change`, which is the newest, to `changes`, in which each stretch is once.
fn note_change(changes: &mut Vec<SegmentChange>, change: SegmentChange) {
    match changes.iter_mut().find(|known| known.segment == change.segment) {
        Some(known) => known.after = change.after,
        None => changes.push(change),
    }
}

/// Returns what taking the last `count` of `steps` takes, or `None` when there are not so many.
fn steps_to_take(steps: &[MergeStep], count: usize) -> Option<StepsToTake> {
    let first = steps.len().checked_sub(count)?;
    let text_count = steps.iter().skip(first).filter(|step| step.text_step.is_some()).count();
    Some(StepsToTake { count, text_count })
}

/// Returns the text that `block` of `merge` has when `taken` is taken of it. When a side whose last line has no line ending is on top, it gets one
/// (MERGEEDITOR-071).
fn taken_text(merge: &LineMerge, block: &MergeBlock, taken: TakenSides) -> String {
    let first = match taken {
        TakenSides::Nothing => return merge.common_text(block),
        TakenSides::One(side) => return merge.side_text(block, side),
        TakenSides::BothFrom(first) => first,
    };
    let (mut text, below) = (merge.side_text(block, first), merge.side_text(block, first.other()));
    if !text.is_empty() && !below.is_empty() && !text.ends_with(['\n', '\r']) {
        let ending = LineEnding::detect(&text).or_else(|| LineEnding::detect(&below)).or_else(|| LineEnding::detect(&merge.unchanged_text(0)));
        text.push_str(ending.unwrap_or_else(LineEnding::of_system).as_str());
    }
    text.push_str(&below);
    text
}

/// Returns the name that states, arguments and messages have for `side`.
pub const fn side_name(side: MergeSide) -> &'static str {
    match side {
        MergeSide::Incoming => "incoming",
        MergeSide::Current => "current",
    }
}

/// Returns the name that labels have for `side`.
const fn side_label(side: MergeSide) -> &'static str {
    match side {
        MergeSide::Incoming => "Incoming",
        MergeSide::Current => "Current",
    }
}

#[cfg(test)]
#[path = "../tests/unit/merge_result.rs"]
mod tests;
