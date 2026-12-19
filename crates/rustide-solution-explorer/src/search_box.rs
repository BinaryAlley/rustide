//! The Solution Explorer's search box: how it is drawn, its option list, and what the keys and the mouse do in it.

use std::time::Duration;

use gpui::{
    Animation, AnimationExt as _, AnyElement, AnyView, App, ClickEvent, Context, Focusable as _, InteractiveElement as _, IntoElement, KeyDownEvent,
    MouseButton, MouseDownEvent, ParentElement as _, StatefulInteractiveElement, Styled as _, Window, deferred, div, prelude::FluentBuilder as _, relative,
    transparent_black,
};
use rustide_commands::{CommandArguments, CommandId};
use rustide_user_interface::{ActiveTheme, CommandDispatcher, TooltipMemory, active_document, icon, popup_backdrop, popup_panel, to_color, to_pixels};

use crate::{
    SolutionExplorer,
    explorer_commands::{CLEAR_SEARCH, CLOSE_SEARCH_OPTIONS, SEARCH, SEARCH_OPTIONS},
    explorer_search::{SEARCH_OPTION_COMMANDS, search_option_label},
};

/// The placeholder of the search box (SESEARCH-002).
const PLACEHOLDER: &str = "Search Solution Explorer (Ctrl+;)";

/// The heading of the option list (SESEARCH-012).
const OPTIONS_HEADING: &str = "Search options";

/// How long the progress line takes to run from the left end of the box to the right one.
const PROGRESS_RUN: Duration = Duration::from_millis(1_500);

/// The debug selectors of the options, in their order.
const OPTION_SELECTORS: [&str; SEARCH_OPTION_COMMANDS.len()] = ["solution-explorer-search-option-0", "solution-explorer-search-option-1"];

/// The check mark of an option that is on.
const CHECK_MARK_ICON: &str = "check-box-check";

impl SolutionExplorer {
    /// Returns the search box with its option list when that is open (SESEARCH-001 to SESEARCH-014).
    pub(crate) fn render_search_box(&self, window: &Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let (colors, metrics) = (&theme.colors, &theme.metrics);
        let is_open = self.search.is_option_list_open;
        let is_empty = self.search_text(context).is_empty();
        let (fill, border) = match (is_open, self.search.field.focus_handle(context).is_focused(window), is_empty) {
            (true, ..) => (colors.search_box_hover_fill, colors.search_box_border),
            (false, true, _) => (colors.search_box_focused_fill, colors.search_box_focused_border),
            (false, false, false) => (colors.search_box_with_text_fill, colors.search_box_border),
            (false, false, true) => (colors.search_box_fill, colors.search_box_border),
        };
        let (hover_fill, hover_border) = (to_color(colors.search_box_hover_fill), to_color(colors.search_box_border));
        let pressed = self.search.tooltips.clone();
        let search_box = div()
            .id("solution-explorer-search-box")
            .debug_selector(|| "solution-explorer-search-box".to_owned())
            .relative()
            .flex()
            .flex_row()
            .items_center()
            .h(to_pixels(metrics.search_box_height))
            .bg(to_color(fill))
            .border_1()
            .border_color(to_color(border))
            .hover(move |style| style.bg(hover_fill).border_color(hover_border))
            .capture_key_down(context.listener(Self::search_key_down))
            .capture_any_mouse_down(move |_, _, app| TooltipMemory::press(&pressed, app))
            .on_mouse_down(MouseButton::Left, context.listener(Self::search_box_pressed))
            .child(self.render_search_text(window, context))
            .child(self.render_search_button(window, context))
            .child(self.render_options_button(window, context))
            .child(TooltipMemory::render_recorder(&self.search.tooltips, context));
        // The line goes over the box's border, which is painted over the box's own children.
        let progress_line = self
            .search
            .takes_long()
            .then(|| div().absolute().bottom_0().left_0().right_0().child(render_progress_line("solution-explorer-search-progress", context)));
        div().relative().flex_none().mx(to_pixels(metrics.search_box_inset)).child(search_box).children(progress_line).when(is_open, |area| {
            let backdrop = popup_backdrop(window, |_, _, app| run(CLOSE_SEARCH_OPTIONS, app));
            area.child(backdrop).child(self.render_option_list(window, context))
        })
    }

