//! The toolbar of the Output window (OUTPUT-002, OUTPUT-062).

use gpui::{App, Window};
use rustide_theme::ThemeMetrics;
use rustide_user_interface::{GO_TO_MESSAGE, SELECT_OUTPUT, ToolbarButton, ToolbarButtonBounds, ToolbarDropDownBox, ToolbarItem};

use crate::window_commands::{CLEAR, NEXT_MESSAGE, PREVIOUS_MESSAGE, TOGGLE_WORD_WRAP};

/// Returns the toolbar's controls, left to right, while the output `chosen_name` is shown. A click on the box with the outputs calls `open_list`, and the box
/// records in `box_bounds` where it is.
pub(crate) fn toolbar_items(
    chosen_name: Option<&'static str>,
    metrics: &ThemeMetrics,
    box_bounds: ToolbarButtonBounds,
    open_list: impl Fn(&mut Window, &mut App) + 'static,
) -> Vec<ToolbarItem> {
    let source_box = ToolbarDropDownBox::new(SELECT_OUTPUT, chosen_name.unwrap_or_default(), "Show output from", metrics.output_source_box_width)
        .with_label("Show output from:", "output-source-box")
        .shrinking_to(metrics.output_source_box_minimum_width)
        .opening(box_bounds, open_list);
    vec![
        ToolbarItem::DropDownBox(source_box),
        ToolbarItem::Separator,
        ToolbarItem::Button(ToolbarButton::new(GO_TO_MESSAGE, "find-message-in-code", "Find Message in Code")),
        ToolbarItem::Separator,
        ToolbarItem::Button(ToolbarButton::new(PREVIOUS_MESSAGE, "previous-message", "Go to Previous Message")),
        ToolbarItem::Button(ToolbarButton::new(NEXT_MESSAGE, "next-message", "Go to Next Message")),
        ToolbarItem::Separator,
        ToolbarItem::Button(ToolbarButton::new(CLEAR, "clear-output", "Clear All")),
        ToolbarItem::Separator,
        ToolbarItem::Button(ToolbarButton::new(TOGGLE_WORD_WRAP, "word-wrap", "Toggle Word Wrap")),
    ]
}
