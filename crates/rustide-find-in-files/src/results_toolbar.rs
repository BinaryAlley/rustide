//! The toolbar of the results (FINDFILES-032), the title, and the lines above and below the list (FINDFILES-030, FINDFILES-031).

use rustide_commands::Guarded;
use rustide_text_search::{SearchOption, quoted};
use rustide_theme::ThemeMetrics;
use rustide_user_interface::{ToolWindowId, ToolbarButton, ToolbarDropDownBox, ToolbarItem, ToolbarSearchBox};

use crate::{
    active_search::{ActiveSearch, SearchStatus},
    file_types::FileTypes,
    find_choice::PRESERVE_CASE_LABEL,
    find_commands::{NEXT_RESULT, PREVIOUS_RESULT, REFRESH, STOP},
    result_list::ResultList,
    result_set::ResultSet,
    search_place::SearchPlace,
    window_commands::{CLEAR_ALL_FILTERS, COPY, FILTER_RESULTS, GROUP_BY, KEEP_RESULTS, LIST_VIEW, MODIFY_FIND, SEARCH_RESULTS},
};

/// Returns the toolbar's controls for the window `tool_window` with the results `set`, left to right. They say what can be done with these results, also while
/// another window was used last (FINDFILES-073). `prepare` gives the box that filters the files, the one that groups and
/// the one that searches what they do when they are used.
pub(crate) fn toolbar_items(
    (set, tool_window): (&ResultSet, ToolWindowId),
    metrics: &ThemeMetrics,
    prepare: impl FnOnce([ToolbarDropDownBox; 2], ToolbarSearchBox) -> ([ToolbarDropDownBox; 2], ToolbarSearchBox),
) -> Vec<ToolbarItem> {
    let filter = set.filters.files().label();
    let filter_box = ToolbarDropDownBox::new(FILTER_RESULTS, filter, "Files whose results are shown", metrics.find_results_filter_box_width);
    let group_box = ToolbarDropDownBox::new(GROUP_BY, set.grouping().label(), "Group by", metrics.find_results_group_box_width);
    let plain_search_box = ToolbarSearchBox::new(SEARCH_RESULTS, "Search Find Results", metrics.find_results_search_box_width);
    let ([files, groups], search_box) = prepare([filter_box, group_box], plain_search_box);
    let items = [
        ToolbarItem::DropDownBox(files),
        ToolbarItem::Separator,
        ToolbarItem::Button(ToolbarButton::new(COPY, "copy", "Copy (Ctrl+C)")),
        ToolbarItem::Separator,
        ToolbarItem::Button(ToolbarButton::new(PREVIOUS_RESULT, "previous-message", "Previous match (Shift+F8)")),
        ToolbarItem::Button(ToolbarButton::new(NEXT_RESULT, "next-message", "Next match (F8)")),
        ToolbarItem::Separator,
        ToolbarItem::Button(
            ToolbarButton::new(CLEAR_ALL_FILTERS, "clear-all-filters", "Clear All Filters")
                .with_disabled_icon("clear-all-filters-disabled")
                .checked(set.has_filters_to_clear()),
        ),
        ToolbarItem::Separator,
        ToolbarItem::DropDownBox(groups),
        ToolbarItem::Separator,
        ToolbarItem::Button(ToolbarButton::new(STOP, "stop-search", "Stop (Alt+F3, S)")),
        ToolbarItem::Button(ToolbarButton::new(REFRESH, "refresh", "Refresh")),
        ToolbarItem::Button(ToolbarButton::new(KEEP_RESULTS, "status-padlock", "Keep Results").with_text("Keep Results").checked(set.is_kept)),
        ToolbarItem::Button(ToolbarButton::new(LIST_VIEW, "list-view", "List View").with_text("List View").checked(set.is_list_view)),
        ToolbarItem::Separator,
        ToolbarItem::Button(ToolbarButton::new(MODIFY_FIND, "pencil", "Modify Find").with_text("Modify Find")),
        ToolbarItem::SearchBox(search_box),
    ];
    items.into_iter().map(|item| item.of_tool_window(tool_window)).collect()
}

