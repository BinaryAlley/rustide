//! The state `git.merge-editor`: the merge editor in the active tab, with its blocks (MERGEEDITOR-081).

use std::{ops::Range, rc::Rc};

use gpui::App;
use rustide_text::{LineIndex, MergeBlockKind, MergeSide};
use rustide_user_interface::{StatePart, StateRegistry, ToolbarItem, share_number, toolbar_state};
use serde_json::{Value, json};

use crate::{
    MergeResult, TakenSides,
    merge_commands::active_merge_tab,
    merge_editor_tab::{LoadedMerge, MergeEditorTab},
    merge_look::MergeSplitter,
    side_name,
};

/// The state.
const MERGE_EDITOR: &str = "git.merge-editor";

/// What agents read about the state.
const DESCRIPTION: &str = "The merge editor in the active tab, or null. A file that is closed to the agent is only { withheld: true }. path is the file; incoming and current are what the two sides are called, empty when it is not known. isLoading is true while the versions are read, and problem says why they could not be, or why the merge was not accepted. bar is changed when the file has changed on the disk and ended when its conflict has ended elsewhere: git.accept-merge is off then, and git.load-merge-again reads the versions anew. conflictCount, openCount and the merged counts are the line above the texts. currentBlock is the number of the block at the caret, from 1, or null. layout is mixed, vertical or horizontal, and splitters has the share of the room before each of its two splitters. showsConflictsOnly and showsWordDifferences are the switches, and toolbar has the buttons with their menus. focusedPart is incoming, result or current. blocks has them from firstBlock on out of blockCount: number is what the commands take as block, kind is conflict or the side that was merged by itself, taken the sides in the result in their order, and each of the lines is the first line and the one after the last, from 1, so that both are equal where there are none. The text of the result is that of the document. Parts with the same stateNumber belong together.";

/// Registers the state.
///
/// # Errors
///
/// Returns why it could not be registered.
pub(crate) fn register_merge_state(app: &mut App) -> Result<(), &'static str> {
    let reader = |reader_app: &App, part: StatePart| active_merge_tab(reader_app).map_or(Value::Null, |tab| to_json(tab.read(reader_app), part, reader_app));
    StateRegistry::register_long(app, MERGE_EDITOR, DESCRIPTION, Rc::new(reader))
}

/// Returns the part `part` of what the state tells of `tab` to whoever reads it.
fn to_json(tab: &MergeEditorTab, part: StatePart, app: &App) -> Value {
    if tab.check_access(app).is_err() {
        return json!({ "withheld": true });
    }
    let loaded = tab.loaded();
    let count = loaded.map_or(0, |merge| merge.result.merge().blocks().len());
    let blocks = (part.start()..count).filter_map(|index| loaded.and_then(|merge| block_to_json(merge, index, app)));
    json!({
        "path": tab.file().display().to_string(),
        "incoming": tab.name_of(MergeSide::Incoming),
        "current": tab.name_of(MergeSide::Current),
        "isLoading": tab.is_reading(),
        "isAccepting": tab.is_accepting(),
        "problem": tab.problem(),
        "bar": tab.bar().map(super::merge_editor_tab::BarReason::name),
        "conflictCount": loaded.map(|merge| merge.result.conflict_count()),
        "openCount": loaded.map(|merge| merge.result.open_count()),
        "merged": loaded.map(|merge| merged_to_json(&merge.result)),
        "takesAllIncoming": loaded.map(|merge| merge.result.heading(MergeSide::Incoming).name()),
        "takesAllCurrent": loaded.map(|merge| merge.result.heading(MergeSide::Current).name()),
        "currentBlock": tab.current_block(app).map(|index| index.saturating_add(1)),
        "layout": tab.look().layout.name(),
        "splitters": { "first": share_number(tab.look().share(MergeSplitter::First)), "second": share_number(tab.look().share(MergeSplitter::Second)) },
        "showsConflictsOnly": tab.look().shows_conflicts_only,
        "showsWordDifferences": tab.look().marks_words,
        "toolbar": toolbar_state(&tab.toolbar_buttons(app).into_iter().flatten().map(ToolbarItem::Button).collect::<Vec<_>>(), app),
        "focusedPart": tab.part().name(),
        "stateNumber": tab.state_number(),
        "blockCount": count,
        "firstBlock": part.start().saturating_add(1),
        "blocks": part.read_items(blocks),
    })
}

/// Returns how many differences were merged by themselves (MERGEEDITOR-052).
fn merged_to_json(result: &MergeResult) -> Value {
    json!({
        "incoming": result.count_of(MergeBlockKind::Incoming),
        "current": result.count_of(MergeBlockKind::Current),
        "both": result.count_of(MergeBlockKind::Both),
    })
}

/// Returns what the state tells of the block `index` of `merge`.
fn block_to_json(merge: &LoadedMerge, index: usize, app: &App) -> Option<Value> {
    let block = merge.result.merge().blocks().get(index)?;
    let state = merge.result.state(index)?;
    Some(json!({
        "number": index.saturating_add(1),
        "kind": kind_name(block.kind),
        "isOpen": state.is_open,
        "taken": taken_names(state.taken),
        "isEdited": state.is_edited,
        "incomingLines": lines_to_json(&block.incoming),
        "currentLines": lines_to_json(&block.current),
        "resultLines": merge.result_lines(index, app).map(|lines| lines_to_json(&lines)),
    }))
}

/// Returns the names of the sides of `taken`, in their order.
fn taken_names(taken: TakenSides) -> Vec<&'static str> {
    taken.in_order().into_iter().map(side_name).collect()
}

/// Returns the name of `kind`.
const fn kind_name(kind: MergeBlockKind) -> &'static str {
    match kind {
        MergeBlockKind::Conflict => "conflict",
        MergeBlockKind::Incoming => "incoming",
        MergeBlockKind::Current => "current",
        MergeBlockKind::Both => "both",
    }
}

/// Returns `lines` as numbers from 1.
fn lines_to_json(lines: &Range<LineIndex>) -> Value {
    json!([lines.start.get().saturating_add(1), lines.end.get().saturating_add(1)])
}
