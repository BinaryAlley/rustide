//! The [`GraphRow`] type and the layout of the history graph (GITHISTORY-034).

use crate::HistoryCommit;

/// How many colors the lines of the graph take in turn, which the theme defines (THEMEDARK-178).
pub(crate) const COLOR_COUNT: usize = 4;

/// One part of a line in a row of the graph: from the row's top or from the node's centre to the row's bottom or the node's centre.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct GraphSegment {
    /// The lane where the segment starts.
    pub(crate) from_lane: usize,
    /// Whether the segment starts at the top of the row; otherwise at the node's centre.
    pub(crate) from_top: bool,
    /// The lane where the segment ends.
    pub(crate) to_lane: usize,
    /// Whether the segment ends at the bottom of the row; otherwise at the node's centre.
    pub(crate) to_bottom: bool,
    /// Which of the theme's graph colors it has.
    pub(crate) color: usize,
}

/// One row of the history graph (GITHISTORY-032, GITHISTORY-034).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GraphRow {
    /// The lane of the commit's node.
    pub(crate) node_lane: usize,
    /// The color of the commit's node.
    pub(crate) node_color: usize,
    /// Whether the commit is a merge, drawn as a filled disc.
    pub(crate) is_merge: bool,
    /// The parts of the lines drawn in this row.
    pub(crate) segments: Vec<GraphSegment>,
    /// How many lanes the row uses at the most, so the column is wide enough.
    pub(crate) lane_count: usize,
}

/// What the layout of one page leaves for the next (GITHISTORY-037).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct GraphCarry {
    /// The lines that go on: the commit each one waits for, and its color.
    lanes: Vec<Option<CarryLane>>,
    /// The color a new line takes when every color is in use.
    next_color: usize,
}

/// A line that goes on to a commit further down the history.
#[derive(Debug, Clone, PartialEq, Eq)]
struct CarryLane {
    /// The whole id of the commit the line waits for.
    expected: String,
    /// The color of the line.
    color: usize,
}

/// Which parents of each commit draw a line in the graph.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ParentLines {
    /// Every parent of a merge draws a line (GITHISTORY-034).
    All,
    /// A merge shows as a single commit, so only its first parent draws a line (GITHISTORY-020).
    FirstOnly,
}

/// Lays out the graph of `commits`, which are newest first, starting from what the page before left in `carry`. Returns the rows, one for
/// each commit, and what the next page continues from.
pub(crate) fn layout_graph<'commit>(commits: impl IntoIterator<Item = &'commit HistoryCommit>, carry: GraphCarry) -> (Vec<GraphRow>, GraphCarry) {
    layout_commits(commits, carry, ParentLines::All)
}

/// Lays out the graph of `commits` with each merge shown as a single commit, without the lines of its other parents (GITHISTORY-020).
pub(crate) fn layout_graph_first_parent<'commit>(commits: impl IntoIterator<Item = &'commit HistoryCommit>, carry: GraphCarry) -> (Vec<GraphRow>, GraphCarry) {
    layout_commits(commits, carry, ParentLines::FirstOnly)
}

/// Lays out the graph of `commits`, whose lines go to the parents that `parent_lines` names.
fn layout_commits<'commit>(
    commits: impl IntoIterator<Item = &'commit HistoryCommit>,
    mut carry: GraphCarry,
    parent_lines: ParentLines,
) -> (Vec<GraphRow>, GraphCarry) {
    let mut rows = Vec::new();
    for commit in commits {
        let (row, next) = layout_row(&carry, commit, parent_lines);
        carry = next;
        rows.push(row);
    }
    (rows, carry)
}

