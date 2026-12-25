//! How the box Breakpoint Settings is drawn (BREAKPOINT-090 to BREAKPOINT-095, THEMEDARK-310, THEMEDARK-680 to THEMEDARK-682).

use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, Div, ElementId, Entity, InteractiveElement as _, IntoElement, ParentElement as _, Render, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Window, canvas, div, prelude::FluentBuilder as _, transparent_black,
};
use rustide_editor_view::{EmbeddedBox, EmbeddedBoxFinisher, EmbeddedStrip, EmbeddedTabButton, embedded_strip_row, embedded_tab};
use rustide_text::LineIndex;
use rustide_theme::{LogicalPixels, Theme};
use rustide_user_interface::{
    ActiveTheme, CommandDispatcher, DialogButton, DialogButtonRole, TooltipView, dialog_drop_down_box, dialog_text_box, icon, outlined_check_box, to_color,
    to_pixels,
};

use crate::{
    box_control::{BOX_NAME, BoxControl, BoxList},
    settings_box::{SavedPart, SettingsBox, ShownCondition, ShownMessage, place_text},
    settings_box_commands::{BOX_KEY_CONTEXT, CLOSE},
    settings_box_input::{list_width, take_shortcut},
};

/// What the tab of the box says.
const TITLE: &str = "Breakpoint Settings";

/// What stands before the text of the message.
const MESSAGE_LABEL: &str = "Show a message in the Output Window:";

/// What the empty text box of a message shows.
const MESSAGE_EXAMPLE: &str = "Example: $FUNCTION: total is {total}";

/// What the sign behind the text box of a message says.
const MESSAGE_HELP: &str =
    "Text in braces is an expression of the program, whose value is written in its place. Names such as $FUNCTION stand for where the program is.";

/// What the box draws with.
struct BoxDrawing<'draw> {
    /// The theme.
    theme: &'draw Theme,
    /// The window.
    window: &'draw Window,
}

impl SettingsBox {
    /// Returns the box `shown` as an editor embeds it now, or `None` when its breakpoint is gone (BREAKPOINT-090).
    pub(crate) fn embedded(shown: &Entity<Self>, app: &App) -> Option<EmbeddedBox> {
        let this = shown.read(app);
        let line = usize::try_from(this.listed(app)?.breakpoint.line()).ok()?;
        let theme = ActiveTheme::of(app);
        let strip_height = theme.metrics.peek_strip_height.get();
        let closed = shown.downgrade();
        let render = Rc::new(move |window: &mut Window, strip_app: &mut App| {
            let of_file = closed.upgrade().map_or_default(|open| open.read(strip_app).file_arguments(strip_app));
            let close = EmbeddedTabButton::new("breakpoint-box-tab-close", "close", "Close", move |click_app| {
                let outcome = CommandDispatcher::run(CLOSE, &of_file, click_app);
                tracing::debug!(?outcome, "the tab of the settings of a breakpoint was closed");
            });
            let tab = embedded_tab("breakpoint-box-tab", TITLE.into(), [close], window, strip_app);
            embedded_strip_row(&ActiveTheme::of(strip_app)).child(tab).into_any_element()
        });
        let going = shown.downgrade();
        let finish: EmbeddedBoxFinisher = Rc::new(move |finish_app| going.upgrade().map_or(Ok(()), |open| open.update(finish_app, Self::finish_for_another)));
        Some(EmbeddedBox {
            view: shown.clone().into(),
            focus_handle: this.focus.root.clone(),
            line: LineIndex::new(line.saturating_sub(1)),
            height: strip_height + 2.0 * theme.metrics.embedded_editor_frame.get() + this.content_height(&theme, app),
            strip: Some(EmbeddedStrip { height: strip_height, render }),
            finish: Some(finish),
        })
    }

    /// Returns how high the content of the box is: as its rows are drawn.
    fn content_height(&self, theme: &Theme, app: &App) -> f32 {
        let metrics = &theme.metrics;
        let (conditions, message) = (self.conditions(app), self.message(app));
        let problems = conditions.iter().filter(|condition| condition.problem.is_some()).count();
        let of_message = message.map_or(0, |shown| if shown.problem.is_some() { 3 } else { 2 });
        // The location and the check box Conditions are rows too.
        let rows = u8::try_from(2 + conditions.len() + problems + of_message).unwrap_or(u8::MAX);
        let check_rows = 3.0 * metrics.breakpoint_box_check_row_height.get();
        let around = [metrics.breakpoint_box_top, metrics.breakpoint_box_actions_top, metrics.breakpoint_box_button_top, metrics.breakpoint_box_button_height];
        let add_row = if conditions.len() == 1 { metrics.breakpoint_box_add_row_height.get() } else { 0.0 };
        let fixed: f32 = around.into_iter().map(LogicalPixels::get).sum();
        fixed + metrics.breakpoint_box_bottom.get() + check_rows + add_row + f32::from(rows) * metrics.breakpoint_box_row_height.get()
    }

