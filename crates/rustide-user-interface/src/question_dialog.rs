//! The [`QuestionDialog`] type: the one dialog that every question is drawn in (specs/shell/question-dialog.md).

use std::rc::Rc;

use gpui::{
    App, Context, Div, FocusHandle, InteractiveElement as _, IntoElement, KeyDownEvent, Modifiers, ParentElement as _, Pixels, Render, SharedString, Size,
    StatefulInteractiveElement as _, Styled as _, Subscription, TextRun, Window, div, font, px, size,
};
use rustide_commands::{CommandArguments, CommandId, CommandOrigin};
use rustide_theme::Theme;

use crate::{
    ANSWER_QUESTION, ActiveTheme, COPY_QUESTION, CommandDispatcher, DialogButton, DialogButtonRole, DialogError, DialogGiveUp, DialogKey, ModalDialog, QuestionAnswer,
    QuestionId, QuestionService, SettingsRegistry,
    asked_question::AskedQuestion,
    comparison_commands::{NEXT_DIFFERENCE, PREVIOUS_DIFFERENCE},
    comparison_view::{ComparisonView, run_step},
    dialog_frame,
    list_scroll_bar::ListScrollBar,
    move_focus, outlined_check_box,
    question_list::QuestionList,
    question_look::{QuestionCheckBox, QuestionLook},
    to_color,
};

/// What the dialog says when an agent caused the question (QUESTION-065).
const AGENT_LINE: &str = "An AI agent started this.";

/// The label of the button that copies the list (QUESTION-072).
const COPY_LABEL: &str = "Copy";

/// How much of the main window, in either direction, a dialog with two versions of a file takes (QUESTION-010).
const COMPARISON_SHARE: f32 = 0.8;

/// The content of the question dialog's window. It shows one question and answers it with the command that agents use too, so the window and automation never
/// disagree; the main window closes it when the question is no longer open.
#[derive(Debug)]
pub(crate) struct QuestionDialog {
    /// The question.
    question: Rc<AskedQuestion>,
    /// The focus of each button, in the order of the question's answers.
    button_focus: Vec<FocusHandle>,
    /// The focus of the check box, when there is one.
    check_box_focus: FocusHandle,
    /// The focus of the button that copies the list, when there is one.
    copy_focus: FocusHandle,
    /// The list box.
    list: QuestionList,
    /// The two versions of a file, in place of the list box, when the question is about them.
    comparison: Option<ComparisonView>,
    /// Draw the dialog again when the theme changes, when the question shows something else, and when a setting changes that its check box may stand for.
    _subscriptions: [Subscription; 3],
}

impl QuestionDialog {
    /// Opens the dialog of `question`. When it cannot be opened, the question gets the way out, since nobody could see it.
    ///
    /// # Errors
    ///
    /// Returns why no dialog may open now.
    pub(crate) fn open(question: Rc<AskedQuestion>, app: &mut App) -> Result<Option<ModalDialog>, DialogError> {
        let measured = Rc::clone(&question);
        if QuestionService::comparison(app).is_some() {
            let theme = ActiveTheme::of(app);
            return ModalDialog::open_resizable(
                app,
                question.title.clone(),
                way_out_of(&question),
                smallest_comparison_size(&theme),
                |window, _| window.viewport_size().map(|length| length * COMPARISON_SHARE),
                move |window, context| Self::new(question, window, context),
            );
        }
        ModalDialog::open(
            app,
            question.title.clone(),
            way_out_of(&question),
            move |window, measuring_app| dialog_size(&measured, &ActiveTheme::of(measuring_app), window),
            move |window, context| Self::new(question, window, context),
        )
    }

    /// Creates the dialog of `question`, with the focus on the default button.
    fn new(question: Rc<AskedQuestion>, window: &mut Window, context: &mut Context<'_, Self>) -> Self {
        let button_focus: Vec<FocusHandle> = question.answers.iter().map(|_| context.focus_handle()).collect();
        let default_button = question.answers.iter().zip(&button_focus).find(|((answer, _), _)| answer.is_default);
        if let Some((_, focus_handle)) = default_button {
            window.focus(focus_handle, context);
        }
        let list = QuestionList::new(Rc::clone(&question), context.focus_handle());
        let comparison = QuestionService::comparison(context).is_some().then(|| ComparisonView::new(context));
        let subscriptions = [
            context.observe_global::<ActiveTheme>(|_, context| context.notify()),
            context.observe_global::<QuestionService>(|_, context| context.notify()),
            context.observe_global::<SettingsRegistry>(|_, context| context.notify()),
        ];
        let (check_box_focus, copy_focus) = (context.focus_handle(), context.focus_handle());
        Self { question, button_focus, check_box_focus, copy_focus, list, comparison, _subscriptions: subscriptions }
    }