/// Lays out the row of `commit`, continuing the lines of `before`, and returns what the next row continues with.
#[expect(clippy::too_many_lines, reason = "the lane algorithm walks one commit top to bottom, keeping the lane state together")]
fn layout_row(before: &GraphCarry, commit: &HistoryCommit, parent_lines: ParentLines) -> (GraphRow, GraphCarry) {
    let mut lanes = before.lanes.clone();
    let mut next_color = before.next_color;
    let mut segments = Vec::new();
    let matching: Vec<usize> =
        lanes.iter().enumerate().filter_map(|(lane, entry)| entry.as_ref().filter(|line| line.expected == commit.id).map(|_| lane)).collect();
    let is_new_tip = matching.is_empty();
    let node_lane = match matching.first() {
        Some(lane) => *lane,
        None => allocate_lane(&mut lanes),
    };
    let node_color = if is_new_tip { pick_color(&lanes, &mut next_color) } else { lanes.get(node_lane).and_then(Option::as_ref).map_or(0, |line| line.color) };
    let merge_lanes: Vec<usize> = matching.iter().skip(1).copied().collect();
    // The lanes of the merged lines end at the node, and the node's lane is given to its first parent or freed.
    for &lane in &matching {
        if let Some(entry) = lanes.get_mut(lane) {
            *entry = None;
        }
    }
    if !is_new_tip {
        segments.push(GraphSegment { from_lane: node_lane, from_top: true, to_lane: node_lane, to_bottom: false, color: node_color });
    }
    for &lane in &merge_lanes {
        let color = before.lanes.get(lane).and_then(Option::as_ref).map_or(0, |line| line.color);
        segments.push(GraphSegment { from_lane: lane, from_top: true, to_lane: node_lane, to_bottom: false, color });
    }
    let parents: &[String] = match parent_lines {
        ParentLines::All => &commit.parents,
        ParentLines::FirstOnly => commit.parents.get(..1).unwrap_or_default(),
    };
    for (index, parent) in parents.iter().enumerate() {
        let existing = lanes.iter().enumerate().find_map(|(lane, entry)| entry.as_ref().filter(|line| line.expected == *parent).map(|line| (lane, line.color)));
        let (target_lane, target_color) = if let Some(found) = existing {
            found
        } else {
            let lane = if index == 0 && lanes.get(node_lane).is_none_or(Option::is_none) { node_lane } else { allocate_lane(&mut lanes) };
            let color = if lane == node_lane && index == 0 {
                node_color
            } else {
                let color = pick_color(&lanes, &mut next_color);
                if let Some(entry) = lanes.get_mut(lane) {
                    *entry = None;
                }
                color
            };
            if let Some(entry) = lanes.get_mut(lane) {
                *entry = Some(CarryLane { expected: parent.clone(), color });
            }
            (lane, color)
        };
        segments.push(GraphSegment { from_lane: node_lane, from_top: false, to_lane: target_lane, to_bottom: true, color: target_color });
    }
    for (lane, entry) in before.lanes.iter().enumerate() {
        let Some(line) = entry else { continue };
        if matching.contains(&lane) {
            continue;
        }
        if lanes.get(lane).and_then(Option::as_ref).is_some_and(|now| now.expected == line.expected && now.color == line.color) {
            segments.push(GraphSegment { from_lane: lane, from_top: true, to_lane: lane, to_bottom: true, color: line.color });
        }
    }
    while lanes.last().is_some_and(Option::is_none) {
        lanes.pop();
    }
    let lane_count = before
        .lanes
        .iter()
        .enumerate()
        .chain(lanes.iter().enumerate())
        .filter_map(|(lane, entry)| entry.as_ref().map(|_| lane + 1))
        .chain(segments.iter().flat_map(|segment| [segment.from_lane + 1, segment.to_lane + 1]))
        .max()
        .unwrap_or(1)
        .max(node_lane + 1);
    let row = GraphRow { node_lane, node_color, is_merge: commit.is_merge(), segments, lane_count };
    (row, GraphCarry { lanes, next_color })
}

/// Returns the lane that a new line takes: the first free one, or a new one at the end.
fn allocate_lane(lanes: &mut Vec<Option<CarryLane>>) -> usize {
    if let Some(index) = lanes.iter().position(Option::is_none) {
        index
    } else {
        lanes.push(None);
        lanes.len().saturating_sub(1)
    }
}

/// Returns the color for a new line: the first that no line in `lanes` uses, or else the next in turn.
fn pick_color(lanes: &[Option<CarryLane>], next_color: &mut usize) -> usize {
    let used: Vec<usize> = lanes.iter().filter_map(|entry| entry.as_ref().map(|line| line.color)).collect();
    if let Some(color) = (0..COLOR_COUNT).find(|color| !used.contains(color)) {
        return color;
    }
    let color = *next_color % COLOR_COUNT;
    *next_color = next_color.saturating_add(1);
    color
}

#[cfg(test)]
#[path = "../tests/unit/history_graph.rs"]
mod tests;
