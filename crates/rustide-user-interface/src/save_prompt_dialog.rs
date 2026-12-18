//! The [`SavePromptDialog`] type: the save prompt drawn in its own modal window (EDITOR-121).

use gpui::{
    Context, Entity, FocusHandle, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _,
    Subscription, Window, div, px,
};
use rustide_commands::CommandArguments;

use crate::{
    ANSWER_SAVE_PROMPT, ActiveTheme, CommandDispatcher, DocumentWell,
    dialog_button::{DialogButton, DialogButtonRole},
    save_prompt::SavePromptAnswer,
    to_color,
};

/// The question the save prompt asks, in our own words (AGENTS.md rule 15).
const QUESTION: &str = "Do you want to save the changes to these items?";

/// The buttons, left to right: label, answer and role.
const BUTTONS: [(&str, SavePromptAnswer, DialogButtonRole); 3] = [
    ("Save", SavePromptAnswer::Save, DialogButtonRole::Default),
    ("Don't Save", SavePromptAnswer::DontSave, DialogButtonRole::Plain),
    ("Cancel", SavePromptAnswer::Cancel, DialogButtonRole::Plain),
];

/// The content of the save prompt's window: the question, the list of documents with unsaved changes and the three
/// buttons. It draws the prompt the document well holds, and every way of answering runs `window.answer-save-prompt`,
/// so the window and automation share one prompt.
#[derive(Debug)]
pub(crate) struct SavePromptDialog {
    /// The document well that holds the prompt.
    documents: Entity<DocumentWell>,
    /// The dialog's focus, so that Enter and Esc reach it.
    focus_handle: FocusHandle,
    /// Keeps the dialog redrawn when the documents change.
    _subscription: Subscription,
}

impl SavePromptDialog {
    /// Creates the dialog showing the save prompt of `documents`, and gives it the focus. Its title bar's close
    /// button cancels.
    pub(crate) fn new(documents: Entity<DocumentWell>, window: &mut Window, context: &mut Context<'_, Self>) -> Self {
        let focus_handle = context.focus_handle();
        window.focus(&focus_handle, context);
        window.on_window_should_close(context, |_, close_app| {
            // The window closes when the prompt it shows does, as for every other answer. The answer runs as a task,
            // after the operating system's close request is handled, so the window is not removed while it handles it.
            close_app.spawn(async |answer_app| answer_app.update(|cancel_app| run_answer(SavePromptAnswer::Cancel, cancel_app))).detach();
            false
        });
        let subscription = context.observe(&documents, |_, _, context| context.notify());
        Self { documents, focus_handle, _subscription: subscription }
    }
}

impl Render for SavePromptDialog {
    fn render(&mut self, _window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let colors = &theme.colors;
        let metrics = &theme.metrics;
        let well = self.documents.read(context);
        let items = well.save_prompt().map_or_else(Vec::new, |prompt| prompt.items(well, context));
        let rows = items.into_iter().map(|item| {
            div().h(px(metrics.tree_row_height.get())).pl(px(metrics.dialog_list_text_inset.get())).flex().items_center().whitespace_nowrap().child(item.label)
        });
        let buttons = BUTTONS
            .into_iter()
            .map(|(label, answer, role)| DialogButton::new(label, ANSWER_SAVE_PROMPT, CommandArguments::default().with("answer", answer.name()), role));
        div()
            .id("save-prompt")
            .track_focus(&self.focus_handle)
            .on_key_down(|event: &KeyDownEvent, _, key_app| match event.keystroke.key.as_str() {
                "enter" => run_answer(SavePromptAnswer::DEFAULT, key_app),
                "escape" => run_answer(SavePromptAnswer::Cancel, key_app),
                _ => {}
            })
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .px(px(metrics.dialog_content_inset.get()))
            .pt(px(metrics.dialog_question_top.get()))
            .font_family(theme.fonts.user_interface_family)
            .text_size(px(theme.fonts.user_interface_size.get()))
            .bg(to_color(colors.dialog_fill))
            .text_color(to_color(colors.text_primary))
            .child(div().h(px(metrics.dialog_question_line_height.get())).flex().items_center().child(QUESTION))
            .child(
                div()
                    .id("save-prompt-list")
                    .mt(px(metrics.dialog_list_gap.get()))
                    .w_full()
                    .h(px(metrics.save_prompt_list_height.get()))
                    .flex_none()
                    .border_1()
                    .border_color(to_color(colors.dialog_list_border))
                    .bg(to_color(colors.dialog_fill))
                    .overflow_y_scroll()
                    .children(rows),
            )
            .child(
                div()
                    .absolute()
                    .right(px(metrics.dialog_content_inset.get()))
                    .bottom(px(metrics.dialog_button_bottom.get()))
                    .flex()
                    .flex_row()
                    .gap(px(metrics.dialog_button_gap.get()))
                    .children(buttons),
            )
    }
}

/// Answers the save prompt with `answer`, as a button does.
fn run_answer(answer: SavePromptAnswer, app: &mut gpui::App) {
    let outcome = CommandDispatcher::run(ANSWER_SAVE_PROMPT, &CommandArguments::default().with("answer", answer.name()), app);
    tracing::debug!(answer = answer.name(), ?outcome, "save prompt answered from its window");
}