    /// Returns a builder of the tooltip `text` of a part of the box, unless the option list is open or the user has used the box since the pointer came to it
    /// (SESEARCH-010).
    fn search_tooltip(&self, text: &'static str, app: &App) -> Option<impl Fn(&mut Window, &mut App) -> AnyView + 'static> {
        self.search.tooltips.read(app).tooltip(text).filter(|_| !self.search.is_option_list_open)
    }

    /// Returns the text field, or the placeholder while the box is empty and does not have the focus (SESEARCH-002).
    fn render_search_text(&self, window: &Window, context: &Context<'_, Self>) -> AnyElement {
        let theme = ActiveTheme::of(context);
        let (colors, metrics) = (&theme.colors, &theme.metrics);
        let shows_placeholder = self.search_text(context).is_empty() && !self.search.field.focus_handle(context).is_focused(window);
        let placeholder_color = if CommandDispatcher::is_implemented(context, SEARCH) { colors.text_secondary } else { colors.not_implemented_text };
        let placeholder = div()
            .absolute()
            .inset_0()
            .pl(to_pixels(metrics.search_box_text_inset))
            .flex()
            .items_center()
            .overflow_hidden()
            .whitespace_nowrap()
            .text_color(to_color(placeholder_color))
            .debug_selector(|| "solution-explorer-search-placeholder".to_owned())
            .child(PLACEHOLDER);
        div()
            .id("solution-explorer-search-text")
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .pl(to_pixels(metrics.search_box_text_inset))
            .text_color(to_color(colors.search_box_text))
            .line_height(to_pixels(metrics.search_box_caret_height))
            .when_some(self.search_tooltip("Type part of a name to search", context), StatefulInteractiveElement::tooltip)
            .child(self.search.field.clone())
            .when(shows_placeholder, |area| area.child(placeholder))
            .into_any_element()
    }

    /// Returns the button at the right end: a magnifier, which searches at once, until a search starts, and a cross, which clears the search, from then on
    /// (SESEARCH-009).
    fn render_search_button(&self, window: &Window, context: &Context<'_, Self>) -> AnyElement {
        let metrics = &ActiveTheme::of(context).metrics;
        let (tooltip, icon_name, selector) = match (self.search.is_active(), self.search.is_running()) {
            (false, _) => ("Search", "search", "solution-explorer-search-magnifier"),
            (true, true) => ("Stop search", "close", "solution-explorer-search-clear"),
            (true, false) => ("Clear search", "close", "solution-explorer-search-clear"),
        };
        let button = div()
            .id("solution-explorer-search-button")
            .debug_selector(move || selector.to_owned())
            .w(to_pixels(metrics.search_box_button_width))
            .h_full()
            .flex()
            .flex_none()
            .items_center()
            .when_some(self.search_tooltip(tooltip, context), StatefulInteractiveElement::tooltip)
            .child(icon(icon_name, window));
        if self.search.is_active() {
            button.on_click(|_, _, app| run(CLEAR_SEARCH, app)).into_any_element()
        } else {
            button.on_click(context.listener(|this, _: &ClickEvent, _, click_context| this.search_now(click_context))).into_any_element()
        }
    }

    /// Returns the triangle that opens the option list.
    fn render_options_button(&self, window: &Window, context: &App) -> AnyElement {
        div()
            .id("solution-explorer-search-options-button")
            .debug_selector(|| "solution-explorer-search-options-button".to_owned())
            .w(to_pixels(ActiveTheme::of(context).metrics.search_box_options_button_width))
            .h_full()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .overflow_hidden()
            .when_some(self.search_tooltip("Show search options", context), StatefulInteractiveElement::tooltip)
            .child(icon("dropdown-arrow", window))
            .on_click(|_, _, app| run(SEARCH_OPTIONS, app))
            .into_any_element()
    }

    /// Returns the open option list, right under the box and over the tree (SESEARCH-011, SESEARCH-012).
    fn render_option_list(&self, window: &Window, context: &mut Context<'_, Self>) -> AnyElement {
        let theme = ActiveTheme::of(context);
        let metrics = &theme.metrics;
        let heading = div()
            .debug_selector(|| "solution-explorer-search-options-heading".to_owned())
            .h(to_pixels(metrics.search_option_heading_height))
            .flex_none()
            .pt(to_pixels(metrics.search_option_heading_top))
            .pl(to_pixels(metrics.search_option_heading_inset))
            .flex()
            .items_center()
            .text_color(to_color(theme.colors.search_option_heading))
            .child(OPTIONS_HEADING);
        let options = SEARCH_OPTION_COMMANDS
            .iter()
            .zip(OPTION_SELECTORS)
            .enumerate()
            .map(|(index, (command, selector))| self.render_option(index, *command, selector, window, context));
        let list = popup_panel(&theme)
            .debug_selector(|| "solution-explorer-search-options".to_owned())
            .occlude()
            .absolute()
            .top(to_pixels(metrics.search_box_height))
            .left_0()
            .right(to_pixels(metrics.search_option_list_end_gap))
            .h(to_pixels(metrics.search_option_list_height))
            .flex()
            .flex_col()
            .child(heading)
            .children(options);
        deferred(list).with_priority(2).into_any_element()
    }

    /// Returns the option `command` at `index` of the list: its check box and its label, in the not-implemented red while the command is not implemented
    /// (SESEARCH-072). The check box has a check mark while the option is on.
    fn render_option(&self, index: usize, command: CommandId, selector: &'static str, window: &Window, context: &mut Context<'_, Self>) -> AnyElement {
        let theme = ActiveTheme::of(context);
        let (colors, metrics) = (&theme.colors, &theme.metrics);
        let is_highlighted = self.search.highlighted_option == Some(index);
        let label_color = if CommandDispatcher::is_implemented(context, command) { colors.search_option_text } else { colors.not_implemented_text };
        let (hover_fill, hover_border) = (to_color(colors.check_box_hover_fill), to_color(colors.check_box_hover_border));
        let check_mark = self
            .is_search_option_on(command)
            .then(|| div().debug_selector(move || format!("{selector}-check")).flex_none().child(icon(CHECK_MARK_ICON, window)));
        let check_box = div()
            .w(to_pixels(metrics.check_box_width))
            .h(to_pixels(metrics.check_box_height))
            .flex_none()
            .bg(to_color(colors.check_box_fill))
            .border_1()
            .border_color(to_color(colors.check_box_border))
            .group_hover(selector, move |style| style.bg(hover_fill).border_color(hover_border))
            .flex()
            .items_center()
            .justify_center()
            .children(check_mark);
        div()
            .id(selector)
            .debug_selector(move || selector.to_owned())
            .group(selector)
            .h(to_pixels(metrics.search_option_row_height))
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .gap(to_pixels(metrics.search_option_label_gap))
            .pl(to_pixels(metrics.search_option_box_inset))
            .border_1()
            .border_color(transparent_black())
            .when(is_highlighted, |row| row.bg(to_color(colors.highlight_fill)).border_color(to_color(colors.highlight_border)))
            .on_mouse_move(context.listener(move |this, _, _, move_context| this.highlight_option(index, move_context)))
            .on_click(move |_, _, app| run(command, app))
            .child(check_box)
            .child(div().whitespace_nowrap().text_color(to_color(label_color)).child(search_option_label(command, context)))
            .into_any_element()
    }

    /// Highlights the option at `index` of the list (SESEARCH-014).
    fn highlight_option(&mut self, index: usize, context: &mut Context<'_, Self>) {
        if self.search.highlighted_option != Some(index) {
            self.search.highlighted_option = Some(index);
            context.notify();
        }
    }

    /// Moves the highlight of the option list down when `is_down`, or up otherwise, as far as its ends (SESEARCH-015).
    fn move_option_highlight(&mut self, is_down: bool, context: &mut Context<'_, Self>) {
        let last = SEARCH_OPTION_COMMANDS.len().saturating_sub(1);
        let index = match (self.search.highlighted_option, is_down) {
            (None, true) => 0,
            (None, false) => last,
            (Some(index), true) => index.saturating_add(1).min(last),
            (Some(index), false) => index.saturating_sub(1),
        };
        self.highlight_option(index, context);
    }

    /// Focuses the text field after a press anywhere in the box but in the text field, which takes the focus itself.
    fn search_box_pressed(&mut self, _: &MouseDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        if !window.default_prevented() {
            window.focus(&self.search.field.focus_handle(context), context);
            window.prevent_default();
        }
    }

    /// Handles a key pressed in the box before the text field gets it: the keys of the open option list (SESEARCH-015, SESEARCH-016), then those that search,
    /// clear or leave the box (SESEARCH-021 to SESEARCH-025). The text field handles the others.
    fn search_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        let modifiers = event.keystroke.modifiers;
        let key = event.keystroke.key.as_str();
        let opens_list = key == "down" && modifiers.alt && !modifiers.control && !modifiers.shift && !modifiers.platform;
        let is_shift_tab = key == "tab" && modifiers.shift && modifiers.number_of_modifiers() == 1;
        if modifiers.modified() && !opens_list && !is_shift_tab {
            return;
        }
        let chosen = self.search.highlighted_option.and_then(|index| SEARCH_OPTION_COMMANDS.get(index)).copied();
        match (key, self.search.is_option_list_open, chosen) {
            ("down", false, _) if opens_list => run_later(SEARCH_OPTIONS, context),
            ("down", true, _) if opens_list => {}
            ("escape", true, _) => run_later(CLOSE_SEARCH_OPTIONS, context),
            ("down" | "up", true, _) => self.move_option_highlight(key == "down", context),
            ("enter" | "space", true, Some(command)) => run_later(command, context),
            ("enter", ..) => {
                self.close_search_options(context);
                self.submit_search(context);
            }
            ("escape", false, _) if self.search_text(context).is_empty() => self.focus_document_or_tree(window, context),
            ("escape", false, _) => run_later(CLEAR_SEARCH, context),
            ("tab", ..) => {
                self.close_search_options(context);
                window.focus(&self.focus_handle, context);
            }
            ("down", false, _) => {
                // Without results there is no row to go to (SESEARCH-024).
                if self.search.results().is_none_or(|results| results.rows().row_count() > 0) {
                    window.focus(&self.focus_handle, context);
                }
            }
            _ => return,
        }
        context.stop_propagation();
    }

