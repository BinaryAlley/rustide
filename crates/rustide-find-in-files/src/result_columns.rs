//! The columns of the results and what stands in them (FINDFILES-033).

use std::{iter, ops::Range, path::Path};

use gpui::SharedString;
use rustide_commands::CommandId;
use rustide_theme::ThemeMetrics;
use rustide_user_interface::{ArrangedColumns, ColumnArrangement, ColumnListContent, ColumnWidth, ListCell, ListColumn, Setting};

use crate::{
    result_rows::{ResultRowContent, ResultRows},
    search_result::SearchResult,
    searched_file::FoundFile,
};

/// How the user arranged the columns of every window with results (FINDFILES-074).
pub(crate) const COLUMNS_SETTING: Setting<ColumnArrangement> = Setting {
    name: "find-in-files.columns",
    default: ColumnArrangement::DEFAULT,
    description: "The columns of the results of Find in Files: the hidden ones, their order, the widths of those that were dragged, and whether the widths are locked.",
};

/// The columns with the commands that arrange them as the mouse does (LISTCOL-011).
pub(crate) const ARRANGED_COLUMNS: ArrangedColumns = ArrangedColumns {
    move_command: (CommandId::new("find-in-files.move-column"), "Move Results Column"),
    width_command: (CommandId::new("find-in-files.set-column-width"), "Set Width of Results Column"),
    setting: COLUMNS_SETTING,
    tables: &[&[CODE, FILE, LINE, COLUMN, PATH, EXTENSION]],
    is_first_fixed: false,
};

/// The columns from left to right before the user moves one, each with its heading.
pub(crate) const COLUMNS: [(&str, &str); 6] = [(CODE, "Code"), (FILE, "File"), (LINE, "Line"), (COLUMN, "Col"), (PATH, "Path"), (EXTENSION, "Extension")];

/// The columns that are hidden until the user shows them (FINDFILES-074).
pub(crate) const HIDDEN_AT_FIRST: [&str; 2] = [PATH, EXTENSION];

/// The column with the line of the file.
pub(crate) const CODE: &str = "code";

/// The column with the file's name.
pub(crate) const FILE: &str = "file";

/// The column with the number of the line.
pub(crate) const LINE: &str = "line";

/// The column with the column in the line.
pub(crate) const COLUMN: &str = "column";

/// The column with the folder of the file.
pub(crate) const PATH: &str = "path";

/// The column with what the name of the file ends in.
pub(crate) const EXTENSION: &str = "extension";

/// The only column of List View, with the whole line of a result.
const TEXT: &str = "text";

/// The columns in which a group has nothing.
const COLUMNS_BEHIND_CODE: usize = COLUMNS.len() - 1;

/// The most characters before the first match of a line that the list shows from its beginning. About as many fit in a wide window.
const MOST_BEFORE_MATCH: usize = 120;

/// How many characters before the first match the list shows of any other line, so that the match can be seen (FINDFILES-041).
const SHOWN_BEFORE_MATCH: usize = 40;

/// What stands at the beginning of a line that is not shown from its beginning.
const LEFT_OUT_MARK: &str = "...";

/// Returns whether `arrangement` hides the column `id`.
pub(crate) fn is_hidden(arrangement: &ColumnArrangement, id: &str) -> bool {
    if HIDDEN_AT_FIRST.contains(&id) { arrangement.is_still_hidden(id) } else { arrangement.is_hidden(id) }
}

/// Returns `arrangement` with the column `id` hidden if it is shown, and shown if it is hidden.
pub(crate) fn with_toggled(arrangement: ColumnArrangement, id: &str) -> ColumnArrangement {
    if HIDDEN_AT_FIRST.contains(&id) { arrangement.with_toggled_of_hidden(id) } else { arrangement.with_toggled(id) }
}

/// Returns the columns, as wide as `metrics` say, and what the list shows in them.
pub(crate) fn result_content(metrics: &ThemeMetrics) -> ColumnListContent<ResultRows> {
    let widths = [
        ColumnWidth::Rest,
        ColumnWidth::Fixed(metrics.find_results_file_width),
        ColumnWidth::Fixed(metrics.find_results_number_width),
        ColumnWidth::Fixed(metrics.find_results_number_width),
        ColumnWidth::Fixed(metrics.find_results_path_width),
        ColumnWidth::Fixed(metrics.find_results_extension_width),
    ];
    let column = |((id, heading), width)| ListColumn { id, heading, width, has_tooltip: [CODE, FILE, PATH].contains(&id) };
    ColumnListContent { columns: COLUMNS.into_iter().zip(widths).map(column).collect(), cells, full_text }
}

/// Returns what List View shows: one line for each result, as Copy writes it (FINDFILES-036).
pub(crate) fn text_content() -> ColumnListContent<ResultRows> {
    ColumnListContent { columns: vec![ListColumn { id: TEXT, heading: "", width: ColumnWidth::Rest, has_tooltip: false }], cells: text_cells, full_text }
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

/// Returns what the column `id` shows of a file, or `None` for a column that has something else for each result.
pub(crate) fn file_column(id: &str) -> Option<fn(&FoundFile) -> String> {
    match id {
        FILE => Some(FoundFile::name),
        PATH => Some(FoundFile::folder),
        EXTENSION => Some(FoundFile::extension),
        _ => None,
    }
}

/// Returns the text of the row of a group: its name and how many matching lines are in it.
pub(crate) fn group_text(name: &str, count: usize) -> String {
    // Files without an extension have a group without a name.
    if name.is_empty() { format!("({count})") } else { format!("{name} ({count})") }
}

/// Returns the cells of the row at `position`, in the order of the columns. A group has only a text.
fn cells(rows: &ResultRows, position: usize) -> Vec<ListCell> {
    let Some(row) = rows.row(position) else { return Vec::new() };
    match row.content {
        ResultRowContent::Search(text) => vec![ListCell::text(text)],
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
                ListCell::text(&file.folder()),
                ListCell::text(&file.extension()),
            ]
        }
    }
}

/// Returns the cell of List View of the row at `position`. It has no groups.
fn text_cells(rows: &ResultRows, position: usize) -> Vec<ListCell> {
    let Some(row) = rows.row(position) else { return Vec::new() };
    match row.content {
        ResultRowContent::Search(text) => vec![ListCell::long_text(text)],
        ResultRowContent::Group { name, count } => vec![ListCell::text(&group_text(&name, count))],
        ResultRowContent::Result { file, result, position: place } => {
            let before = result_line(&file.path, place.line, "");
            let matches = result.highlights.iter().map(|found| found.start.saturating_add(before.len())..found.end.saturating_add(before.len()));
            vec![ListCell::long_text(&format!("{before}{}", with_wide_breaks(&result.text))).with_matches(matches)]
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
        (ResultRowContent::Group { name, count }, CODE) => Some(group_text(&name, count).into()),
        (ResultRowContent::Result { result, .. }, CODE) => Some(result.text.to_string().into()),
        (ResultRowContent::Result { file, .. }, FILE) => Some(file.path.display().to_string().into()),
        (ResultRowContent::Result { file, .. }, PATH) => Some(file.folder().into()),
        (ResultRowContent::Search(_) | ResultRowContent::Group { .. } | ResultRowContent::Result { .. }, _) => None,
    }
}

#[cfg(test)]
#[path = "../tests/unit/result_columns.rs"]
mod tests;