    /// Returns the scroll bar of the list.
    pub(crate) const fn scroll_bar(&mut self) -> &mut ListScrollBar {
        self.list.scroll_bar()
    }

    /// Returns the two versions, when the question is about them.
    pub(crate) const fn comparison_view(&mut self) -> Option<&mut ComparisonView> {
        self.comparison.as_mut()
    }

    /// Returns the scroll bar of the two versions. The one of the list is never drawn beside them.
    pub(crate) const fn comparison_scroll_bar(&mut self) -> &mut ListScrollBar {
        match &mut self.comparison {
            Some(comparison) => comparison.scroll_bar(),
            None => self.list.scroll_bar(),
        }
    }

    /// Returns the scroll bar for long lines of the two versions.
    pub(crate) const fn comparison_side_scroll_bar(&mut self) -> &mut ListScrollBar {
        match &mut self.comparison {
            Some(comparison) => comparison.side_scroll_bar(),
            None => self.list.scroll_bar(),
        }
    }

    /// Does what the key of `event` says to the two versions, if there are any: F8 and Shift+F8 go through their differences, and Ctrl+C copies what is marked.
    /// Returns `false` when it says nothing.
    fn press_comparison_key(&self, event: &KeyDownEvent, window: &Window, context: &mut Context<'_, Self>) -> bool {
        let Some(comparison) = &self.comparison else { return false };
        let modifiers = event.keystroke.modifiers;
        let pressed = matches!(DialogKey::of(event), Some(DialogKey::Confirm | DialogKey::Press)).then(|| comparison.focused_command(window)).flatten();
        let has_shift_at_most = !Modifiers { shift: false, ..modifiers }.modified();
        match event.keystroke.key.as_str() {
            "f8" if has_shift_at_most => run_step(if modifiers.shift { PREVIOUS_DIFFERENCE } else { NEXT_DIFFERENCE }, context),
            "c" if modifiers.secondary(context) && modifiers.number_of_modifiers() == 1 => comparison.copy(context),
            _ => {
                let Some(command) = pressed else { return false };
                run_step(command, context);
            }
        }
        true
    }

    /// Returns the check box, when the question has one.
    fn check_box(&self) -> Option<QuestionCheckBox> {
        self.question.look.and_then(|look| look.check_box)
    }

    /// Presses the check box or the button that copies the list, if one of them has the focus and the key of `event` presses it (QUESTION-072). Returns `false`
    /// when neither is pressed.
    fn press_look_key(&self, event: &KeyDownEvent, window: &Window, context: &mut Context<'_, Self>) -> bool {
        let key = DialogKey::of(event);
        if let Some(check_box) = self.check_box().filter(|_| key == Some(DialogKey::Press) && self.check_box_focus.is_focused(window)) {
            run_from_dialog(check_box.command, &CommandArguments::default(), context);
        } else if self.copy_focus.is_focused(window) && matches!(key, Some(DialogKey::Press | DialogKey::Confirm)) {
            run_from_dialog(COPY_QUESTION, &question_argument(self.question.id), context);
        } else {
            return false;
        }
        true
    }

    /// Does what the key of `event` says (QUESTION-025).
    fn press_key(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        if self.press_comparison_key(event, window, context) || self.press_look_key(event, window, context) {
            context.stop_propagation();
            context.notify();
            return;
        }
        let theme = ActiveTheme::of(context);
        let answers = || self.question.answers.iter().map(|(answer, _)| *answer);
        let focused_answer = answers().zip(&self.button_focus).find(|(_, focus)| focus.is_focused(window)).map(|(answer, _)| answer);
        match DialogKey::of(event) {
            Some(DialogKey::Confirm) => give_answer(self.question.id, focused_answer.or_else(|| answers().find(|answer| answer.is_default)), context),
            Some(DialogKey::Press) => give_answer(self.question.id, focused_answer, context),
            Some(DialogKey::GiveUp) => give_way_out(&self.question, context),
            Some(key @ (DialogKey::NextControl | DialogKey::PreviousControl)) => {
                let is_scrolling = QuestionList::is_scrolling(&self.question, list_height(&self.question, &theme, window), &theme);
                let list = is_scrolling.then(|| self.list.focus_handle().clone());
                let compared = self.comparison.iter().flat_map(ComparisonView::controls);
                let beside = self.check_box().map(|_| self.check_box_focus.clone()).into_iter();
                let beside = beside.chain(self.question.look.filter(|look| look.can_copy).map(|_| self.copy_focus.clone()));
                let controls: Vec<FocusHandle> = list.into_iter().chain(compared).chain(self.button_focus.iter().cloned()).chain(beside).collect();
                move_focus(&controls, key == DialogKey::NextControl, window, context);
            }
            None if event.keystroke.modifiers.modified() || !self.press_control_key(&event.keystroke.key, &theme, window, context) => return,
            None => {}
        }
        context.stop_propagation();
        context.notify();
    }