    /// Returns the element of `control` around `inside`, which has its focus and reacts to a click.
    fn control(&self, control: BoxControl, inside: impl IntoElement, context: &Context<'_, Self>) -> Div {
        let selector = control.selector();
        // gpui clicks the focused element itself when Enter or Space is released, so the focus is on this element, and the click on the one inside it.
        let pressed = div().id(ElementId::Name(selector.clone().into())).debug_selector(move || selector).child(inside);
        div()
            .flex_none()
            .track_focus(self.focus.of(control))
            .child(pressed.on_click(context.listener(move |this, _, window, click_context| this.press(control, window, click_context))))
    }

    /// Returns `label` as a link or a plain text of `control`, with an outline while that has the focus.
    fn link(&self, control: BoxControl, label: impl Into<SharedString>, drawing: &BoxDrawing<'_>, context: &Context<'_, Self>) -> Div {
        let colors = &drawing.theme.colors;
        let text = div().max_w(to_pixels(drawing.theme.metrics.breakpoint_box_text_width)).truncate().border_1();
        let text = text.border_color(self.outline_of(control, drawing)).text_color(to_color(colors.link_text)).cursor_pointer().child(label.into());
        self.control(control, text, context)
    }

    /// Returns the color of the outline of `control`, which nobody sees while it does not have the focus.
    fn outline_of(&self, control: BoxControl, drawing: &BoxDrawing<'_>) -> gpui::Hsla {
        if self.focus.of(control).is_focused(drawing.window) { to_color(drawing.theme.colors.focus_outline) } else { transparent_black() }
    }

    /// Returns the check box of `control` with its label.
    fn check_box(&self, control: BoxControl, is_checked: bool, label: &'static str, drawing: &BoxDrawing<'_>, context: &Context<'_, Self>) -> Div {
        let (colors, metrics) = (&drawing.theme.colors, &drawing.theme.metrics);
        let size = (metrics.options_check_box_size, metrics.options_check_box_size);
        let square = outlined_check_box(is_checked, control.selector(), size, colors.dialog_check_box_outline, colors.dialog_check_box_mark);
        let text = div().border_1().border_color(self.outline_of(control, drawing)).child(label);
        let row = div().flex().items_center().gap(to_pixels(metrics.options_check_box_label_gap)).child(square).child(text);
        self.control(control, row, context)
    }

    /// Returns the control that shows `text` and opens `list`. That of something taken over `is_plain`: it has no fill.
    fn list_box(&self, list: BoxList, (text, is_plain): (SharedString, bool), drawing: &BoxDrawing<'_>, context: &Context<'_, Self>) -> Div {
        let control = BoxControl::List(list);
        let is_focused = self.focus.of(control).is_focused(drawing.window);
        let places = Rc::clone(&self.places);
        let note_place = canvas(move |bounds, _, _| places.borrow_mut().insert(list, bounds), |_, _, _, _| {}).absolute().inset_0();
        let shown = dialog_drop_down_box(text, true, drawing.window, context)
            .w(list_width(list, context))
            .when(is_plain, |plain| plain.bg(transparent_black()).border_color(transparent_black()))
            .when(is_focused, |focused| focused.border_color(to_color(drawing.theme.colors.focus_outline)))
            .child(note_place);
        self.control(control, shown, context)
    }

