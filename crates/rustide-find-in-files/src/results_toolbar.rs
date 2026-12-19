//! The toolbar of the results (FINDFILES-032), the title, and the lines above and below the list (FINDFILES-030, FINDFILES-031).

use rustide_text_search::SearchOption;
use rustide_theme::ThemeMetrics;
use rustide_user_interface::{ToolbarButton, ToolbarDropDownBox, ToolbarItem, ToolbarSearchBox};

use crate::{
    active_search::{ActiveSearch, SearchStatus},
    find_commands::{NEXT_RESULT, PREVIOUS_RESULT, REFRESH, STOP},
    find_in_files::quoted,
    result_list::ResultList,
    search_place::SearchPlace,
    window_commands::{CLEAR_ALL_FILTERS, COPY, FILTER_RESULTS, GROUP_BY, KEEP_RESULTS, LIST_VIEW, MODIFY_FIND, SEARCH_RESULTS},
};

/// Returns the toolbar's controls, left to right.
pub(crate) fn toolbar_items(metrics: &ThemeMetrics) -> Vec<ToolbarItem> {
    let box_width = metrics.find_results_box_width;
    vec![
        ToolbarItem::DropDownBox(ToolbarDropDownBox::new(FILTER_RESULTS, "All Files", "Files whose results are shown", box_width)),
        ToolbarItem::Separator,
        ToolbarItem::Button(ToolbarButton::new(COPY, "copy", "Copy (Ctrl+C)")),
        ToolbarItem::Separator,
        ToolbarItem::Button(ToolbarButton::new(PREVIOUS_RESULT, "previous-message", "Previous match (Shift+F8)")),
        ToolbarItem::Button(ToolbarButton::new(NEXT_RESULT, "next-message", "Next match (F8)")),
        ToolbarItem::Separator,
        ToolbarItem::Button(ToolbarButton::new(CLEAR_ALL_FILTERS, "clear-all-filters", "Clear All Filters")),
        ToolbarItem::Separator,
        ToolbarItem::DropDownBox(ToolbarDropDownBox::new(GROUP_BY, "Path then File", "Group by", box_width)),
        ToolbarItem::Separator,
        ToolbarItem::Button(ToolbarButton::new(STOP, "stop-search", "Stop (Alt+F3, S)")),
        ToolbarItem::Button(ToolbarButton::new(REFRESH, "refresh", "Refresh")),
        ToolbarItem::Button(ToolbarButton::new(KEEP_RESULTS, "status-padlock", "Keep Results").with_text("Keep Results")),
        ToolbarItem::Button(ToolbarButton::new(LIST_VIEW, "list-view", "List View").with_text("List View")),
        ToolbarItem::Separator,
        ToolbarItem::Button(ToolbarButton::new(MODIFY_FIND, "pencil", "Modify Find").with_text("Modify Find")),
        ToolbarItem::SearchBox(ToolbarSearchBox::new(SEARCH_RESULTS, "Search Find Results", metrics.find_results_search_box_width)),
    ]
}

/// Returns the title of the window while it shows the results of `search`, or of none.
pub(crate) fn title(search: Option<&ActiveSearch>) -> String {
    search.map_or_else(|| "Find Results".to_owned(), |shown| format!("Find \"{}\"", quoted(&shown.choices.query.text)))
}

/// Returns the line that repeats `search`: its text, the options that are on, and where it looks.
pub(crate) fn description(search: &ActiveSearch) -> String {
    let query = &search.choices.query;
    let options = SearchOption::ALL.into_iter().filter(|option| query.is_on(*option)).map(|option| option.label().to_owned());
    let label = search.choices.look_in.label();
    let place = match &search.place {
        SearchPlace::Folder(folder) => format!("{label} ({})", folder.display()),
        SearchPlace::Solution | SearchPlace::Project(_) | SearchPlace::OpenDocuments | SearchPlace::Document(_) => label.to_owned(),
    };
    let parts: Vec<String> = [format!("Find all \"{}\"", quoted(&query.text))].into_iter().chain(options).chain([place]).collect();
    parts.join(", ")
}

/// Returns the last line: the numbers of `results`, how far `search` is, and whether results are left out (FINDFILES-021, FINDFILES-041).
pub(crate) fn summary(search: &ActiveSearch, results: &ResultList) -> String {
    let counts = results.counts();
    let numbers = format!("Matching lines: {}  Matching files: {}  Files searched: {}", counts.matching_lines, counts.matching_files, counts.searched_files);
    let with_status = match search.status {
        SearchStatus::Running { .. } => format!("Searching...  {numbers}"),
        SearchStatus::Finished => numbers,
        SearchStatus::Stopped => format!("{numbers}  The search was stopped."),
    };
    if results.has_left_out() { format!("{with_status}  Only the first {} are listed, the others are left out.", results.count()) } else { with_status }
}
