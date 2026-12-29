//! The [`OptionsPageView`] type: the page in the options window, which draws all pages the same way (OPTIONS-040, OPTIONS-041).

use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
};

use gpui::{
    AnyElement, App, AppContext as _, Bounds, Context, Div, ElementId, Entity, FocusHandle, Focusable as _, FontWeight, Hsla, InteractiveElement as _,
    IntoElement as _, ParentElement as _, Pixels, ScrollHandle, SharedString, StatefulInteractiveElement as _, Styled, Subscription, Window, canvas, div,
    point, prelude::FluentBuilder as _, px, transparent_black,
};
use rustide_commands::{CommandArguments, CommandId};
use rustide_theme::Theme;

use crate::{
    ActiveTheme, DialogButton, DialogButtonRole, OptionsChoice, OptionsSetting, TextField, TextFieldEvent, dialog_drop_down_box,
    dialog_text_box::{dialog_number_box, dialog_text_box, dialog_text_box_frame},
    dialog_text_field_style,
    list_scroll_bar::ListScrollBar,
    options_commands::{ACCEPT_OPTIONS, CANCEL_OPTIONS},
    options_contents::{ShownButton, ShownCheckBox, ShownChoice, ShownControl, ShownHeading, ShownItem, ShownNumber, description_of},
    options_dialog::{OptionsDialog, run, set, switch},
    options_list_view::ListPlace,
    options_tree::OptionsNode,
    options_window::OptionsWindow,
    outlined_check_box,
    text_measure::text_width,
    to_color, to_pixels,
    triangle::triangle,
};

/// The page that is shown, with where it is scrolled to and the focus of its controls.
#[derive(Debug, Default)]
pub(crate) struct OptionsPageView {
    /// The entry that is shown.
    page: Option<&'static str>,
    /// The focus of each control, from top to bottom, also of those that nobody can use now, so that each keeps its own. That of a box for a number is the
    /// focus of the field in it.
    focus_handles: Vec<FocusHandle>,
    /// The fields in the boxes for numbers and texts, by the names of their settings and of the boxes.
    fields: BTreeMap<&'static str, BoxField>,
    /// Where each list is scrolled to, by its name.
    lists: BTreeMap<&'static str, ListPlace>,
    /// Where each control was drawn last.
    control_bounds: Rc<RefCell<Vec<Bounds<Pixels>>>>,
    /// Whether the page still has to scroll to the control that has the focus. It does so when that control is drawn, because nobody knows before where a
    /// control stands on a page that was not shown yet.
    is_revealing_focus: Rc<Cell<bool>>,
    /// Where the page is scrolled to.
    scroll: ScrollHandle,
    /// Its scroll bar.
    scroll_bar: ListScrollBar,
}

/// The field in a box for a number or a text, which tells the window what is typed into it.
#[derive(Debug)]
struct BoxField {
    /// The field.
    field: Entity<TextField>,
    /// Its focus.
    focus_handle: FocusHandle,
    /// The subscription to what the user does in it.
    _subscription: Subscription,
}

/// What stands in a box for a number or a text, and what typing into it does.
struct BoxContent {
    /// The name of its setting, or of the box.
    name: &'static str,
    /// The text.
    text: String,
    /// The limits of a number, if it is one.
    limits: Option<(i64, i64)>,
    /// Whether the user can change it.
    is_enabled: bool,
    /// The command that takes a text over; a number changes its setting.
    command: Option<CommandId>,
}

impl BoxContent {
    /// Returns what stands in the box `control`; `None` when it is no box, or one of a setting that does not exist yet.
    fn of(control: &ShownControl<'_>) -> Option<Self> {
        match control {
            ShownControl::Number(number) => {
                let (name, text) = number.declared.setting().zip(number.text.as_ref())?;
                Some(Self { name, text: text.to_string(), limits: number.limits, is_enabled: number.is_enabled, command: None })
            }
            ShownControl::TextBox(shown) => Some(Self {
                name: shown.text_box.name,
                text: shown.text_box.text.clone(),
                limits: None,
                is_enabled: shown.is_enabled,
                command: Some(shown.text_box.command),
            }),
            ShownControl::CheckBox(_) | ShownControl::Choice(_) | ShownControl::Button(_) | ShownControl::List(_) => None,
        }
    }
}