    /// Returns the text box of `control` around its field, with `example` while it is empty. It has another border while its text `is_wrong`.
    fn text_box(&self, control: BoxControl, (example, is_wrong): (&'static str, bool), drawing: &BoxDrawing<'_>, app: &App) -> Div {
        let field = if control == BoxControl::MessageText { &self.message_field } else { &self.condition_field };
        let shown =
            dialog_text_box(field, example.into(), drawing.window, app).when(is_wrong, |wrong| wrong.border_color(to_color(drawing.theme.colors.wrong_field)));
        let selector = control.selector();
        div().debug_selector(move || selector).flex_none().w(to_pixels(drawing.theme.metrics.breakpoint_box_text_width)).child(shown)
    }

    /// Returns the text of something that was taken over, with its cross and with "Saved" for a moment.
    fn taken_text(
        &self,
        (link, cross): (BoxControl, BoxControl),
        (text, part): (String, SavedPart),
        drawing: &BoxDrawing<'_>,
        context: &Context<'_, Self>,
    ) -> [AnyElement; 3] {
        let sign = div().border_1().border_color(self.outline_of(cross, drawing)).child(icon("close", drawing.window));
        let saved = div().when(self.is_note_behind(part), |note| note.debug_selector(|| format!("{BOX_NAME}-saved")).child("Saved"));
        [self.link(link, text, drawing, context).into_any_element(), self.control(cross, sign, context).into_any_element(), saved.into_any_element()]
    }

    /// Returns the rows of `condition`, which stands below another one when it `is_second`.
    fn condition_rows(&self, condition: ShownCondition, is_second: bool, drawing: &BoxDrawing<'_>, context: &Context<'_, Self>) -> Vec<Div> {
        let ShownCondition { row, is_editing, problem } = condition;
        let lists = [(BoxList::Kind(row.kind), row.kind.label()), (BoxList::Comparison(row.kind), row.comparison.label())];
        let lists = lists.map(|(list, label)| self.list_box(list, (label.into(), !is_editing), drawing, context));
        let shown = inset_row(if is_second { "And" } else { "" }, drawing).children(lists);
        let shown = if is_editing {
            let text = self.text_box(BoxControl::ConditionText, (row.kind.example(), problem.is_some()), drawing, context);
            shown.track_focus(&self.focus.condition_row).child(text).child(self.link(BoxControl::ConditionCancel, "Cancel", drawing, context))
        } else {
            let controls = (BoxControl::ConditionLink(row.kind), BoxControl::ConditionCross(row.kind));
            shown.children(self.taken_text(controls, (row.text, SavedPart::Condition(row.kind)), drawing, context))
        };
        [Some(shown), problem.map(|reason| problem_row(reason, drawing))].into_iter().flatten().collect()
    }

    /// Returns the rows of the conditions and Add condition below them (BREAKPOINT-092).
    fn all_condition_rows(&self, drawing: &BoxDrawing<'_>, context: &Context<'_, Self>) -> Vec<Div> {
        let conditions = self.conditions(context);
        let (count, colors) = (conditions.len(), &drawing.theme.colors);
        let of_condition = |(index, condition)| self.condition_rows(condition, index > 0, drawing, context);
        let mut rows: Vec<Div> = conditions.into_iter().enumerate().flat_map(of_condition).collect();
        if count == 1 {
            let label = "Add condition";
            let add = if self.can_add_condition(context) {
                self.link(BoxControl::AddCondition, label, drawing, context)
            } else {
                let selector = BoxControl::AddCondition.selector();
                div().debug_selector(move || selector).text_color(to_color(colors.link_disabled_text)).child(label)
            };
            rows.push(inset_row("", drawing).h(to_pixels(drawing.theme.metrics.breakpoint_box_add_row_height)).child(add));
        }
        rows
    }

    /// Returns the rows of `message` (BREAKPOINT-094).
    fn message_rows(&self, message: ShownMessage, drawing: &BoxDrawing<'_>, context: &Context<'_, Self>) -> Vec<Div> {
        let ShownMessage { text, should_go_on, is_editing, problem } = message;
        let shown = inset_row("", drawing).child(div().flex_none().child(MESSAGE_LABEL));
        let shown = if is_editing {
            let help = div().id("breakpoint-box-message-help").flex_none().tooltip(TooltipView::builder(MESSAGE_HELP)).child(icon("message", drawing.window));
            let text_box = self.text_box(BoxControl::MessageText, (MESSAGE_EXAMPLE, problem.is_some()), drawing, context);
            let cancel = self.link(BoxControl::MessageCancel, "Cancel", drawing, context);
            shown.track_focus(&self.focus.message_row).child(text_box).child(help).child(cancel)
        } else {
            shown.children(self.taken_text((BoxControl::MessageLink, BoxControl::MessageCross), (text, SavedPart::Message), drawing, context))
        };
        let goes_on = self.check_box(BoxControl::Continue, should_go_on, "Continue code execution", drawing, context);
        let problem = problem.map(|reason| problem_row(reason, drawing));
        [Some(shown), problem, Some(inset_row("", drawing).child(goes_on))].into_iter().flatten().collect()
    }

    /// Returns the row with the breakpoint that has to be hit before (BREAKPOINT-095).
    fn waiting_row(&self, drawing: &BoxDrawing<'_>, context: &Context<'_, Self>) -> Div {
        let awaited = self.awaited(context).map(place_text);
        let is_waiting = awaited.is_some() || self.has_empty_wait();
        let check = self.check_box(BoxControl::Waits, is_waiting, "Only enable when the following breakpoint is hit:", drawing, context);
        let list = is_waiting.then(|| self.list_box(BoxList::Awaited, (awaited.unwrap_or_default().into(), false), drawing, context));
        check_row(drawing).gap(to_pixels(drawing.theme.metrics.breakpoint_box_awaited_gap)).child(check).children(list)
    }

    /// Returns the button Close in the accent color (BREAKPOINT-090), with its shortcut in the tooltip.
    fn close_button(&self, drawing: &BoxDrawing<'_>, app: &App) -> Stateful<Div> {
        let metrics = &drawing.theme.metrics;
        let handle = self.focus.of(BoxControl::Close).clone();
        let button = DialogButton::new("Close".into(), CLOSE, self.file_arguments(app), DialogButtonRole::Accent, handle)
            .with_size(metrics.breakpoint_box_button_width, metrics.breakpoint_box_button_height)
            .with_selector(BoxControl::Close.selector());
        div()
            .id("breakpoint-box-close-place")
            .flex_none()
            .mt(to_pixels(metrics.breakpoint_box_button_top))
            .w(to_pixels(metrics.breakpoint_box_button_width))
            .tooltip(TooltipView::builder("Close (Ctrl+Enter)"))
            .child(button)
    }
}

/// Returns a row of the box as high as most are.
fn plain_row(drawing: &BoxDrawing<'_>) -> Div {
    let metrics = &drawing.theme.metrics;
    div().flex_none().flex().items_center().whitespace_nowrap().h(to_pixels(metrics.breakpoint_box_row_height)).gap(to_pixels(metrics.breakpoint_box_gap))
}

/// Returns a row that belongs to a check box and stands further to the right, with `before` in the room at its left.
fn inset_row(before: &'static str, drawing: &BoxDrawing<'_>) -> Div {
    let metrics = &drawing.theme.metrics;
    let room = to_pixels(metrics.breakpoint_box_list_inset) - to_pixels(metrics.breakpoint_box_inset) - to_pixels(metrics.breakpoint_box_gap);
    plain_row(drawing).child(div().flex_none().w(room).flex().justify_end().child(before))
}

/// Returns the row of one of the lower check boxes.
fn check_row(drawing: &BoxDrawing<'_>) -> Div {
    plain_row(drawing).h(to_pixels(drawing.theme.metrics.breakpoint_box_check_row_height))
}

/// Returns the row that says why a text makes no sense (BREAKPOINT-098).
fn problem_row(reason: String, drawing: &BoxDrawing<'_>) -> Div {
    let text = div().debug_selector(|| format!("{BOX_NAME}-problem")).text_color(to_color(drawing.theme.colors.wrong_field)).child(reason);
    inset_row("", drawing).child(text)
}

impl Render for SettingsBox {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        self.watch_focus(window, context);
        self.follow_focus(window, context);
        let theme = ActiveTheme::of(context);
        let (colors, metrics, fonts) = (&theme.colors, &theme.metrics, &theme.fonts);
        let drawing = BoxDrawing { theme: &theme, window };
        let has_keyboard = self.editor.upgrade().is_some_and(|editor| editor.read(context).has_keyboard_inside());
        let location = self.link(BoxControl::Location, self.location(context), &drawing, context);
        let has_conditions = !self.conditions(context).is_empty();
        let message = self.message(context);
        let actions = self.check_box(BoxControl::Actions, message.is_some(), "Actions", &drawing, context);
        let once_hit = self.check_box(BoxControl::OnceHit, self.is_disabled_once_hit(context), "Disable breakpoint once hit", &drawing, context);
        div()
            .debug_selector(|| BOX_NAME.to_owned())
            .key_context(BOX_KEY_CONTEXT)
            .track_focus(&self.focus.root)
            .capture_key_down(context.listener(Self::press_key))
            .on_action(take_shortcut)
            .size_full()
            .flex()
            .flex_col()
            .pt(to_pixels(metrics.breakpoint_box_top))
            .pl(to_pixels(metrics.breakpoint_box_inset))
            .bg(to_color(if has_keyboard { colors.breakpoint_box_focused_fill } else { colors.breakpoint_box_fill }))
            .font_family(fonts.user_interface_family)
            .text_size(to_pixels(fonts.user_interface_size))
            .text_color(to_color(colors.text_primary))
            .child(plain_row(&drawing).child("Location:").child(location))
            .child(plain_row(&drawing).child(self.check_box(BoxControl::Conditions, has_conditions, "Conditions", &drawing, context)))
            .children(self.all_condition_rows(&drawing, context))
            .child(check_row(&drawing).mt(to_pixels(metrics.breakpoint_box_actions_top)).child(actions))
            .children(message.map(|shown| self.message_rows(shown, &drawing, context)).into_iter().flatten())
            .child(check_row(&drawing).child(once_hit))
            .child(self.waiting_row(&drawing, context))
            .child(self.close_button(&drawing, context))
            .children(self.list.as_ref().map(|open| open.popup.clone()))
    }
}
