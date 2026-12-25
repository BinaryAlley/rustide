//! The question whether to switch Diagnostic Tools on, which showing the window asks while it is off (DIAGTOOLS-006).

use gpui::App;
use rustide_user_interface::{CommandDispatcher, Question, QuestionAnswer, QuestionError, QuestionKind, QuestionService, SettingsRegistry, StatusMessage};

use crate::diagnostic_tool::ENABLED_SETTING;

/// The answer that switches it on. It harms nothing, so an agent may give it (DIAGTOOLS-146).
const YES: QuestionAnswer = QuestionAnswer { id: "yes", permissions: &[], is_default: true, is_way_out: false };

/// The answer that leaves it off.
const NO: QuestionAnswer = QuestionAnswer { id: "no", permissions: &[], is_default: false, is_way_out: true };

/// Whether Diagnostic Tools is switched on.
const SWITCH_ON_QUESTION: QuestionKind = QuestionKind {
    id: "diagnostic-tools.switch-on",
    description: "Whether Diagnostic Tools collects the memory, the use of the processor and the events of debugged programs from now on.",
    answers: &[YES, NO],
    user_only: None,
};

/// Registers the question.
///
/// # Errors
///
/// Returns a [`QuestionError`] when it is registered already.
pub(crate) fn register_switching_on(app: &mut App) -> Result<(), QuestionError> {
    QuestionService::register(app, SWITCH_ON_QUESTION)
}

/// Asks whether to switch Diagnostic Tools on, if it is off. When nobody can be asked now, the status bar says so, and the window says how to do it.
pub(crate) fn ask_to_switch_on(app: &mut App) {
    if SettingsRegistry::get(app, &ENABLED_SETTING) {
        return;
    }
    let question = Question {
        kind: SWITCH_ON_QUESTION.id,
        origin: CommandDispatcher::origin(app),
        title: "Diagnostic Tools".into(),
        text: "Diagnostic Tools is switched off, so nothing is collected while a program is debugged. Do you want to switch it on?".into(),
        items: Vec::new(),
        note: None,
        labels: vec![(YES.id, "Yes".into()), (NO.id, "No".into())],
    };
    let asking = QuestionService::ask(app, question, |answer, answer_app| {
        if answer == YES.id {
            SettingsRegistry::set(answer_app, &ENABLED_SETTING, true);
        }
    });
    if let Err(error) = asking {
        StatusMessage::set(app, error.to_string());
    }
}
