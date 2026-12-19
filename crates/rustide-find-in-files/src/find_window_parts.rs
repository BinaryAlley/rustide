//! How the window "Find and Replace" is drawn (FINDFILES-002 to FINDFILES-004, FINDFILES-017).

use std::rc::Rc;

use gpui::{
    Context, Div, Entity, Focusable as _, InteractiveElement as _, IntoElement, ParentElement as _, Render, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Window, canvas, div, prelude::FluentBuilder as _,
};
use rustide_commands::{CommandArguments, CommandId};
use rustide_theme::{LogicalPixels, Theme};
use rustide_user_interface::{
    ActiveTheme, DialogButton, DialogButtonRole, ToolbarButtonBounds, dialog_drop_down_box, dialog_text_box, icon, outlined_check_box, to_color, to_pixels,
};

use crate::{
    find_choice::FindChoice,
    find_commands::FIND_KEY_CONTEXT,
    find_page::FindPage,
    find_window::{CHOOSE_FOLDERS_LABEL, FIRST_BUTTONS, FindWindow, set_choice},
    window_commands::CHOOSE_FOLDERS,
};

impl FindWindow {
    /// Returns the names of the two pages, with a line under the one that is `chosen`.
    fn render_pages(chosen: FindPage, theme: &Theme) -> Div {
        let (colors, metrics) = (&theme.colors, &theme.metrics);
        let name = |page: FindPage| {
            let line = if page == chosen { colors.accent } else { colors.tool_window_background };
            let selector = format!("find-window-page-{}", page.name());
            div()
                .id(SharedString::from(selector.clone()))
                .debug_selector(move || selector)
                .h(to_pixels(metrics.find_page_height))
                .flex()
                .items_center()
                .border_b_2()
                .border_color(to_color(line))
                .text_color(to_color(colors.text_primary))
                .child(page.label())
                .on_click(move |_, _, app| set_choice(FindChoice::Page, page.name(), app))
        };
        div().flex_none().flex().gap(to_pixels(metrics.find_window_left_inset)).children(FindPage::ALL.map(name))
    }