impl BoxField {
    /// Creates the field for `content`. What is typed changes the setting in the window at once, or goes to the feature; Enter presses OK and Esc closes the
    /// window, as everywhere in it (OPTENV-024). The field is for the user only, as the whole window is (OPTIONS-082).
    fn new(content: &BoxContent, context: &mut Context<'_, OptionsDialog>) -> Self {
        let style = dialog_text_field_style(context);
        let field = context.new(|field_context| TextField::new(&content.text, style, field_context).keeping_focus().for_user_only());
        let (name, command) = (content.name, content.command);
        let subscription = context.subscribe(&field, move |_, changed, event: &TextFieldEvent, dialog_context| match event {
            TextFieldEvent::Changed => {
                let typed = changed.read(dialog_context).text().to_owned();
                match command {
                    Some(command) => run(command, &CommandArguments::default().with("text", typed), dialog_context),
                    None => set(name, typed, dialog_context),
                }
            }
            TextFieldEvent::Submitted(_) => run(ACCEPT_OPTIONS, &CommandArguments::default(), dialog_context),
            TextFieldEvent::Cancelled => run(CANCEL_OPTIONS, &CommandArguments::default(), dialog_context),
        });
        let focus_handle = field.focus_handle(context);
        Self { field, focus_handle, _subscription: subscription }
    }

    /// Shows `content` in the field, and lets the user change it only while the box is enabled. What the user typed stays as it was typed while it means the
    /// same number, so that "07" does not become "7" below the caret (OPTENV-024).
    fn show(&self, content: &BoxContent, app: &mut App) {
        let number_of = |digits: &str| content.limits.and_then(|limits| ShownNumber::number_of(digits, limits));
        let text = content.text.as_str();
        self.field.update(app, |field, field_context| {
            let is_shown = field.text() == text || number_of(field.text()).is_some_and(|typed| Some(typed) == number_of(text));
            if !is_shown {
                field.set_text(text, field_context);
            }
            if field.is_enabled() != content.is_enabled {
                field.set_enabled(content.is_enabled, field_context);
            }
        });
    }
}
impl OptionsPageView {
    /// Shows the entry `page`, on which `items` are. Another page starts at its top, with controls of its own.
    pub(crate) fn show(&mut self, page: Option<&'static str>, items: &[ShownItem], context: &mut Context<'_, OptionsDialog>) {
        if page != self.page {
            self.page = page;
            self.focus_handles.clear();
            self.fields.clear();
            self.lists.clear();
            self.control_bounds.borrow_mut().clear();
            self.is_revealing_focus.set(false);
            self.scroll = ScrollHandle::new();
        }
        let controls = ShownItem::controls(items);
        self.focus_handles.resize_with(controls.len(), || context.focus_handle());
        self.control_bounds.borrow_mut().resize(controls.len(), Bounds::default());
        let focus_of_fields: Vec<FocusHandle> = self.fields.values().map(|shown| shown.focus_handle.clone()).collect();
        let mut shown_boxes = BTreeSet::new();
        for (control, focus_handle) in controls.iter().zip(&mut self.focus_handles) {
            match BoxContent::of(control) {
                Some(content) => {
                    let field = self.fields.entry(content.name).or_insert_with(|| BoxField::new(&content, context));
                    field.show(&content, context);
                    *focus_handle = field.focus_handle.clone();
                    shown_boxes.insert(content.name);
                }
                // A control that stands where a box stood before gets a focus of its own.
                None if focus_of_fields.contains(focus_handle) => *focus_handle = context.focus_handle(),
                None => {}
            }
        }
        self.fields.retain(|name, _| shown_boxes.contains(name));
        let metrics = ActiveTheme::of(context).metrics;
        for control in &controls {
            if let ShownControl::List(shown) = control {
                self.lists.entry(shown.list.name).or_default().follow(&shown.list, &metrics);
            }
        }
    }

    /// Returns where the list `name` is scrolled to.
    pub(crate) fn scroll_of_list(&self, name: &str) -> Option<ScrollHandle> {
        self.lists.get(name).map(ListPlace::scroll)
    }

    /// Returns the scroll bar of the list `name`.
    pub(crate) fn bar_of_list(&self, name: &str) -> Option<&ListScrollBar> {
        self.lists.get(name).map(ListPlace::bar)
    }

    /// Returns the scroll bar of the list `name`, for the drag of its thumb.
    pub(crate) fn list_bar(&mut self, name: &'static str) -> &mut ListScrollBar {
        self.lists.entry(name).or_default().bar_mut()
    }