/// Returns the title of the window while it shows the results of `search`, or of none. It repeats the text and is as guarded.
pub(crate) fn title(search: Option<&ActiveSearch>) -> Guarded<String> {
    let Some(shown) = search else { return "Find Results".into() };
    let words = format!("{} {}", if shown.new_text.is_some() { "Replace" } else { "Find" }, quoted_texts(shown));
    shown.choices.query.with_value(words)
}

/// Returns the line that repeats `search`: its text, the options that are on, where it looks, and the file types when they are not the default. It belongs to
/// the results, which are withheld as a whole ([`ResultSet::check_reading`]).
pub(crate) fn description(search: &ActiveSearch) -> String {
    let query = search.choices.query.unguarded();
    let options = SearchOption::ALL.into_iter().filter(|option| query.is_on(*option)).map(|option| option.label().to_owned());
    let preserves_case = search.new_text.as_ref().is_some_and(|new_text| new_text.should_preserve_case);
    let more_options = preserves_case.then(|| PRESERVE_CASE_LABEL.to_owned());
    let label = search.choices.look_in.label();
    let place = match &search.place {
        SearchPlace::Folder(folder) => format!("{label} ({})", folder.display()),
        SearchPlace::Folders(folders) => folders.iter().map(|folder| format!("\"{}\"", folder.display())).collect::<Vec<_>>().join(";"),
        SearchPlace::Part(part) => part.label().to_owned(),
        SearchPlace::Solution | SearchPlace::Project(_) | SearchPlace::OpenDocuments | SearchPlace::Document(_) => label.to_owned(),
    };
    let has_subfolders = search.choices.should_include_subfolders && !search.place.folders().is_empty();
    let types = &search.choices.file_types;
    let file_types = (*types != FileTypes::DEFAULT).then(|| if types.text().trim().is_empty() { "All files".to_owned() } else { quoted(types.text()) });
    let action = format!("{} {}", if search.new_text.is_some() { "Replace all" } else { "Find all" }, quoted_texts(search));
    let parts: Vec<String> = [action]
        .into_iter()
        .chain(options)
        .chain(more_options)
        .chain(has_subfolders.then(|| "Subfolders".to_owned()))
        .chain([place])
        .chain(file_types)
        .collect();
    parts.join(", ")
}

/// Returns the last line: the numbers of `results`, how `search` ended, and whether results are left out (FINDFILES-021, FINDFILES-041). While the search runs
/// it is empty, or stays as it was when the results join others (FINDFILES-031).
pub(crate) fn summary(search: &ActiveSearch, results: &ResultList) -> String {
    if search.is_running() {
        return search.summary_before.clone().unwrap_or_default();
    }
    let counts = results.counts();
    let found =
        format!("Matching lines: {}  Matching files: {}  Total files searched: {}", counts.matching_lines, counts.matching_files, counts.searched_files);
    let (numbers, action) = match results.replaced() {
        Some(replaced) => (format!("{found}  Replacements: {}", replaced.replacement_count), "replacement"),
        None => (found, "search"),
    };
    let with_status = match search.status {
        SearchStatus::Running { .. } | SearchStatus::Finished => numbers,
        SearchStatus::Stopped => format!("{numbers}  The {action} was stopped."),
        SearchStatus::Refused => format!("{numbers}  Nothing was searched."),
    };
    if results.has_left_out() { format!("{with_status}  Only the first {} are listed, the others are left out.", results.count()) } else { with_status }
}

/// Returns the text that `search` looks for, and the new one when it replaces, as the title repeats them.
fn quoted_texts(search: &ActiveSearch) -> String {
    let text = quoted(&search.choices.query.unguarded().text);
    search.new_text.as_ref().map_or_else(|| format!("\"{text}\""), |new_text| format!("\"{text}\" with \"{}\"", quoted(&new_text.text)))
}