    /// Does what the key called `key` says to the focused control: it scrolls the list, or goes from button to button. Returns `false` when it says nothing.
    fn press_control_key(&self, key: &str, theme: &Theme, window: &mut Window, context: &mut Context<'_, Self>) -> bool {
        if self.list.focus_handle().is_focused(window) {
            return self.list.scroll_by_key(key, theme);
        }
        if let Some(comparison) = self.comparison.as_ref().filter(|comparison| comparison.is_focused(window)) {
            return comparison.scroll_by_key(key, theme);
        }
        let is_button_key = ["left", "right"].contains(&key);
        if is_button_key {
            move_focus(&self.button_focus, key == "right", window, context);
        }
        is_button_key
    }

    /// Returns the line above the question that says which of several files it is about, and the two versions, each if there is one.
    fn render_comparison(&mut self, theme: &Theme, window: &Window, context: &mut Context<'_, Self>) -> (Option<Div>, Option<Div>) {
        let Some(view) = &mut self.comparison else { return (None, None) };
        let Some(open) = QuestionService::comparison(context).cloned() else { return (None, None) };
        let sides = view.render(&open, theme, window, context).mt(px(theme.metrics.dialog_list_gap.get()));
        (ComparisonView::render_position(&open.versions, theme), Some(sides))
    }

    /// Returns the question, with the button that copies the list at its right, if there is one.
    fn render_question(&self) -> Div {
        let text = dialog_text_block(&self.question.text, "question-text");
        if !self.question.look.is_some_and(|look| look.can_copy) {
            return text;
        }
        let button =
            DialogButton::new(COPY_LABEL.into(), COPY_QUESTION, question_argument(self.question.id), DialogButtonRole::Plain, self.copy_focus.clone())
                .with_selector("question-copy");
        div().flex_none().w_full().flex().items_center().child(div().flex_1().min_w_0().child(text)).child(div().flex_none().child(button))
    }

    /// Returns the check box beside the buttons.
    fn render_check_box(&self, check_box: QuestionCheckBox, theme: &Theme, window: &Window, context: &Context<'_, Self>) -> impl IntoElement + use<> {
        let (metrics, colors) = (&theme.metrics, &theme.colors);
        let box_size = (metrics.options_check_box_size, metrics.options_check_box_size);
        let outline = if self.check_box_focus.is_focused(window) { colors.focus_outline } else { colors.dialog_check_box_outline };
        let drawn = outlined_check_box((check_box.is_checked)(context), "question-check-box-mark", box_size, outline, colors.dialog_check_box_mark);
        div().track_focus(&self.check_box_focus).child(
            div()
                .id("question-check-box")
                .debug_selector(|| "question-check-box".to_owned())
                .flex()
                .items_center()
                .gap(px(metrics.options_check_box_label_gap.get()))
                .on_click(move |_, _, click_app| run_from_dialog(check_box.command, &CommandArguments::default(), click_app))
                .child(drawn)
                .child(check_box.label),
        )
    }