    /// Returns the box `name` for a text, with its field in it.
    pub(crate) fn box_of_field(&self, name: &str, window: &Window, app: &App) -> Option<Div> {
        self.fields.get(name).map(|shown| dialog_text_box(&shown.field, SharedString::default(), window, app))
    }

    /// Returns where the control number `index`, counted from the top, was drawn last.
    pub(crate) fn bounds_of(&self, index: usize) -> Option<Bounds<Pixels>> {
        self.control_bounds.borrow().get(index).copied()
    }

    /// Gives the focus to the box for the number of `setting`, if the page has one. The page scrolls to the box when it is drawn next (OPTIONS-054).
    pub(crate) fn focus_number(&self, setting: &str, window: &mut Window, app: &mut App) {
        if let Some(number) = self.fields.get(setting) {
            window.focus(&number.focus_handle, app);
            self.is_revealing_focus.set(true);
        }
    }

    /// Returns the focus of every control in `items`, what the page shows, that does something now (OPTIONS-065).
    pub(crate) fn usable_controls(&self, items: &[ShownItem]) -> Vec<FocusHandle> {
        let controls = ShownItem::controls(items).into_iter().zip(&self.focus_handles);
        controls.filter(|(control, _)| control.is_usable()).map(|(_, focus_handle)| focus_handle.clone()).collect()
    }

    /// Returns the control in `items`, what the page shows, that has the focus.
    pub(crate) fn focused_control<'item>(&self, items: &'item [ShownItem], window: &Window) -> Option<ShownControl<'item>> {
        let mut controls = ShownItem::controls(items).into_iter().zip(&self.focus_handles);
        controls.find(|(_, focus_handle)| focus_handle.is_focused(window)).map(|(control, _)| control)
    }

    /// Scrolls just as far as it takes to show the control that has the focus, if one has.
    pub(crate) fn scroll_to_focus(&self, window: &Window) {
        let focused = self.focus_handles.iter().position(|focus_handle| focus_handle.is_focused(window));
        if let Some(control) = focused.and_then(|index| self.control_bounds.borrow().get(index).copied()) {
            scroll_into_view(&self.scroll, control);
        }
    }

    /// Returns the area with the page `page` and its scroll bar. `items` is what is on the page.
    pub(crate) fn render(
        &self,
        page: Option<&OptionsNode>,
        items: &[ShownItem],
        theme: &Theme,
        window: &Window,
        context: &Context<'_, OptionsDialog>,
    ) -> AnyElement {
        let is_scrolling = self.scroll_bar.is_needed(&self.scroll);
        let scroll_bar = is_scrolling.then(|| self.scroll_bar.render(&self.scroll, "options-page-scroll-bar", scroll_bar_of, theme, context));
        let right = if is_scrolling { ListScrollBar::WIDTH + theme.metrics.options_item_gap.get() } else { 0.0 };
        let contents = match page.and_then(|shown| Some((shown.name, OptionsWindow::notice(shown)?))) {
            Some((name, notice)) => render_notice(name, notice, theme),
            None => PageRenderer { view: self, theme, window, context, next_control: 0 }.items(items),
        };
        let scrolled = div().id("options-page-contents").size_full().overflow_y_scroll().track_scroll(&self.scroll).pr(px(right)).child(contents);
        div()
            .debug_selector(|| "options-page".to_owned())
            .relative()
            .flex_1()
            .min_w_0()
            .child(scrolled)
            .child(self.scroll_bar.keep_in_step(&self.scroll, is_scrolling, context))
            .children(scroll_bar)
            .into_any_element()
    }
}

/// Scrolls `scroll` just as far as it takes to show `control`, and returns whether that moved anything.
pub fn scroll_into_view(scroll: &ScrollHandle, control: Bounds<Pixels>) -> bool {
    let (view, offset) = (scroll.bounds(), scroll.offset());
    let hidden = if control.top() < view.top() { control.top() - view.top() } else { (control.bottom() - view.bottom()).max(px(0.0)) };
    scroll.set_offset(point(offset.x, offset.y - hidden));
    hidden != px(0.0)
}

/// Draws the items of a page.
pub(crate) struct PageRenderer<'page> {
    /// The page, with the focus of its controls.
    pub(crate) view: &'page OptionsPageView,
    /// The theme.
    pub(crate) theme: &'page Theme,
    /// The window.
    pub(crate) window: &'page Window,
    /// The dialog that the page is in.
    pub(crate) context: &'page Context<'page, OptionsDialog>,
    /// The number of the next control, counted from the top as in [`ShownItem::controls`].
    pub(crate) next_control: usize,
}