    /// Handles Esc in the tree: clears the search and goes to the active document (SESEARCH-023). Returns whether there was a search to clear.
    pub(crate) fn escape_from_tree(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> bool {
        let is_searching = self.search.is_active();
        if is_searching {
            run_later(CLEAR_SEARCH, context);
            self.focus_document_or_tree(window, context);
        }
        is_searching
    }

    /// Returns the message that nothing matches, in place of the tree's rows (SESEARCH-045), if it is shown.
    pub(crate) fn render_search_message(&self, context: &App) -> Option<AnyElement> {
        let theme = ActiveTheme::of(context);
        let message = div()
            .debug_selector(|| "solution-explorer-search-message".to_owned())
            .mt(to_pixels(theme.metrics.search_message_top))
            .text_color(to_color(theme.colors.text_primary))
            .child(self.search_message(context)?);
        Some(div().size_full().flex().flex_col().items_center().child(message).into_any_element())
    }

    /// Gives the focus to the active document, or to the tree when no document is open.
    fn focus_document_or_tree(&self, window: &mut Window, context: &mut Context<'_, Self>) {
        let focus_handle = active_document(context).map_or_else(|| self.focus_handle.clone(), |document| document.focus_handle().clone());
        window.focus(&focus_handle, context);
    }
}

/// Returns the line that runs across the element it is in while something takes long: a search (SESEARCH-068) or an operation on files (FILEOP-004). `name`
/// tells it apart from others.
pub(crate) fn render_progress_line(name: &'static str, context: &App) -> AnyElement {
    let theme = ActiveTheme::of(context);
    let width = theme.metrics.search_progress_width_fraction;
    let line = div().debug_selector(move || name.to_owned()).absolute().h_full().w(relative(width)).bg(to_color(theme.colors.accent)).with_animation(
        name,
        Animation::new(PROGRESS_RUN).repeat(),
        move |line, progress| line.left(relative(progress.mul_add(1.0 + width, -width))),
    );
    div().relative().w_full().h(to_pixels(theme.metrics.search_progress_height)).overflow_hidden().child(line).into_any_element()
}

/// Runs `command`, as the user's click stands for it (AGENTS.md rule 22).
fn run(command: CommandId, app: &mut App) {
    let outcome = CommandDispatcher::run(command, &CommandArguments::default(), app);
    tracing::debug!(%command, ?outcome, "Solution Explorer");
}

/// Runs `command` after the current update, because its handler updates the Solution Explorer itself.
pub(crate) fn run_later(command: CommandId, context: &mut Context<'_, SolutionExplorer>) {
    context.defer(move |app| run(command, app));
}