    /// Returns the buttons, in one row at the right, with the check box at the left of them.
    fn render_buttons(&self, theme: &Theme, window: &Window, context: &Context<'_, Self>) -> Div {
        let metrics = &theme.metrics;
        let has_look = self.question.look.is_some();
        let check_box = self.check_box().map(|check_box| div().flex_1().child(self.render_check_box(check_box, theme, window, context)));
        let buttons = self.question.answers.iter().zip(&self.button_focus).map(|((answer, label), focus_handle)| {
            let role = if answer.is_default { DialogButtonRole::Default } else { DialogButtonRole::Plain };
            let button = DialogButton::new(label.clone(), ANSWER_QUESTION, answer_arguments(self.question.id, *answer), role, focus_handle.clone());
            if has_look { button.with_minimum_width(metrics.question_wide_button_width) } else { button }
        });
        div()
            .flex_none()
            .flex()
            .items_center()
            .justify_end()
            .gap(px(if has_look { metrics.question_wide_button_gap } else { metrics.dialog_button_gap }.get()))
            .pt(px(metrics.dialog_button_top.get()))
            .pb(px(metrics.dialog_button_bottom.get()))
            .children(check_box)
            .children(buttons)
    }
}

impl Render for QuestionDialog {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let metrics = &theme.metrics;
        let gap = px(metrics.dialog_list_gap.get());
        let agent_line = is_from_agent(&self.question).then(|| dialog_text_block(AGENT_LINE, "question-agent-line"));
        let list = (!self.question.items.is_empty()).then(|| {
            let width = window.viewport_size().width - px(2.0 * metrics.dialog_content_inset.get());
            let height = list_height(&self.question, &theme, window);
            div().mt(gap).flex_none().child(self.list.render(width, height, &theme, window, context))
        });
        let (position, comparison) = self.render_comparison(&theme, window, context);
        let note = self.question.note.as_ref().map(|note| dialog_text_block(note, "question-note").mt(gap));
        // Whatever does not fit is cut off here, so the buttons can always be seen.
        let texts = div()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .flex()
            .flex_col()
            .children(position)
            .child(self.render_question())
            .children(agent_line)
            .children(list)
            .children(comparison)
            .children(note);
        let body = div()
            .flex()
            .flex_col()
            .px(px(metrics.dialog_content_inset.get()))
            .pt(px(metrics.dialog_question_top.get()))
            .child(texts)
            .child(self.render_buttons(&theme, window, context));
        dialog_frame(self.question.title.clone(), &way_out_of(&self.question), body, window, context).on_key_down(context.listener(Self::press_key))
    }
}

/// Returns the size below which a dialog with two versions does not get: both sides are as wide as the smallest dialog, and as high as a list box is.
fn smallest_comparison_size(theme: &Theme) -> Size<Pixels> {
    let metrics = &theme.metrics;
    size(px(2.0 * metrics.question_minimum_width.get()), px(2.0 * metrics.question_list_height.get()))
}

/// Returns whether an agent caused `question`.
const fn is_from_agent(question: &AskedQuestion) -> bool {
    matches!(question.origin, CommandOrigin::Agent(_))
}

/// Returns the lines of `text` in a dialog, each wrapped at the width of the element around it. Tests find them as `selector`.
pub fn dialog_text_block(text: &str, selector: &'static str) -> Div {
    // A space makes an empty line as high as the others.
    let drawn = |line: &str| if line.is_empty() { " ".to_owned() } else { line.to_owned() };
    let lines = lines_of(text).map(|line| div().w_full().child(drawn(line)));
    div().debug_selector(move || selector.to_owned()).flex_none().w_full().flex().flex_col().children(lines)
}

/// Returns the lines of `text` without their line breaks.
fn lines_of(text: &str) -> impl Iterator<Item = &str> {
    text.split('\n').map(|line| line.trim_end_matches('\r'))
}

/// Returns how large the dialog of `question` is: as wide as its buttons and its longest row need, within limits, and as high as its contents
/// (QUESTION-030, QUESTION-031).
fn dialog_size(question: &AskedQuestion, theme: &Theme, window: &Window) -> Size<Pixels> {
    let metrics = &theme.metrics;
    if let Some(QuestionLook { size, .. }) = question.look {
        return size(theme);
    }
    let gap = px(metrics.dialog_button_gap.get());
    let buttons = question.answers.iter().fold(-gap, |width, (_, label)| width + gap + DialogButton::width(label, theme, window));
    let needed = QuestionList::needed_width(question, theme, window).max(buttons) + px(2.0 * metrics.dialog_content_inset.get());
    let width = needed.ceil().clamp(px(metrics.question_minimum_width.get()), px(metrics.question_maximum_width.get()));
    let list = if question.items.is_empty() { 0.0 } else { metrics.question_list_height.get() };
    size(width, height_without_list(question, width, theme, window) + px(list))
}