impl PageRenderer<'_> {
    /// Returns `items` below each other. Buttons that follow each other stand side by side, so does a text after a link, and check boxes are as close as the
    /// lines of a list. Rows with a label and a box that follow each other have their boxes in one line (OPTENV-024).
    fn items(&mut self, items: &[ShownItem]) -> Div {
        let metrics = &self.theme.metrics;
        let mut column = div().w_full().flex().flex_col();
        let is_one_row = |first: &ShownItem, second: &ShownItem| {
            matches!((first, second), (ShownItem::Button(_), ShownItem::Button(_)) | (ShownItem::Link(_), ShownItem::Text(_)))
        };
        let box_starts = self.box_starts(items);
        let mut box_start = box_starts.iter().copied();
        for (index, row_items) in items.chunk_by(is_one_row).enumerate() {
            let is_line = matches!(row_items, [ShownItem::CheckBox(_) | ShownItem::Number(_) | ShownItem::Choice(_) | ShownItem::TextBox(_)]);
            let gap = if index == 0 || is_line { 0.0 } else { metrics.options_item_gap.get() };
            let mut row = div().w_full().flex_none().mt(px(gap)).flex().flex_row().flex_wrap().gap(px(metrics.options_button_gap.get()));
            for item in row_items {
                let start = box_start.next().unwrap_or_default();
                row = match item {
                    ShownItem::Text(text) if row_items.len() > 1 => row.child(div().text_color(to_color(self.theme.colors.text_secondary)).child(text.clone())),
                    ShownItem::Text(_)
                    | ShownItem::CheckBox(_)
                    | ShownItem::Number(_)
                    | ShownItem::Choice(_)
                    | ShownItem::Group { .. }
                    | ShownItem::Button(_)
                    | ShownItem::Link(_)
                    | ShownItem::List(_)
                    | ShownItem::TextBox(_) => row.child(self.item(item, start)),
                };
            }
            column = column.child(row);
        }
        column
    }

    /// Returns for each of `items` how far from the left side of the page its box starts: the widest label of the rows with a box that follow each other,
    /// with the indent of its row, and the space after a label. It means nothing for an item without a box.
    fn box_starts(&self, items: &[ShownItem]) -> Vec<Pixels> {
        let metrics = &self.theme.metrics;
        let label_end = |item: &ShownItem| {
            let declared = match item {
                ShownItem::Number(number) => &number.declared,
                ShownItem::Choice(choice) => &choice.declared,
                ShownItem::TextBox(shown) => return Some(text_width(self.window, self.theme, shown.text_box.label).ceil()),
                ShownItem::Text(_) | ShownItem::CheckBox(_) | ShownItem::Group { .. } | ShownItem::Button(_) | ShownItem::Link(_) | ShownItem::List(_) => {
                    return None;
                }
            };
            Some(self.indent_of(declared) + text_width(self.window, self.theme, &label_of(declared)).ceil())
        };
        let ends: Vec<Option<Pixels>> = items.iter().map(label_end).collect();
        let mut starts = Vec::with_capacity(ends.len());
        for rows in ends.chunk_by(|first, second| first.is_some() == second.is_some()) {
            let widest = rows.iter().flatten().fold(px(0.0), |widest, end| widest.max(*end));
            starts.extend(rows.iter().map(|_| widest + to_pixels(metrics.options_box_label_gap)));
        }
        starts
    }

    /// Returns `item`, drawn, with its box `box_start` from the left side of the page if it has one.
    fn item(&mut self, item: &ShownItem, box_start: Pixels) -> AnyElement {
        match item {
            ShownItem::Text(text) => {
                let below = px(self.theme.metrics.options_item_gap.get());
                div().w_full().pb(below).text_color(to_color(self.theme.colors.text_secondary)).child(text.clone()).into_any_element()
            }
            ShownItem::CheckBox(check_box) => self.setting(check_box),
            ShownItem::Number(number) => self.number(number, box_start),
            ShownItem::Choice(choice) => self.choice(choice, box_start),
            ShownItem::Group { heading, items } => self.group(heading.as_ref(), items),
            ShownItem::Button(button) => self.button(button),
            ShownItem::Link(link) => self.link(link),
            ShownItem::List(list) => self.list(list),
            ShownItem::TextBox(shown) => self.text_box(shown, box_start),
        }
    }

    /// Returns the check box `shown` with its description below it, further in when it depends on the one above.
    fn setting(&mut self, shown: &ShownCheckBox) -> AnyElement {
        let metrics = &self.theme.metrics;
        let label_start = metrics.options_check_box_size.get() + metrics.options_check_box_label_gap.get();
        let description = self.description(&shown.declared, shown.is_enabled, label_start);
        let indent = self.indent_of(&shown.declared);
        div().w_full().pl(indent).flex().flex_col().items_start().child(self.check_box(shown)).children(description).into_any_element()
    }

    /// Returns how much further in the row of `declared` stands than the rows around it.
    fn indent_of(&self, declared: &OptionsSetting) -> Pixels {
        if declared.is_indented() { to_pixels(self.theme.metrics.options_dependent_indent) } else { px(0.0) }
    }

    /// Returns the description of `declared`, if it has one, `label_start` further in than its row starts. It is dimmed while the setting cannot be changed.
    fn description(&self, declared: &OptionsSetting, is_enabled: bool, label_start: f32) -> Option<Div> {
        let (colors, metrics) = (&self.theme.colors, &self.theme.metrics);
        let text = description_of(declared)?;
        let is_dimmed = declared.is_implemented() && !is_enabled;
        let color = if is_dimmed { colors.text_disabled } else { colors.text_secondary };
        let selector = format!("options-description-{}", name_of(declared));
        let lines = div().debug_selector(move || selector).w_full().text_color(to_color(color)).child(text);
        Some(div().w_full().pl(px(label_start)).pb(px(metrics.options_item_gap.get())).child(lines))
    }

    /// Returns the color of the label of `declared` and of what stands in its box: red while it is not implemented, dimmed while it cannot be changed.
    fn text_color_of(&self, declared: &OptionsSetting, is_enabled: bool) -> Hsla {
        let colors = &self.theme.colors;
        to_color(match (declared.is_implemented(), is_enabled) {
            (false, _) => colors.not_implemented_text,
            (true, false) => colors.text_disabled,
            (true, true) => colors.text_primary,
        })
    }

    /// Returns a row with the label of `declared` and `control`, its box, which starts `box_start` from the left side of the page, and below them
    /// `message`, what is wrong with its input, and its description.
    fn boxed_setting(&self, declared: &OptionsSetting, is_enabled: bool, box_start: Pixels, control: Div, message: Option<Div>) -> AnyElement {
        let metrics = &self.theme.metrics;
        let name = name_of(declared);
        let indent = self.indent_of(declared);
        let label = div()
            .debug_selector(move || format!("options-label-{name}"))
            .flex_none()
            .w(box_start - indent - to_pixels(metrics.options_box_label_gap))
            .mr(to_pixels(metrics.options_box_label_gap))
            .text_color(self.text_color_of(declared, is_enabled))
            .child(label_of(declared));
        let row = div().debug_selector(move || format!("options-setting-{name}")).flex().flex_row().items_center().child(label).child(control);
        div()
            .w_full()
            .pl(indent)
            .py(px(metrics.options_box_row_gap.get() / 2.0))
            .flex()
            .flex_col()
            .items_start()
            .child(row)
            .children(message)
            .children(self.description(declared, is_enabled, 0.0).map(|description| description.pt(px(metrics.options_box_row_gap.get()))))
            .into_any_element()
    }

    /// Returns the box for a number `shown` right of its label, with its digits at its right side. Once the focus has left it, or OK was refused because of
    /// it, wrong input has the warning border and a line below the box that says what is wrong (OPTIONS-054).
    fn number(&mut self, shown: &ShownNumber, box_start: Pixels) -> AnyElement {
        let (colors, metrics) = (&self.theme.colors, &self.theme.metrics);
        let name = name_of(&shown.declared);
        let (focus_handle, _, bounds) = self.next_control();
        let field = shown.declared.setting().and_then(|setting| self.view.fields.get(setting));
        let is_focused = focus_handle.is_some_and(|handle| handle.is_focused(self.window));
        let is_refused = OptionsWindow::refusal(self.context).is_some_and(|(_, refused)| shown.declared.setting() == Some(refused));
        let message = shown.message().filter(|_| !is_focused || is_refused);
        let frame = match field {
            Some(number) => dialog_number_box(&number.field, self.window, self.context),
            None => dialog_text_box_frame(false, self.theme),
        };
        let frame = frame
            .debug_selector(move || format!("options-box-{name}"))
            .w(to_pixels(if shown.declared.unit().is_some() { metrics.options_step_box_width } else { metrics.options_number_box_width }))
            .h(to_pixels(metrics.options_box_height))
            .text_color(self.text_color_of(&shown.declared, shown.is_enabled))
            .when(message.is_some(), |wrong| wrong.border_color(to_color(colors.options_wrong_input_border)))
            .when(shown.declared.unit().is_some(), |stepped| stepped.pr(to_pixels(metrics.options_step_width)).child(self.step_arrows(shown)));
        let line = message.map(|text| self.wrong_input(name, text));
        let unit = shown.declared.unit().map(|unit| {
            div()
                .debug_selector(move || format!("options-unit-{name}"))
                .flex_none()
                .ml(to_pixels(metrics.options_box_label_gap))
                .text_color(self.text_color_of(&shown.declared, shown.is_enabled))
                .child(unit)
        });
        let number_box = div().relative().flex_none().child(frame).child(bounds);
        let control = div().flex_none().flex().flex_row().items_center().child(number_box).children(unit);
        self.boxed_setting(&shown.declared, shown.is_enabled, box_start, control, line)
    }

    /// Returns the two arrows above each other at the right end of the number box `shown`. A click on one takes a step (OPTIONS-044).
    fn step_arrows(&self, shown: &ShownNumber) -> Div {
        let metrics = &self.theme.metrics;
        let name = name_of(&shown.declared);
        let color = self.text_color_of(&shown.declared, shown.is_enabled);
        let arrow = |is_up: bool| {
            let direction = if is_up { "up" } else { "down" };
            let selector = format!("options-step-{direction}-{name}");
            let shape = triangle(
                move |bounds| {
                    let (base, tip) = if is_up { (bounds.bottom(), bounds.top()) } else { (bounds.top(), bounds.bottom()) };
                    [point(bounds.left(), base), point(bounds.center().x, tip), point(bounds.right(), base)]
                },
                color,
            );
            let stepped = shown.declared.setting().zip(shown.step(is_up));
            div()
                .id(ElementId::Name(selector.clone().into()))
                .debug_selector(move || selector)
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .child(div().w(to_pixels(metrics.options_step_arrow_width)).h(to_pixels(metrics.options_step_arrow_height)).child(shape.size_full()))
                .when_some(stepped, |enabled, (setting, value)| enabled.on_click(move |_, _, click_app| set(setting, value.to_string(), click_app)))
        };
        div().absolute().top_0().bottom_0().right_0().w(to_pixels(metrics.options_step_width)).flex().flex_col().children([arrow(true), arrow(false)])
    }

    /// Returns the list `shown` right of its label: a drop-down box with the name of the chosen entry, as wide as the longest entry needs. A click on it
    /// opens the list below it (OPTENV-024).
    fn choice(&mut self, shown: &ShownChoice, box_start: Pixels) -> AnyElement {
        let (colors, metrics) = (&self.theme.colors, &self.theme.metrics);
        let name = name_of(&shown.declared);
        let (focus_handle, _, bounds) = self.next_control();
        let is_focused = focus_handle.as_ref().is_some_and(|handle| handle.is_focused(self.window));
        let chosen: SharedString = shown.chosen.map_or_else(SharedString::default, |entry| entry.name.into());
        let opened = shown.declared.setting().filter(|_| shown.is_enabled);
        let frame = dialog_drop_down_box(chosen, shown.declared.is_implemented(), self.window, self.context)
            .id(ElementId::Name(format!("options-box-{name}").into()))
            .debug_selector(move || format!("options-box-{name}"))
            .w(self.choice_box_width(shown.choices))
            .h(to_pixels(metrics.options_box_height))
            .when(shown.declared.is_implemented(), |implemented| implemented.text_color(self.text_color_of(&shown.declared, shown.is_enabled)))
            .when(is_focused, |focused| focused.border_color(to_color(colors.focus_outline)))
            .when_some(opened, |enabled, setting| {
                enabled.on_click(self.context.listener(move |dialog, _, click_window, click_context| dialog.open_list(setting, click_window, click_context)))
            });
        let control = focusable(focus_handle.filter(|_| opened.is_some())).flex_none().child(frame).child(bounds);
        self.boxed_setting(&shown.declared, shown.is_enabled, box_start, control, None)
    }

    /// Returns how wide the box of a list with the entries `choices` is: what its longest entry needs, and not less than the smallest width of such a box.
    fn choice_box_width(&self, choices: &[OptionsChoice]) -> Pixels {
        let metrics = &self.theme.metrics;
        let longest = choices.iter().map(|entry| text_width(self.window, self.theme, entry.name).ceil()).fold(px(0.0), Pixels::max);
        // The inset before the text, the same again between the text and the arrow, which also holds the border, and the arrow.
        let around = to_pixels(metrics.dialog_text_box_text_inset) * 2.0 + to_pixels(metrics.icon_size);
        (longest + around).max(to_pixels(metrics.options_choice_box_minimum_width))
    }

    /// Returns the check box `shown` with its label. A click on either switches it (OPTIONS-041).
    fn check_box(&mut self, shown: &ShownCheckBox) -> Div {
        let (colors, metrics) = (&self.theme.colors, &self.theme.metrics);
        let (color, box_outline, box_mark) = match (shown.declared.is_implemented(), shown.is_enabled) {
            (false, _) => (colors.not_implemented_text, colors.not_implemented_text, colors.not_implemented_text),
            (true, false) => (colors.text_disabled, colors.text_disabled, colors.text_disabled),
            (true, true) => (colors.text_primary, colors.dialog_check_box_outline, colors.dialog_check_box_mark),
        };
        let name = name_of(&shown.declared);
        let label = label_of(&shown.declared);
        // The outline above the label and the one below it belong to the row, with the focus and without it (THEMEDARK-248).
        let outline_width = metrics.options_control_outline.get();
        let (box_size, line_height) = (metrics.options_check_box_size, metrics.options_row_height.get() - 2.0 * outline_width);
        let box_name = format!("options-check-box-{name}");
        let square = outlined_check_box(shown.value == Some(true), box_name.clone(), (box_size, box_size), box_outline, box_mark)
            .debug_selector(move || box_name)
            .mt(px((line_height - box_size.get()) / 2.0));
        let (focus_handle, outline, bounds) = self.next_control();
        let new_mark = shown.declared.is_new().then(|| {
            div().debug_selector(move || format!("options-new-mark-{name}")).flex_none().text_color(to_color(self.theme.colors.options_new_mark)).child("New")
        });
        let switched = shown.declared.setting().zip(shown.value).filter(|_| shown.is_enabled);
        let control = div()
            .id(ElementId::Name(format!("options-setting-{name}").into()))
            .debug_selector(move || format!("options-setting-{name}"))
            .flex()
            .flex_row()
            .items_start()
            .gap(px(metrics.options_check_box_label_gap.get()))
            .border(px(outline_width))
            .border_color(outline)
            .text_color(to_color(color))
            .line_height(px(line_height))
            .child(square)
            .child(div().min_w_0().child(label))
            .children(new_mark)
            .when_some(switched, |enabled, (setting, is_on)| enabled.on_click(move |_, _, click_app| switch(setting, !is_on, click_app)));
        focusable(focus_handle.filter(|_| switched.is_some())).child(control).child(bounds)
    }

    /// Returns a frame around `items` with `heading` in its top line (OPTIONS-040).
    fn group(&mut self, heading: Option<&ShownHeading>, items: &[ShownItem]) -> AnyElement {
        let metrics = &self.theme.metrics;
        let (inset, half_line) = (px(metrics.options_group_inset.get()), px(metrics.options_row_height.get() / 2.0));
        let heading = heading.map(|heading| {
            let contents = match heading {
                ShownHeading::Text(name) => div().line_height(px(metrics.options_row_height.get())).child(*name),
                ShownHeading::CheckBox(check_box) => self.check_box(check_box),
            };
            let start = px(metrics.options_group_heading_start.get());
            let padding = px(metrics.options_group_heading_padding.get());
            div().absolute().top(-half_line).left(start).px(padding).bg(to_color(self.theme.colors.dialog_fill)).child(contents)
        });
        let top = if heading.is_some() { half_line } else { px(0.0) };
        div()
            .relative()
            .w_full()
            .mt(top)
            .pt(top.max(inset))
            .pb(inset)
            .px(inset)
            // gpui draws the border of an element over what is in it, so the frame is an element of its own below the heading.
            .child(div().absolute().inset_0().border_1().border_color(to_color(self.theme.colors.options_group_border)))
            .child(self.items(items))
            .children(heading)
            .into_any_element()
    }

    /// Returns the button `shown`.
    fn button(&mut self, shown: &ShownButton) -> AnyElement {
        let (focus_handle, _, bounds) = self.next_control();
        let button = focus_handle.map(|handle| {
            DialogButton::new(shown.label.into(), shown.command, CommandArguments::default(), DialogButtonRole::Plain, handle)
                .with_minimum_width(self.theme.metrics.options_button_width)
                .with_selector(format!("options-button-{}", shown.label))
                .enabled_when(shown.is_enabled && shown.is_implemented)
        });
        div().relative().children(button).child(bounds).into_any_element()
    }

    /// Returns the link `shown`.
    fn link(&mut self, shown: &ShownButton) -> AnyElement {
        let colors = &self.theme.colors;
        let is_usable = ShownControl::Button(shown).is_usable();
        let color = match (shown.is_implemented, shown.is_enabled) {
            (false, _) => colors.not_implemented_text,
            (true, false) => colors.link_disabled_text,
            (true, true) => colors.link_text,
        };
        let (label, command) = (shown.label, shown.command);
        let (focus_handle, outline, bounds) = self.next_control();
        let link = div()
            .id(ElementId::Name(format!("options-link-{label}").into()))
            .debug_selector(move || format!("options-link-{label}"))
            .border_1()
            .border_color(outline)
            .text_color(to_color(color))
            .child(label)
            .when(is_usable, |usable| {
                usable.cursor_pointer().hover(Styled::underline).on_click(move |_, _, click_app| run(command, &CommandArguments::default(), click_app))
            });
        focusable(focus_handle.filter(|_| is_usable)).child(link).child(bounds).into_any_element()
    }

    /// Returns the focus of the next control, the color of the outline around it, and what notes where it is drawn.
    pub(crate) fn next_control(&mut self) -> (Option<FocusHandle>, Hsla, AnyElement) {
        let index = self.next_control;
        self.next_control += 1;
        let focus_handle = self.view.focus_handles.get(index).cloned();
        let is_focused = focus_handle.as_ref().is_some_and(|handle| handle.is_focused(self.window));
        let outline = if is_focused { to_color(self.theme.colors.focus_outline) } else { transparent_black() };
        let control_bounds = Rc::clone(&self.view.control_bounds);
        let revealed = is_focused.then(|| (Rc::clone(&self.view.is_revealing_focus), self.view.scroll.clone(), self.context.entity_id()));
        let note = move |drawn: Bounds<Pixels>, _: &mut Window, app: &mut App| {
            if let Some(bounds) = control_bounds.borrow_mut().get_mut(index) {
                *bounds = drawn;
            }
            let Some((is_revealing_focus, scroll, dialog)) = revealed else { return };
            // The page was laid out before anybody knew where the control stands, so it is drawn once more where it is scrolled to now.
            if is_revealing_focus.take() && scroll_into_view(&scroll, drawn) {
                app.defer(move |after_drawing| after_drawing.notify(dialog));
            }
        };
        (focus_handle, outline, canvas(note, |_, (), _, _| {}).absolute().inset_0().into_any_element())
    }
}

