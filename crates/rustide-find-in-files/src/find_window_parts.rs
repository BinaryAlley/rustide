//! How the window "Find and Replace" is drawn (FINDFILES-002 to FINDFILES-004, FINDFILES-017).

use std::rc::Rc;

use gpui::{
    App, Context, Div, Entity, Focusable as _, InteractiveElement as _, IntoElement, ParentElement as _, Render, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Window, canvas, div, prelude::FluentBuilder as _,
};
use rustide_commands::{CommandArguments, CommandId};
use rustide_theme::{LogicalPixels, Theme};
use rustide_user_interface::{
    ActiveTheme, DialogButton, DialogButtonRole, ToolbarButtonBounds, dialog_drop_down_box, dialog_text_box, icon, outlined_check_box, to_color, to_pixels,
};

use crate::{
    find_choice::FindChoice,
    find_commands::{FIND_ALL, FIND_KEY_CONTEXT},
    find_window::{CHOOSE_FOLDERS_LABEL, FIND_PAGE, FindWindow, REPLACE_PAGE, SEARCH_BUTTONS, run, set_choice},
    window_commands::{CHOOSE_FOLDERS, REPLACE_IN_FILES},
};

/// The patterns that a search uses until the user can choose others (FINDFILES-003).
const DEFAULT_FILE_TYPES: &str = r"!*\bin\*;!*\obj\*;!*\.*\*";

impl FindWindow {
    /// Returns the names of the two pages, with a line under the chosen one. A click on the second runs its command, which is not implemented yet.
    fn render_pages(theme: &Theme) -> Div {
        let (colors, metrics) = (&theme.colors, &theme.metrics);
        let page = |name: &'static str, label: &'static str, is_chosen: bool| {
            let (text, line) = if is_chosen { (colors.text_primary, colors.accent) } else { (colors.not_implemented_text, colors.tool_window_background) };
            div()
                .id(name)
                .debug_selector(move || name.to_owned())
                .h(to_pixels(metrics.find_page_height))
                .flex()
                .items_center()
                .border_b_2()
                .border_color(to_color(line))
                .text_color(to_color(text))
                .child(label)
        };
        div()
            .flex_none()
            .flex()
            .gap(to_pixels(metrics.find_window_left_inset))
            .child(page("find-window-page-find", FIND_PAGE, true))
            .child(page("find-window-page-replace", REPLACE_PAGE, false).on_click(|_, _, app| run(REPLACE_IN_FILES, &CommandArguments::default(), app)))
    }

    /// Returns the box with the search text and the button that opens the list of earlier texts. Its border says whether the text is wrong.
    fn render_text_box(&self, theme: &Theme, window: &Window, context: &Context<'_, Self>) -> Div {
        let list_button = div()
            .id("find-window-text-list-button")
            .debug_selector(|| "find-window-text-list-button".to_owned())
            .flex_none()
            .h_full()
            .flex()
            .items_center()
            .child(icon("dropdown-arrow", window))
            .on_click(context.listener(|this, _, click_window, click_context| this.open_list(FindChoice::Text, click_window, click_context)));
        dialog_text_box(&self.field, FindChoice::Text.label().into(), window, context)
            .debug_selector(|| "find-window-text".to_owned())
            .flex_none()
            .w_full()
            .h(to_pixels(theme.metrics.find_text_box_height))
            .when(self.message.is_some(), |text_box| text_box.border_color(to_color(theme.colors.wrong_field)))
            .child(list_button)
            .child(recorder(&self.text_box))
    }

    /// Returns the line under the box, which says what is wrong with the text. Its place stays when nothing is, so that the controls below do not move, unless
    /// it takes more than one line.
    fn render_message(&self, theme: &Theme) -> Div {
        let line_height = to_pixels(theme.metrics.dialog_question_line_height);
        div()
            .debug_selector(|| "find-window-message".to_owned())
            .flex_none()
            .min_h(line_height)
            .line_height(line_height)
            .text_color(to_color(theme.colors.wrong_field))
            .children(self.message.clone())
    }

    /// Returns the check box of `choice`, `left` further in than the others.
    fn render_check_box(&self, choice: FindChoice, left: LogicalPixels, context: &Context<'_, Self>) -> Stateful<Div> {
        let theme = ActiveTheme::of(context);
        let (colors, metrics) = (&theme.colors, &theme.metrics);
        let name = SharedString::from(format!("find-window-check-box-{}", choice.name()));
        let selector = name.to_string();
        let is_on = choice.is_on(&self.choices(context).query);
        let (label_color, outline, mark) = if choice.is_implemented() {
            (colors.text_primary, colors.dialog_check_box_outline, colors.dialog_check_box_mark)
        } else {
            (colors.not_implemented_text, colors.not_implemented_text, colors.not_implemented_text)
        };
        let size = (metrics.find_check_box_size, metrics.find_check_box_size);
        div()
            .id(name.clone())
            .debug_selector(move || selector)
            .flex_none()
            .h(to_pixels(metrics.find_check_box_pitch))
            .ml(to_pixels(left))
            .flex()
            .items_center()
            .gap(to_pixels(metrics.find_button_gap))
            .on_click(move |_, _, app| set_choice(choice, if is_on { "false" } else { "true" }, app))
            .child(outlined_check_box(is_on, name, size, outline, mark))
            .child(div().whitespace_nowrap().text_color(to_color(label_color)).child(choice.label()))
    }