/// Returns how high the list box of `question` is in `window`: as high as the theme says, or what the rest of the dialog leaves on a screen that is too low
/// (QUESTION-031). In a dialog with a size of its own it takes all that is left (QUESTION-072).
fn list_height(question: &AskedQuestion, theme: &Theme, window: &Window) -> Pixels {
    let viewport = window.viewport_size();
    let room = viewport.height - height_without_list(question, viewport.width, theme, window);
    let most = if question.look.is_some() { Pixels::MAX } else { px(theme.metrics.question_list_height.get()) };
    room.clamp(px(0.0), most)
}

/// Returns how high everything but the list box is in the dialog of `question` when it is `width` wide.
fn height_without_list(question: &AskedQuestion, width: Pixels, theme: &Theme, window: &Window) -> Pixels {
    let metrics = &theme.metrics;
    let content_width = width - px(2.0 * metrics.dialog_content_inset.get());
    let height_of = |text: &str| dialog_text_height(text, content_width, theme, window);
    let question_height = if question.look.is_some_and(|look| look.can_copy) {
        let text_width = content_width - DialogButton::width(COPY_LABEL, theme, window);
        dialog_text_height(&question.text, text_width, theme, window).max(px(metrics.dialog_button_height.get()))
    } else {
        height_of(&question.text)
    };
    let gap = px(metrics.dialog_list_gap.get());
    let always =
        [metrics.dialog_title_bar_height, metrics.dialog_question_top, metrics.dialog_button_top, metrics.dialog_button_height, metrics.dialog_button_bottom];
    let always = always.into_iter().fold(question_height, |height, part| height + px(part.get()));
    let agent_line = if is_from_agent(question) { height_of(AGENT_LINE) } else { px(0.0) };
    let list_gap = if question.items.is_empty() { px(0.0) } else { gap };
    let note = question.note.as_ref().map_or(px(0.0), |note| gap + height_of(note));
    always + agent_line + list_gap + note
}

/// Returns how high the lines of `text` are in [`dialog_text_block`] when they are wrapped at `width`, for a dialog that is measured before it opens.
pub fn dialog_text_height(text: &str, width: Pixels, theme: &Theme, window: &Window) -> Pixels {
    let line_height = px(theme.metrics.dialog_question_line_height.get());
    let font_size = px(theme.fonts.user_interface_size.get());
    let text_font = font(theme.fonts.user_interface_family);
    lines_of(text).fold(px(0.0), |height, line| {
        let run = TextRun {
            len: line.len(),
            font: text_font.clone(),
            color: to_color(theme.colors.text_primary),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let shaped = window.text_system().shape_text(SharedString::from(line.to_owned()), font_size, &[run], Some(width), None);
        let wrapped = shaped.map_or(line_height, |lines| lines.iter().fold(px(0.0), |sum, wrapped_line| sum + wrapped_line.size(line_height).height));
        height + wrapped.max(line_height)
    })
}

/// Returns the arguments that name the question `id`.
fn question_argument(id: QuestionId) -> CommandArguments {
    CommandArguments::default().with("question", id.to_string())
}

/// Returns the arguments that give `answer` to the question `id`.
fn answer_arguments(id: QuestionId, answer: QuestionAnswer) -> CommandArguments {
    question_argument(id).with("answer", answer.id)
}

/// Runs `command` for a control that gives no answer.
fn run_from_dialog(command: CommandId, arguments: &CommandArguments, app: &mut App) {
    let outcome = CommandDispatcher::run(command, arguments, app);
    tracing::debug!(%command, ?outcome, "a control of a question was used");
}

/// Gives `answer`, if there is one, to the question `id`, as a button does.
fn give_answer(id: QuestionId, answer: Option<QuestionAnswer>, app: &mut App) {
    let Some(answer) = answer else { return };
    let outcome = CommandDispatcher::run(ANSWER_QUESTION, &answer_arguments(id, answer), app);
    tracing::debug!(question = %id, answer = answer.id, ?outcome, "question answered from its window");
}

/// Returns what gives `question` its way out.
fn way_out_of(question: &Rc<AskedQuestion>) -> DialogGiveUp {
    let question = Rc::clone(question);
    Rc::new(move |app| give_way_out(&question, app))
}

/// Gives `question` its way out, as Esc and the close button do.
fn give_way_out(question: &AskedQuestion, app: &mut App) {
    give_answer(question.id, question.answers.iter().map(|(answer, _)| *answer).find(|answer| answer.is_way_out), app);
}

#[cfg(test)]
#[path = "../tests/unit/question_dialog.rs"]
mod tests;
