//! The columns of the results and what stands in them (FINDFILES-033).

use std::{iter, ops::Range};

use gpui::SharedString;
use rustide_theme::ThemeMetrics;
use rustide_user_interface::{ColumnListContent, ColumnWidth, ListCell, ListColumn};

use crate::{
    result_rows::{ResultRowContent, ResultRows},
    search_result::SearchResult,
};

/// The column with the line of the file.
const CODE: &str = "code";

/// The column with the file's name.
const FILE: &str = "file";

/// The columns in which a group has nothing.
const COLUMNS_BEHIND_CODE: usize = 3;

/// The most characters before the first match of a line that the list shows from its beginning. About as many fit in a wide window.
const MOST_BEFORE_MATCH: usize = 120;

/// How many characters before the first match the list shows of any other line, so that the match can be seen (FINDFILES-041).
const SHOWN_BEFORE_MATCH: usize = 40;

/// What stands at the beginning of a line that is not shown from its beginning.
const LEFT_OUT_MARK: &str = "...";

/// Returns the columns, as wide as `metrics` say, and what the list shows in them.
pub(crate) fn result_content(metrics: &ThemeMetrics) -> ColumnListContent<ResultRows> {
    let number_width = ColumnWidth::Fixed(metrics.find_results_number_width);
    ColumnListContent {
        columns: vec![
            ListColumn { id: CODE, heading: "Code", width: ColumnWidth::Rest, has_tooltip: true },
            ListColumn { id: FILE, heading: "File", width: ColumnWidth::Fixed(metrics.find_results_file_width), has_tooltip: true },
            ListColumn { id: "line", heading: "Line", width: number_width, has_tooltip: false },
            ListColumn { id: "column", heading: "Col", width: number_width, has_tooltip: false },
        ],
        cells,
        full_text,
    }
}

/// Returns the text that the list shows of the line of `result`, and the parts of it that match.
pub(crate) fn shown_code(result: &SearchResult) -> (String, Vec<Range<usize>>) {
    let first = result.highlights.first().map_or(0, |highlight| highlight.start);
    let before = result.text.get(..first).unwrap_or_default();
    let is_far = before.chars().nth(MOST_BEFORE_MATCH).is_some();
    let start = before.char_indices().rev().nth(SHOWN_BEFORE_MATCH.saturating_sub(1)).filter(|_| is_far).map_or(0, |(offset, _)| offset);
    let mark = if start > 0 { LEFT_OUT_MARK } else { "" };
    // A list writes these line breaks as one space each. Several of them keep the matches behind them in their places.
    let text = result.text.get(start..).unwrap_or_default().replace('\u{85}', "  ").replace(['\u{2028}', '\u{2029}'], "   ");
    let in_shown = |offset: usize| offset.saturating_sub(start).saturating_add(mark.len());
    let matches = result.highlights.iter().map(|highlight| in_shown(highlight.start)..in_shown(highlight.end)).collect();
    (format!("{mark}{text}"), matches)
}

/// Returns the text of the row of a group: its name and how many matching lines are in it.
pub(crate) fn group_text(name: &str, count: usize) -> String {
    format!("{name} ({count})")
}

/// Returns the cells of the row at `position`, in the order of the columns. A group has only a text.
fn cells(rows: &ResultRows, position: usize) -> Vec<ListCell> {
    let Some(row) = rows.row(position) else { return Vec::new() };
    match row.content {
        ResultRowContent::Group { name, count } => {
            let group = ListCell::text(&group_text(&name, count)).at_level(row.level).bold();
            iter::once(group).chain(iter::repeat_n(ListCell::text(""), COLUMNS_BEHIND_CODE)).collect()
        }
        ResultRowContent::Result { file, result, position: place } => {
            let (code, matches) = shown_code(result);
            vec![
                ListCell::text(&code).with_matches(matches).at_level(row.level),
                ListCell::text(&file.name()),
                ListCell::text(&place.line.to_string()),
                ListCell::text(&place.column.map_or_else(String::new, |column| column.to_string())),
            ]
        }
    }
}

/// Returns the whole line of the result at `position`, or the path of its file, for their columns, and the whole name of a group.
fn full_text(rows: &ResultRows, position: usize, column: &'static str) -> Option<SharedString> {
    match (rows.row(position)?.content, column) {
        (ResultRowContent::Group { name, count }, CODE) => Some(group_text(&name, count).into()),
        (ResultRowContent::Result { result, .. }, CODE) => Some(result.text.to_string().into()),
        (ResultRowContent::Result { file, .. }, FILE) => Some(file.path.display().to_string().into()),
        (ResultRowContent::Group { .. } | ResultRowContent::Result { .. }, _) => None,
    }
}

#[cfg(test)]
#[path = "../tests/unit/result_columns.rs"]
mod tests;
