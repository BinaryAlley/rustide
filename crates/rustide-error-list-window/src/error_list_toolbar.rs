//! The toolbar of the Error List (ERRORLIST-002, ERRORLIST-010, ERRORLIST-011, ERRORLIST-062).

use rustide_theme::ThemeMetrics;
use rustide_user_interface::{
    ErrorListRows, ErrorListService, SELECT_ENTRY_SOURCES, SET_ERROR_SCOPE, TOGGLE_ERRORS, TOGGLE_MESSAGES, TOGGLE_WARNINGS, ToolbarButton, ToolbarDropDownBox,
    ToolbarItem, ToolbarSearchBox, severity_icon,
};
use rustide_workspace::Severity;

use crate::window_commands::{CLEAR_ALL_FILTERS, SEARCH};

/// The smallest number that is written with separators.
const FIRST_SEPARATED: usize = 10_000;

/// Returns the toolbar's controls, left to right, for the list of `service`, which shows `rows`. `prepare` gives the box of the scope and the box of the
/// sources what they do when they are used in a window.
pub(crate) fn toolbar_items(
    service: &ErrorListService,
    rows: &ErrorListRows,
    metrics: &ThemeMetrics,
    prepare: impl FnOnce(ToolbarDropDownBox, ToolbarDropDownBox) -> (ToolbarDropDownBox, ToolbarDropDownBox),
) -> Vec<ToolbarItem> {
    let severity_button = |severity: Severity| {
        let (command, words, tooltip) = match severity {
            Severity::Error => (TOGGLE_ERRORS, ["Error", "Errors"], "Show or hide errors"),
            Severity::Warning => (TOGGLE_WARNINGS, ["Warning", "Warnings"], "Show or hide warnings"),
            Severity::Message => (TOGGLE_MESSAGES, ["Message", "Messages"], "Show or hide messages"),
        };
        let text = count_text(rows.shown_count(severity), rows.snapshot().count(severity), words);
        ToolbarItem::Button(ToolbarButton::new(command, severity_icon(severity), tooltip).with_text(text).checked(rows.shows(severity)))
    };
    let box_width = metrics.error_list_box_width;
    let plain_scope_box = ToolbarDropDownBox::new(SET_ERROR_SCOPE, service.scope().label(), "Scope of the list", box_width);
    let plain_source_box = ToolbarDropDownBox::new(SELECT_ENTRY_SOURCES, service.shown_sources().name(), "Source of the entries", box_width);
    let (scope_box, source_box) = prepare(plain_scope_box, plain_source_box);
    vec![
        ToolbarItem::DropDownBox(scope_box),
        ToolbarItem::Separator,
        severity_button(Severity::Error),
        severity_button(Severity::Warning),
        severity_button(Severity::Message),
        ToolbarItem::Separator,
        ToolbarItem::Button(ToolbarButton::new(CLEAR_ALL_FILTERS, "clear-all-filters", "Clear All Filters")),
        ToolbarItem::Separator,
        ToolbarItem::DropDownBox(source_box),
        ToolbarItem::SearchBox(ToolbarSearchBox::new(SEARCH, "Search Error List", metrics.error_list_search_box_width)),
    ]
}

/// Returns the line that says that the list leaves entries out, or `None` when it holds them all (ERRORLIST-041).
pub(crate) fn notice(rows: &ErrorListRows) -> Option<String> {
    let snapshot = rows.snapshot();
    let left_out = snapshot.left_out_count();
    let kept = snapshot.entries().len();
    (left_out > 0).then(|| {
        let all = separated(kept.saturating_add(left_out));
        format!("Not all entries are listed: there are {all}, and the list holds the {} most serious of them.", separated(kept))
    })
}

/// Returns the text of a severity's button: how many entries of it there are, and how many of them are shown when that is not all. `words` are the severity
/// for one entry and for any other number; the number in total decides between them.
fn count_text(shown: usize, total: usize, words: [&str; 2]) -> String {
    let [singular, plural] = words;
    let word = if total == 1 { singular } else { plural };
    if shown == total { format!("{} {word}", separated(total)) } else { format!("{} of {} {word}", separated(shown), separated(total)) }
}

/// Returns `number` in digits, from 10,000 on with a comma after every third one from the right.
fn separated(number: usize) -> String {
    let digits = number.to_string();
    if number < FIRST_SEPARATED {
        return digits;
    }
    let mut text = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && digits.len().saturating_sub(index).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

#[cfg(test)]
#[path = "../tests/unit/error_list_toolbar.rs"]
mod tests;