/// Returns what the elements of the control of `declared` are named after: its setting, or its label while it has none.
fn name_of(declared: &OptionsSetting) -> &'static str {
    declared.setting().unwrap_or_else(|| declared.label())
}

/// Returns the label of `declared` as it is drawn, which says when a change needs a restart (OPTIONS-042).
fn label_of(declared: &OptionsSetting) -> SharedString {
    let label = declared.label();
    if declared.is_restart_required() { format!("{label} (requires restart)").into() } else { SharedString::new_static(label) }
}

/// Returns the scroll bar of the page in `dialog`.
const fn scroll_bar_of(dialog: &mut OptionsDialog) -> &mut ListScrollBar {
    &mut dialog.page().scroll_bar
}

/// Returns the element around a control, which has the focus `focus_handle` while the control can be used. gpui clicks the focused element itself when Enter or
/// Space is released, so the element with the focus is not the one that is clicked.
pub(crate) fn focusable(focus_handle: Option<FocusHandle>) -> Div {
    div().relative().max_w_full().when_some(focus_handle, |element, handle| element.track_focus(&handle))
}

/// Returns what a red entry shows in place of contents: its name `name` and the sentence `notice` (OPTIONS-032).
fn render_notice(name: &'static str, notice: &'static str, theme: &Theme) -> Div {
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(theme.metrics.options_item_gap.get()))
        .child(div().font_weight(FontWeight::BOLD).child(name))
        .child(div().text_color(to_color(theme.colors.text_secondary)).child(notice))
}
