//! The [`QuestionDialog`] type: the one dialog that every question is drawn in (specs/shell/question-dialog.md).

use std::rc::Rc;

use gpui::{
    App, Context, Div, FocusHandle, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Pixels, Render, SharedString, Size, Styled as _,
    Subscription, TextRun, Window, div, font, px, size,
};
use rustide_commands::{CommandArguments, CommandOrigin};
use rustide_theme::Theme;

use crate::{
    ANSWER_QUESTION, ActiveTheme, CommandDispatcher, DialogButton, DialogButtonRole, DialogGiveUp, DialogKey, ModalDialog, QuestionAnswer, QuestionId,
    asked_question::AskedQuestion, dialog_frame, list_scroll_bar::ListScrollBar, move_focus, question_list::QuestionList, to_color,
};

/// What the dialog says when an agent caused the question (QUESTION-065).
const AGENT_LINE: &str = "An AI agent started this.";

/// The content of the question dialog's window. It shows one question and answers it with the command that agents use too, so the window and automation never
/// disagree; the main window closes it when the question is no longer open.
#[derive(Debug)]
pub(crate) struct QuestionDialog {
    /// The question.
    question: Rc<AskedQuestion>,
    /// The focus of each button, in the order of the question's answers.
    button_focus: Vec<FocusHandle>,
    /// The list box.
    list: QuestionList,
    /// Draws the dialog again when the theme changes.
    _subscription: Subscription,
}

impl QuestionDialog {
    /// Opens the dialog of `question`. When it cannot be opened, the question gets the way out, since nobody could see it.
    pub(crate) fn open(question: Rc<AskedQuestion>, app: &mut App) -> Option<ModalDialog> {
        let measured = Rc::clone(&question);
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
        Self { question, button_focus, list, _subscription: context.observe_global::<ActiveTheme>(|_, context| context.notify()) }
    }

    /// Returns the scroll bar of the list.
    pub(crate) const fn scroll_bar(&mut self) -> &mut ListScrollBar {
        self.list.scroll_bar()
    }

    /// Does what the key of `event` says (QUESTION-025).
    fn press_key(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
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
                let controls: Vec<FocusHandle> = list.into_iter().chain(self.button_focus.iter().cloned()).collect();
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
        let is_button_key = ["left", "right"].contains(&key);
        if is_button_key {
            move_focus(&self.button_focus, key == "right", window, context);
        }
        is_button_key
    }

    /// Returns the buttons, in one row at the right.
    fn render_buttons(&self, theme: &Theme) -> Div {
        let metrics = &theme.metrics;
        let buttons = self.question.answers.iter().zip(&self.button_focus).map(|((answer, label), focus_handle)| {
            let role = if answer.is_default { DialogButtonRole::Default } else { DialogButtonRole::Plain };
            DialogButton::new(label.clone(), ANSWER_QUESTION, answer_arguments(self.question.id, *answer), role, focus_handle.clone())
        });
        div()
            .flex_none()
            .flex()
            .justify_end()
            .gap(px(metrics.dialog_button_gap.get()))
            .pt(px(metrics.dialog_button_top.get()))
            .pb(px(metrics.dialog_button_bottom.get()))
            .children(buttons)
    }
}

impl Render for QuestionDialog {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let metrics = &theme.metrics;
        let gap = px(metrics.dialog_list_gap.get());
        let agent_line = is_from_agent(&self.question).then(|| text_block(AGENT_LINE, "question-agent-line"));
        let list = (!self.question.items.is_empty()).then(|| {
            let width = window.viewport_size().width - px(2.0 * metrics.dialog_content_inset.get());
            let height = list_height(&self.question, &theme, window);
            div().mt(gap).flex_none().child(self.list.render(width, height, &theme, window, context))
        });
        let note = self.question.note.as_ref().map(|note| text_block(note, "question-note").mt(gap));
        // Whatever does not fit is cut off here, so the buttons can always be seen.
        let texts = div()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .flex()
            .flex_col()
            .child(text_block(&self.question.text, "question-text"))
            .children(agent_line)
            .children(list)
            .children(note);
        let body = div()
            .flex()
            .flex_col()
            .px(px(metrics.dialog_content_inset.get()))
            .pt(px(metrics.dialog_question_top.get()))
            .child(texts)
            .child(self.render_buttons(&theme));
        dialog_frame(self.question.title.clone(), &way_out_of(&self.question), body, window, context).on_key_down(context.listener(Self::press_key))
    }
}

/// Returns whether an agent caused `question`.
const fn is_from_agent(question: &AskedQuestion) -> bool {
    matches!(question.origin, CommandOrigin::Agent(_))
}

/// Returns the lines of `text`, each wrapped at the width of the element around it.
fn text_block(text: &str, selector: &'static str) -> Div {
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
    let gap = px(metrics.dialog_button_gap.get());
    let buttons = question.answers.iter().fold(-gap, |width, (_, label)| width + gap + DialogButton::width(label, theme, window));
    let needed = QuestionList::needed_width(question, theme, window).max(buttons) + px(2.0 * metrics.dialog_content_inset.get());
    let width = needed.ceil().clamp(px(metrics.question_minimum_width.get()), px(metrics.question_maximum_width.get()));
    let list = if question.items.is_empty() { 0.0 } else { metrics.question_list_height.get() };
    size(width, height_without_list(question, width, theme, window) + px(list))
}

/// Returns how high the list box of `question` is in `window`: as high as the theme says, or what the rest of the dialog leaves on a screen that is too low
/// (QUESTION-031).
fn list_height(question: &AskedQuestion, theme: &Theme, window: &Window) -> Pixels {
    let viewport = window.viewport_size();
    let room = viewport.height - height_without_list(question, viewport.width, theme, window);
    room.clamp(px(0.0), px(theme.metrics.question_list_height.get()))
}

/// Returns how high everything but the list box is in the dialog of `question` when it is `width` wide.
fn height_without_list(question: &AskedQuestion, width: Pixels, theme: &Theme, window: &Window) -> Pixels {
    let metrics = &theme.metrics;
    let height_of = |text: &str| text_height(text, width - px(2.0 * metrics.dialog_content_inset.get()), theme, window);
    let gap = px(metrics.dialog_list_gap.get());
    let always =
        [metrics.dialog_title_bar_height, metrics.dialog_question_top, metrics.dialog_button_top, metrics.dialog_button_height, metrics.dialog_button_bottom];
    let always = always.into_iter().fold(height_of(&question.text), |height, part| height + px(part.get()));
    let agent_line = if is_from_agent(question) { height_of(AGENT_LINE) } else { px(0.0) };
    let list_gap = if question.items.is_empty() { px(0.0) } else { gap };
    let note = question.note.as_ref().map_or(px(0.0), |note| gap + height_of(note));
    always + agent_line + list_gap + note
}

/// Returns how high `text` is when its lines are wrapped at `width`.
fn text_height(text: &str, width: Pixels, theme: &Theme, window: &Window) -> Pixels {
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

/// Returns the arguments that give `answer` to the question `id`.
fn answer_arguments(id: QuestionId, answer: QuestionAnswer) -> CommandArguments {
    CommandArguments::default().with("question", id.to_string()).with("answer", answer.id)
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
