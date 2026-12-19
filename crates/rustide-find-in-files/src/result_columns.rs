//! The columns of the results and what stands in them (FINDFILES-033).

use std::{iter, ops::Range, path::Path};

use gpui::SharedString;
use rustide_theme::ThemeMetrics;
use rustide_user_interface::{ColumnArrangement, ColumnListContent, ColumnWidth, ListCell, ListColumn, Setting};

use crate::{
    result_rows::{ResultRowContent, ResultRows},
    search_result::SearchResult,
};

/// How the user arranged the columns of every window with results (FINDFILES-074).
pub(crate) const COLUMNS_SETTING: Setting<ColumnArrangement> = Setting {
    name: "find-in-files.columns",
    default: ColumnArrangement::DEFAULT,
    description: "The columns of the results of Find in Files: the hidden ones, the widths of those that were dragged, and whether the widths are locked.",
};

/// The columns from left to right, each with its heading.
pub(crate) const COLUMNS: [(&str, &str); 4] = [(CODE, "Code"), (FILE, "File"), ("line", "Line"), ("column", "Col")];

/// The column with the line of the file.
pub(crate) const CODE: &str = "code";

/// The column with the file's name.
const FILE: &str = "file";

/// The only column of List View, with the whole line of a result.
const TEXT: &str = "text";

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
    let widths = [
        ColumnWidth::Rest,
        ColumnWidth::Fixed(metrics.find_results_file_width),
        ColumnWidth::Fixed(metrics.find_results_number_width),
        ColumnWidth::Fixed(metrics.find_results_number_width),
    ];
    let column = |((id, heading), width)| ListColumn { id, heading, width, has_tooltip: [CODE, FILE].contains(&id) };
    ColumnListContent { columns: COLUMNS.into_iter().zip(widths).map(column).collect(), cells, full_text }
}

/// Returns what List View shows: one line for each result, as Copy writes it (FINDFILES-036).
pub(crate) fn text_content() -> ColumnListContent<ResultRows> {
    ColumnListContent { columns: vec![ListColumn { id: TEXT, heading: "", width: ColumnWidth::Rest, has_tooltip: true }], cells: text_cells, full_text }
}

/// Returns the line that stands for a result in the line `line` of the file at `path`, which has the text `code` (FINDFILES-036).
pub(crate) fn result_line(path: &Path, line: u32, code: &str) -> String {
    format!("{}({line}):{code}", path.display())
}

/// Returns the text that the list shows of the line of `result`, and the parts of it that match.
pub(crate) fn shown_code(result: &SearchResult) -> (String, Vec<Range<usize>>) {
    let first = result.highlights.first().map_or(0, |highlight| highlight.start);
    let before = result.text.get(..first).unwrap_or_default();
    let is_far = before.chars().nth(MOST_BEFORE_MATCH).is_some();
    let start = before.char_indices().rev().nth(SHOWN_BEFORE_MATCH.saturating_sub(1)).filter(|_| is_far).map_or(0, |(offset, _)| offset);
    let mark = if start > 0 { LEFT_OUT_MARK } else { "" };
    let text = with_wide_breaks(result.text.get(start..).unwrap_or_default());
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

/// Returns the cell of List View of the row at `position`. A group has a row there only until the results are taken out of their groups.
fn text_cells(rows: &ResultRows, position: usize) -> Vec<ListCell> {
    let Some(row) = rows.row(position) else { return Vec::new() };
    match row.content {
        ResultRowContent::Group { name, count } => vec![ListCell::text(&group_text(&name, count))],
        ResultRowContent::Result { file, result, position: place } => {
            let before = result_line(&file.path, place.line, "");
            let matches = result.highlights.iter().map(|found| found.start.saturating_add(before.len())..found.end.saturating_add(before.len()));
            vec![ListCell::text(&format!("{before}{}", with_wide_breaks(&result.text))).with_matches(matches)]
        }
    }
}

/// Returns `text` with several spaces for a line break of several bytes, because a list writes one space for it and the matches behind it would not be in their
/// places then.
fn with_wide_breaks(text: &str) -> String {
    text.replace('\u{85}', "  ").replace(['\u{2028}', '\u{2029}'], "   ")
}

/// Returns the whole line of the result at `position`, or the path of its file, for their columns, and the whole name of a group.
fn full_text(rows: &ResultRows, position: usize, column: &'static str) -> Option<SharedString> {
    match (rows.row(position)?.content, column) {
        (ResultRowContent::Result { file, result, position: place }, TEXT) => Some(result_line(&file.path, place.line, &result.text).into()),
        (ResultRowContent::Group { name, count }, CODE) => Some(group_text(&name, count).into()),
        (ResultRowContent::Result { result, .. }, CODE) => Some(result.text.to_string().into()),
        (ResultRowContent::Result { file, .. }, FILE) => Some(file.path.display().to_string().into()),
        (ResultRowContent::Group { .. } | ResultRowContent::Result { .. }, _) => None,
    }
}

#[cfg(test)]
#[path = "../tests/unit/result_columns.rs"]
mod tests;
