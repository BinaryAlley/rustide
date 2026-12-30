//! How the window "Find and Replace" is drawn (FINDFILES-002 to FINDFILES-004, FINDFILES-017).

use std::rc::Rc;

use gpui::{
    Context, Div, Entity, InteractiveElement, IntoElement, ParentElement as _, Render, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _,
    Window, canvas, div, prelude::FluentBuilder as _,
};
use rustide_commands::{CommandArguments, CommandId};
use rustide_theme::{LogicalPixels, Theme};
use rustide_user_interface::{
    ActiveTheme, DialogButton, DialogButtonRole, ScrollArea, ToolbarButtonBounds, dialog_drop_down_box, dialog_text_box, icon, outlined_check_box,
    progress_line, radio_button, to_color, to_pixels,
};

use crate::{
    chosen_part::ChosenPart,
    find_choice::FindChoice,
    find_commands::FIND_KEY_CONTEXT,
    find_control::FindControl,
    find_page::FindPage,
    find_window::{CHOOSE_FOLDERS_LABEL, FIRST_BUTTONS, FindWindow, WrongText, set_choice},
    window_commands::CHOOSE_FOLDERS,
};

impl FindWindow {
    /// Returns the names of the two pages, with a line under the one that is `chosen`.
    fn render_pages(&self, chosen: FindPage, theme: &Theme, context: &Context<'_, Self>) -> Div {
        let (colors, metrics) = (&theme.colors, &theme.metrics);
        let name = |page: FindPage| {
            let line = if page == chosen { colors.accent } else { colors.tool_window_background };
            let selector = format!("find-window-page-{}", page.name());
            let shown = div()
                .id(SharedString::from(selector.clone()))
                .debug_selector(move || selector)
                .h(to_pixels(metrics.find_page_height))
                .flex()
                .items_center()
                .border_b_2()
                .border_color(to_color(line))
                .text_color(to_color(colors.text_primary))
                .child(page.label())
                .on_click(move |_, _, app| set_choice(FindChoice::Page, page.name(), app));
            self.focusable(FindControl::Page(page), shown, context)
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
        } else if choice == FindChoice::LookIn {
            (&self.look_in_box, "")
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
            .on_click(context.listener(move |this, _, click_window, click_context| {
                if let Some(handle) = this.focus_of(FindControl::Choice(choice), click_context) {
                    click_window.focus(&handle, click_context);
                }
                this.open_list(choice, click_window, click_context);
            }));
        let wrong_text = self.message.as_ref().map(|(_, wrong_text)| *wrong_text);
        let marks = [(FindChoice::Text, WrongText::Search), (FindChoice::LookIn, WrongText::LookIn)];
        let is_wrong = marks.into_iter().any(|(marked, text)| marked == choice && wrong_text == Some(text));
        dialog_text_box(&text_box.field, example.into(), window, context)
            .debug_selector(move || name.to_owned())
            .when(is_wrong, |wrong_box| wrong_box.border_color(to_color(theme.colors.wrong_field)))
            .flex_none()
            .w_full()
            .h(to_pixels(theme.metrics.find_text_box_height))
            .child(list_button)
            .child(recorder(&text_box.bounds))
    }

    /// Returns the line under the boxes, which says what is wrong with `text`. Its place stays when nothing is, so that the controls below do not move, unless
    /// it takes more than one line.
    fn render_message(&self, text: WrongText, theme: &Theme) -> Div {
        let line_height = to_pixels(theme.metrics.dialog_question_line_height);
        let message = self.message.as_ref().filter(|(_, wrong_text)| *wrong_text == text).map(|(message, _)| message.clone());
        let is_line_of_message = message.is_some() || (self.message.is_none() && text == WrongText::Search);
        div()
            .when(is_line_of_message, |line| line.debug_selector(|| "find-window-message".to_owned()))
            .flex_none()
            .min_h(line_height)
            .line_height(line_height)
            .text_color(to_color(theme.colors.wrong_field))
            .children(message)
    }

    /// Returns `shown`, which is `control`, in an element that has its focus and draws the outline around it while it has (THEMEDARK-245). gpui clicks the
    /// focused element itself when Enter or Space is released, so the focus is not on the element with the click.
    fn focusable(&self, control: FindControl, shown: Stateful<Div>, context: &Context<'_, Self>) -> Div {
        let outline = div().absolute().inset_0().border_1().border_color(to_color(ActiveTheme::of(context).colors.focus_outline));
        let around = self.without_focus_unless_usable(control, context);
        around
            .when_some(self.control_focus.of(control), InteractiveElement::track_focus)
            .child(shown.relative().children((self.focused == Some(control)).then_some(outline)))
    }

    /// Returns the element around `control`, in which a press of the mouse leaves the focus where it is while the control cannot be used.
    fn without_focus_unless_usable(&self, control: FindControl, context: &Context<'_, Self>) -> Div {
        div().flex_none().when(!self.is_usable(control, context), |unusable| unusable.capture_any_mouse_down(|_, window, _| window.prevent_default()))
    }

    /// Returns the check box of `choice`, `left` further in than the others.
    fn render_check_box(&self, choice: FindChoice, left: LogicalPixels, context: &Context<'_, Self>) -> Div {
        let theme = ActiveTheme::of(context);
        let (colors, metrics) = (&theme.colors, &theme.metrics);
        let name = SharedString::from(format!("find-window-check-box-{}", choice.name()));
        let selector = name.to_string();
        let (is_on, is_enabled) = (self.is_on(choice, context), self.is_enabled(choice, context));
        let (label_color, outline, mark) = match (choice.is_implemented(), is_enabled) {
            (false, _) => (colors.not_implemented_text, colors.not_implemented_text, colors.not_implemented_text),
            (true, false) => (colors.text_disabled, colors.text_disabled, colors.text_disabled),
            (true, true) => (colors.text_primary, colors.dialog_check_box_outline, colors.dialog_check_box_mark),
        };
        let size = (metrics.find_check_box_size, metrics.find_check_box_size);
        let shown = div()
            .id(name.clone())
            .debug_selector(move || selector)
            .flex_none()
            .h(to_pixels(metrics.find_check_box_pitch))
            .flex()
            .items_center()
            .gap(to_pixels(metrics.find_button_gap))
            .when(is_enabled, |enabled| enabled.on_click(move |_, _, app| set_choice(choice, if is_on { "false" } else { "true" }, app)))
            .child(outlined_check_box(is_on, name, size, outline, mark))
            .child(div().whitespace_nowrap().text_color(to_color(label_color)).child(choice.label()));
        // The outline goes around the box and its label, so the row is no wider than they are.
        div().flex_none().flex().ml(to_pixels(left)).child(self.focusable(FindControl::Choice(choice), shown, context))
    }

    /// Returns the round buttons for the parts of the document, one under the other (FINDFILES-087).
    fn render_parts(&self, context: &Context<'_, Self>) -> Div {
        let theme = ActiveTheme::of(context);
        let (colors, metrics) = (&theme.colors, &theme.metrics);
        let chosen = self.choices(context).document_part;
        let button = |part: ChosenPart| {
            let name = SharedString::from(format!("find-window-radio-button-{}", part.name()));
            let selector = name.to_string();
            let is_usable = self.is_usable(FindControl::Part(part), context);
            let (label_color, outline, mark) = if is_usable {
                (colors.text_primary, colors.dialog_check_box_outline, colors.dialog_check_box_mark)
            } else {
                (colors.text_disabled, colors.text_disabled, colors.text_disabled)
            };
            let shown = div()
                .id(name.clone())
                .debug_selector(move || selector)
                .flex_none()
                .h(to_pixels(metrics.find_check_box_pitch))
                .flex()
                .items_center()
                .gap(to_pixels(metrics.find_button_gap))
                .when(is_usable, |enabled| enabled.on_click(move |_, _, app| set_choice(FindChoice::DocumentPart, part.name(), app)))
                .child(radio_button(part == chosen, &name, metrics.find_check_box_size, outline, mark))
                .child(div().whitespace_nowrap().text_color(to_color(label_color)).child(self.part_label(part, context)));
            div().flex_none().flex().child(self.focusable(FindControl::Part(part), shown, context))
        };
        div().flex_none().flex().flex_col().ml(to_pixels(metrics.find_label_width)).children(ChosenPart::ALL.map(button))
    }

    /// Returns the row with the label of `choice` and `drop_down_box` behind it.
    fn render_labelled(choice: FindChoice, drop_down_box: impl IntoElement, theme: &Theme) -> Div {
        let color = if choice.is_implemented() { theme.colors.text_primary } else { theme.colors.not_implemented_text };
        let label = div().flex_none().w(to_pixels(theme.metrics.find_label_width)).whitespace_nowrap().text_color(to_color(color)).child(choice.label());
        div().flex_none().flex().items_center().child(label).child(drop_down_box)
    }

    /// Returns the box of `choice` with the value `label`, which a click opens the list of. `name` is what tests find it by, and `bounds` is where its place is
    /// recorded.
    fn render_drop_down_box(
        &self,
        choice: FindChoice,
        (label, name, bounds): (String, &'static str, &ToolbarButtonBounds),
        window: &Window,
        context: &Context<'_, Self>,
    ) -> Div {
        let theme = ActiveTheme::of(context);
        let control = FindControl::Choice(choice);
        let drop_down_box = dialog_drop_down_box(label.into(), choice.is_implemented(), window, context)
            .id(name)
            .debug_selector(move || name.to_owned())
            .map(|shown| {
                if self.is_usable(control, context) {
                    shown.on_click(context.listener(move |this, _, click_window, click_context| this.open_list(choice, click_window, click_context)))
                } else {
                    shown.text_color(to_color(theme.colors.text_disabled))
                }
            })
            .when(self.focused == Some(control), |focused| focused.border_color(to_color(theme.colors.focus_outline)))
            .child(recorder(bounds));
        // It takes the focus around the box, as `Self::focusable` says.
        let around = self.without_focus_unless_usable(control, context).flex_1().min_w_0();
        around.when_some(self.control_focus.of(control), InteractiveElement::track_focus).child(drop_down_box)
    }

    /// Returns the row below Append Results with the window that results are added to.
    fn render_append_window(&self, theme: &Theme, window: &Window, context: &Context<'_, Self>) -> Div {
        let shown = (self.append_label(context).unguarded().clone(), "find-window-append-window", &self.append_box);
        let append_box = self.render_drop_down_box(FindChoice::AppendWindow, shown, window, context);
        Self::render_labelled(FindChoice::AppendWindow, append_box, theme)
    }

    /// Returns the row Look in: the box and the button that chooses folders.
    fn render_look_in(&self, theme: &Theme, window: &Window, context: &Context<'_, Self>) -> Div {
        let metrics = &theme.metrics;
        let text_box = self.render_text_box((FindChoice::LookIn, "find-window-look-in"), theme, window, context);
        let opened_by_click = text_box
            .id("find-window-look-in-box")
            .on_click(context.listener(|this, _, click_window, click_context| this.look_in_clicked(click_window, click_context)));
        let look_in_box = div().flex_1().min_w_0().child(opened_by_click);
        let (label, size) = (CHOOSE_FOLDERS_LABEL, metrics.dialog_text_box_height);
        let choose_folders = self.render_button((CHOOSE_FOLDERS, label), DialogButtonRole::Plain, context, |button| button.with_size(size, size));
        Self::render_labelled(FindChoice::LookIn, look_in_box, theme)
            .gap(to_pixels(LogicalPixels::new(0.0)))
            .child(choose_folders.ml(to_pixels(metrics.find_button_gap)))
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
            let role = if command == default_command { DialogButtonRole::Accent } else { DialogButtonRole::Plain };
            let is_enabled = self.can_run(command, context);
            let drawn = self.render_button((command, label), role, context, |shown| {
                shown
                    .with_size(metrics.find_button_width, metrics.find_button_height)
                    .pressed_by(move |_, app| Self::press(&pressed, command, app))
                    .enabled_when(is_enabled)
            });
            drawn.h(to_pixels(metrics.find_button_pitch))
        };
        let row = || div().flex().flex_wrap().justify_end().gap_x(to_pixels(metrics.find_button_gap));
        div()
            .flex_none()
            .flex()
            .flex_col()
            .child(row().children(FIRST_BUTTONS.map(button)))
            .child(row().children(self.last_buttons(context).iter().copied().map(button)))
    }

    /// Returns the button that runs `command` and says `label`, after `adapt` gave it its size and what it does.
    fn render_button(
        &self,
        (command, label): (CommandId, &'static str),
        role: DialogButtonRole,
        context: &Context<'_, Self>,
        adapt: impl FnOnce(DialogButton) -> DialogButton,
    ) -> Div {
        let control = FindControl::Button(command);
        let button = self.control_focus.of(control).map(|handle| {
            let plain = DialogButton::new(label.into(), command, CommandArguments::default(), role, handle.clone());
            adapt(plain).with_selector(format!("{command}-button"))
        });
        self.without_focus_unless_usable(control, context).children(button)
    }
}

impl Render for FindWindow {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        self.focused = self.focused_control(window, context);
        let theme = ActiveTheme::of(context);
        let metrics = &theme.metrics;
        let (none, indented) = (LogicalPixels::new(0.0), metrics.find_label_width);
        let gap = || div().flex_none().h(to_pixels(metrics.find_button_gap));
        let page = self.page(context);
        let mut controls = div().flex().flex_col();
        for choice in self.shown(context) {
            controls = match choice {
                FindChoice::Page => controls.child(self.render_pages(page, &theme, context)).child(gap()),
                FindChoice::Text => {
                    let text_box = self.render_text_box((choice, "find-window-text"), &theme, window, context);
                    // On the other page the message comes after the second box.
                    controls
                        .child(self.beside_expressions(choice, text_box, &theme, context))
                        .children((page == FindPage::Find).then(|| self.render_message(WrongText::Search, &theme)))
                }
                FindChoice::NewText => {
                    let text_box = self.render_text_box((choice, "find-window-new-text"), &theme, window, context);
                    let row = self.beside_expressions(choice, text_box, &theme, context).mt(to_pixels(metrics.find_text_box_gap));
                    controls.child(row).child(self.render_message(WrongText::Search, &theme))
                }
                FindChoice::LookIn => {
                    let is_wrong = self.message.as_ref().is_some_and(|(_, wrong_text)| *wrong_text == WrongText::LookIn);
                    let message = is_wrong.then(|| self.render_message(WrongText::LookIn, &theme).ml(to_pixels(indented)));
                    controls.child(gap()).child(self.render_look_in(&theme, window, context)).children(message)
                }
                FindChoice::FileTypes => controls.child(gap()).child(self.render_file_types(&theme, window, context)).child(gap()),
                FindChoice::IncludeExternalItems | FindChoice::IncludeMiscellaneousFiles | FindChoice::IncludeSubfolders => {
                    controls.child(self.render_check_box(choice, indented, context))
                }
                // What follows keeps the distance that it has from File types.
                FindChoice::DocumentPart => controls.child(gap()).child(self.render_parts(context)).child(gap()),
                FindChoice::AppendWindow => controls.child(self.render_append_window(&theme, window, context)),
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
        let progress = self.has_moving_line(context).then(|| progress_line(("find-window-progress", "find-window-progress-part"), context));
        let contents = div()
            .pl(to_pixels(metrics.find_window_left_inset))
            .pr(to_pixels(metrics.find_window_right_inset))
            .child(controls.child(gap()).child(self.render_buttons(&theme, context)));
        // The line stays at the edge when the window is too low for everything and scrolls.
        div()
            .id("find-window")
            .key_context(FIND_KEY_CONTEXT)
            .capture_key_down(context.listener(Self::give_key_to_list))
            .on_key_down(context.listener(Self::press_key))
            .relative()
            .size_full()
            .child(ScrollArea::new("find-window-page", div().size_full(), contents))
            .children(self.open_list.as_ref().map(|list| list.popup.clone()))
            .children(progress)
    }
}

/// Returns an element that fills the one it is in and records in `bounds` where that is, so that a list can hang from it.
pub(crate) fn recorder(bounds: &ToolbarButtonBounds) -> impl IntoElement + use<> {
    let recorded = Rc::clone(bounds);
    canvas(move |drawn_at, _, _| recorded.set(Some(drawn_at)), |_, (), _, _| {}).absolute().inset_0()
}