    /// Returns the box of `choice`, with the search text, the new one or the file types, and the button that opens the list of earlier texts. `name` is what
    /// tests find it by.
    fn render_text_box(&self, (choice, name): (FindChoice, &'static str), theme: &Theme, window: &Window, context: &Context<'_, Self>) -> Div {
        let (text_box, example) = if choice == FindChoice::NewText {
            (&self.new_text_box, choice.label())
        } else if choice == FindChoice::FileTypes {
            // Its label stands before the box.
            (&self.file_types_box, "")
        } else {
            (&self.text_box, choice.label())
        };
        let button_name = SharedString::from(format!("{name}-list-button"));
        let button_selector = button_name.to_string();
        let list_button = div()
            .id(button_name)
            .debug_selector(move || button_selector)
            .flex_none()
            .h_full()
            .flex()
            .items_center()
            .child(icon("dropdown-arrow", window))
            .on_click(context.listener(move |this, _, click_window, click_context| this.open_list(choice, click_window, click_context)));
        dialog_text_box(&text_box.field, example.into(), window, context)
            .debug_selector(move || name.to_owned())
            .flex_none()
            .w_full()
            .h(to_pixels(theme.metrics.find_text_box_height))
            .child(list_button)
            .child(recorder(&text_box.bounds))
    }

    /// Returns the line under the boxes, which says what is wrong with the text. Its place stays when nothing is, so that the controls below do not move,
    /// unless it takes more than one line.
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
        let choices = self.choices(context);
        let (is_on, is_enabled) = (choice.is_on(&choices, &self.new_text(context)), choice.is_enabled(choices.look_in));
        let (label_color, outline, mark) = match (choice.is_implemented(), is_enabled) {
            (false, _) => (colors.not_implemented_text, colors.not_implemented_text, colors.not_implemented_text),
            (true, false) => (colors.text_disabled, colors.text_disabled, colors.text_disabled),
            (true, true) => (colors.text_primary, colors.dialog_check_box_outline, colors.dialog_check_box_mark),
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
            .when(is_enabled, |enabled| enabled.on_click(move |_, _, app| set_choice(choice, if is_on { "false" } else { "true" }, app)))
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
    fn render_file_types(&self, theme: &Theme, window: &Window, context: &Context<'_, Self>) -> Div {
        let choice = FindChoice::FileTypes;
        let text_box = self.render_text_box((choice, "find-window-file-types"), theme, window, context);
        Self::render_labelled(choice, div().flex_1().min_w_0().child(text_box), theme)
    }

    /// Returns the buttons in two rows. In a narrow window, such as a docked one, they take more.
    fn render_buttons(&self, theme: &Theme, context: &Context<'_, Self>) -> Div {
        let metrics = &theme.metrics;
        let window = context.entity();
        let default_command = self.default_command(context);
        let button = |(command, label): (CommandId, &'static str)| {
            let pressed: Entity<Self> = window.clone();
            let role = if command == default_command { DialogButtonRole::Default } else { DialogButtonRole::Plain };
            let drawn = DialogButton::new(label.into(), command, CommandArguments::default(), role, self.button_focus.clone())
                .with_size(metrics.find_button_width, metrics.find_button_height)
                .pressed_by(move |_, app| Self::press(&pressed, command, app))
                .enabled_when(self.can_run(command, context));
            self.without_focus(command, drawn).h(to_pixels(metrics.find_button_pitch))
        };
        let row = || div().flex().flex_wrap().justify_end().gap_x(to_pixels(metrics.find_button_gap));
        div()
            .flex_none()
            .flex()
            .flex_col()
            .child(row().children(FIRST_BUTTONS.map(button)))
            .child(row().children(self.last_buttons(context).iter().copied().map(button)))
    }

    /// Returns `button`, which runs `command`, in a box that keeps the focus in the box that has it when the button is pressed, or gives it to the one with the
    /// search text.
    fn without_focus(&self, command: CommandId, button: DialogButton) -> Div {
        let (text_focus, other_boxes) = (self.text_box.field.clone(), [self.new_text_box.field.clone(), self.file_types_box.field.clone()]);
        div()
            .flex_none()
            .capture_any_mouse_down(move |_, window, app| {
                if !other_boxes.iter().any(|field| field.focus_handle(app).is_focused(window)) {
                    window.focus(&text_focus.focus_handle(app), app);
                }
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
        let page = self.page(context);
        let mut controls = div().flex().flex_col();
        for choice in FindChoice::ALL.into_iter().filter(|choice| choice.is_on_page(page)) {
            controls = match choice {
                FindChoice::Page => controls.child(Self::render_pages(page, &theme)).child(gap()),
                FindChoice::Text => {
                    let text_box = self.render_text_box((choice, "find-window-text"), &theme, window, context);
                    let is_wrong = self.message.is_some();
                    let marked = text_box.when(is_wrong, |wrong_box| wrong_box.border_color(to_color(theme.colors.wrong_field)));
                    // On the other page the message comes after the second box.
                    controls.child(marked).children((page == FindPage::Find).then(|| self.render_message(&theme)))
                }
                FindChoice::NewText => {
                    let text_box = self.render_text_box((choice, "find-window-new-text"), &theme, window, context);
                    controls.child(text_box.mt(to_pixels(metrics.find_text_box_gap))).child(self.render_message(&theme))
                }
                FindChoice::LookIn => controls.child(gap()).child(self.render_look_in(&theme, window, context)),
                FindChoice::FileTypes => controls.child(gap()).child(self.render_file_types(&theme, window, context)).child(gap()),
                FindChoice::IncludeExternalItems | FindChoice::IncludeMiscellaneousFiles => controls.child(self.render_check_box(choice, indented, context)),
                FindChoice::Option(_) | FindChoice::PreserveCase | FindChoice::AppendResults => controls.child(self.render_check_box(choice, none, context)),
            };
        }
        if page == FindPage::Find {
            // The buttons stand at the same place on both pages.
            controls = controls
                .child(div().flex_none().h(to_pixels(metrics.find_text_box_height)))
                .child(div().flex_none().h(to_pixels(metrics.find_text_box_gap)))
                .child(div().flex_none().h(to_pixels(metrics.find_check_box_pitch)));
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