    /// Returns the row with the label of `choice` and `drop_down_box` behind it.
    fn render_labelled(choice: FindChoice, drop_down_box: impl IntoElement, theme: &Theme) -> Div {
        let color = if choice.is_implemented() { theme.colors.text_primary } else { theme.colors.not_implemented_text };
        let label = div().flex_none().w(to_pixels(theme.metrics.find_label_width)).whitespace_nowrap().text_color(to_color(color)).child(choice.label());
        div().flex_none().flex().items_center().child(label).child(drop_down_box)
    }

    /// Returns the row Look in: the box and the button that chooses folders.
    fn render_look_in(&self, theme: &Theme, window: &Window, context: &Context<'_, Self>) -> Div {
        let metrics = &theme.metrics;
        let look_in_box = dialog_drop_down_box(self.look_in_label(context).into(), true, window, context)
            .id("find-window-look-in")
            .debug_selector(|| "find-window-look-in".to_owned())
            .flex_1()
            .min_w_0()
            .on_click(context.listener(|this, _, click_window, click_context| this.open_list(FindChoice::LookIn, click_window, click_context)))
            .child(recorder(&self.look_in_box));
        let (label, size) = (CHOOSE_FOLDERS_LABEL.into(), metrics.dialog_text_box_height);
        let choose_folders = DialogButton::new(label, CHOOSE_FOLDERS, CommandArguments::default(), DialogButtonRole::Plain, self.button_focus.clone());
        Self::render_labelled(FindChoice::LookIn, look_in_box, theme)
            .gap(to_pixels(LogicalPixels::new(0.0)))
            .child(self.without_focus(CHOOSE_FOLDERS, choose_folders.with_size(size, size)).ml(to_pixels(metrics.find_button_gap)))
    }

    /// Returns the row File types.
    fn render_file_types(theme: &Theme, window: &Window, app: &App) -> Div {
        let choice = FindChoice::FileTypes;
        let file_types = dialog_drop_down_box(DEFAULT_FILE_TYPES.into(), choice.is_implemented(), window, app)
            .id("find-window-file-types")
            .flex_1()
            .min_w_0()
            .on_click(move |_, _, click_app| set_choice(choice, DEFAULT_FILE_TYPES, click_app));
        Self::render_labelled(choice, file_types, theme)
    }

    /// Returns the buttons that search: the default one stands below the others. In a narrow window, such as a docked one, the others take more than one row.
    fn render_buttons(&self, theme: &Theme, context: &Context<'_, Self>) -> Div {
        let metrics = &theme.metrics;
        let window = context.entity();
        let button = |(command, label): (CommandId, &'static str)| {
            let searching: Entity<Self> = window.clone();
            let role = if command == FIND_ALL { DialogButtonRole::Default } else { DialogButtonRole::Plain };
            let drawn = DialogButton::new(label.into(), command, CommandArguments::default(), role, self.button_focus.clone())
                .with_size(metrics.find_button_width, metrics.find_button_height)
                .pressed_by(move |_, app| Self::search(&searching, command, app))
                .enabled_when(self.can_search());
            self.without_focus(command, drawn).h(to_pixels(metrics.find_button_pitch))
        };
        let (last, first) = SEARCH_BUTTONS.split_last().map_or((None, [].as_slice()), |(last, first)| (Some(*last), first));
        let row = || div().flex().flex_wrap().justify_end().gap_x(to_pixels(metrics.find_button_gap));
        div().flex_none().flex().flex_col().child(row().children(first.iter().copied().map(button))).child(row().children(last.map(button)))
    }

    /// Returns `button`, which runs `command`, in a box that keeps the focus in the box with the text when the button is pressed.
    fn without_focus(&self, command: CommandId, button: DialogButton) -> Div {
        let field = self.field.clone();
        div()
            .flex_none()
            .capture_any_mouse_down(move |_, window, app| {
                window.focus(&field.focus_handle(app), app);
                window.prevent_default();
            })
            .child(button.with_selector(format!("{command}-button")))
    }
}

impl Render for FindWindow {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let metrics = &theme.metrics;
        let (none, indented) = (LogicalPixels::new(0.0), metrics.find_label_width);
        let gap = || div().flex_none().h(to_pixels(metrics.find_button_gap));
        let mut controls = div()
            .flex()
            .flex_col()
            .child(Self::render_pages(&theme))
            .child(gap())
            .child(self.render_text_box(&theme, window, context))
            .child(self.render_message(&theme));
        for choice in FindChoice::ALL {
            controls = match choice {
                FindChoice::Text => controls,
                FindChoice::LookIn => controls.child(gap()).child(self.render_look_in(&theme, window, context)),
                FindChoice::FileTypes => controls.child(gap()).child(Self::render_file_types(&theme, window, context)).child(gap()),
                FindChoice::IncludeExternalItems | FindChoice::IncludeMiscellaneousFiles => controls.child(self.render_check_box(choice, indented, context)),
                FindChoice::Option(_) | FindChoice::AppendResults => controls.child(self.render_check_box(choice, none, context)),
            };
        }
        div()
            .id("find-window")
            .key_context(FIND_KEY_CONTEXT)
            .size_full()
            .overflow_y_scroll()
            .pl(to_pixels(metrics.find_window_left_inset))
            .pr(to_pixels(metrics.find_window_right_inset))
            .child(controls.child(gap()).child(self.render_buttons(&theme, context)))
            .children(self.open_list.as_ref().map(|(_, popup, _)| popup.clone()))
    }
}

/// Returns an element that fills the one it is in and records in `bounds` where that is, so that a list can hang from it.
fn recorder(bounds: &ToolbarButtonBounds) -> impl IntoElement + use<> {
    let recorded = Rc::clone(bounds);
    canvas(move |drawn_at, _, _| recorded.set(Some(drawn_at)), |_, (), _, _| {}).absolute().inset_0()
}
