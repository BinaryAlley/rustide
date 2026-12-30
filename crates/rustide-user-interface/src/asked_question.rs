//! The [`AskedQuestion`] type: the question that is open, as the dialog draws it and automation reads it.

use gpui::{App, SharedString};
use rustide_commands::{AgentPermission, CommandOrigin};
use rustide_text::disguises;
use serde_json::{Value, json};

use crate::{Question, QuestionAnswer, QuestionError, QuestionId, QuestionItem, QuestionKind, QuestionLook, StatePart, question_kind::FEWEST_ANSWERS};

/// The most answers of a question, which is how many buttons stand side by side (QUESTION-014).
const MOST_ANSWERS: usize = 4;

/// What stands for a character that disguises a text.
pub(crate) const REPLACEMENT: &str = "\u{FFFD}";

/// A question that has been asked, checked and cleaned.
#[derive(Debug, Clone)]
pub(crate) struct AskedQuestion {
    /// Its number.
    pub(crate) id: QuestionId,
    /// Its kind.
    pub(crate) kind: QuestionKind,
    /// Who caused it.
    pub(crate) origin: CommandOrigin,
    /// The title, on one line.
    pub(crate) title: SharedString,
    /// The question.
    pub(crate) text: SharedString,
    /// What is affected.
    pub(crate) items: Vec<QuestionItem>,
    /// The note below the list.
    pub(crate) note: Option<SharedString>,
    /// The answers with their labels, in the order of the kind.
    pub(crate) answers: Vec<(QuestionAnswer, SharedString)>,
    /// How its dialog looks, when it is not one of the usual ones.
    pub(crate) look: Option<QuestionLook>,
}

impl AskedQuestion {
    /// Checks `question` against its `kind`, replaces the characters in its texts that disguise them (QUESTION-068), and gives it the number `id`.
    ///
    /// # Errors
    ///
    /// Returns what does not fit the kind.
    pub(crate) fn new(id: QuestionId, kind: QuestionKind, question: Question) -> Result<Self, QuestionError> {
        check_labels(&kind, &question.labels)?;
        let label_of = |answer: &QuestionAnswer| question.labels.iter().find(|(labelled, _)| *labelled == answer.id).map(|(_, label)| on_one_line(label));
        let answers = kind.answers.iter().filter_map(|answer| label_of(answer).map(|label| (*answer, label))).collect();
        let items = question.items.into_iter().map(QuestionItem::cleaned).collect();
        Ok(Self {
            id,
            kind,
            origin: question.origin,
            title: on_one_line(&question.title),
            text: on_lines(&question.text),
            items,
            note: question.note.as_ref().map(on_lines),
            answers,
            look: None,
        })
    }

    /// Returns the answer `id`, unless the question does not have it.
    pub(crate) fn answer(&self, id: &str) -> Option<QuestionAnswer> {
        self.answers.iter().map(|(answer, _)| *answer).find(|answer| answer.id == id)
    }

    /// Returns the fields of the state `shell.question`, with the part `part` of the items and `comparison`, the state of the two versions that
    /// it is about (QUESTION-060), for whoever asks right now. `is_on` says whether a permission is on.
    pub(crate) fn to_json(&self, part: StatePart, comparison: &Value, is_on: &dyn Fn(&AgentPermission) -> bool, app: &App) -> Value {
        let answers: Vec<Value> = self
            .answers
            .iter()
            .map(|(answer, label)| {
                json!({
                    "id": answer.id,
                    "label": label.as_ref(),
                    "isDefault": answer.is_default,
                    "isWayOut": answer.is_way_out,
                    "permissions": answer.permissions.iter().map(|permission| permission.name).collect::<Vec<_>>(),
                    "canAgentGive": self.kind.user_only.is_none() && answer.permissions.iter().all(|permission| is_on(permission)),
                })
            })
            .collect();
        let items = part.read_items(self.items.iter().skip(part.start()).map(|item| item.state(app)));
        let mut state = json!({
            "id": self.id.get(),
            "kind": self.kind.id,
            "title": self.title.as_ref(),
            "question": self.text.as_ref(),
            "note": self.note.as_ref().map(SharedString::as_ref),
            "answers": answers,
            "isUserOnly": self.kind.user_only.is_some(),
            "causedBy": match self.origin {
                CommandOrigin::User => "user",
                CommandOrigin::Agent(_) => "agent",
                CommandOrigin::Rustide => "rustide",
            },
            "items": items,
            "itemCount": self.items.len(),
            "firstItem": part.start(),
            "comparison": comparison,
        });
        // Hardly any question has a check box, so the others do not name it.
        if let (Some(check_box), Some(fields)) = (self.look.and_then(|look| look.check_box), state.as_object_mut()) {
            fields.insert("checkBox".to_owned(), check_box.state(app));
        }
        state
    }
}

/// Checks that `labels` names two to four answers of `kind`, each once, with its default and its way out among them.
fn check_labels(kind: &QuestionKind, labels: &[(&'static str, SharedString)]) -> Result<(), QuestionError> {
    for (index, (label, _)) in labels.iter().enumerate() {
        let answer = kind.answers.iter().find(|answer| answer.id == *label);
        let answer = answer.ok_or_else(|| QuestionError::UnknownAnswer { kind: kind.id, answer: (*label).to_owned() })?;
        if labels.iter().take(index).any(|(earlier, _)| earlier == label) {
            return Err(QuestionError::DuplicateAnswer { kind: kind.id, answer: answer.id });
        }
    }
    if !(FEWEST_ANSWERS..=MOST_ANSWERS).contains(&labels.len()) {
        return Err(QuestionError::AnswerCount { kind: kind.id, count: labels.len() });
    }
    let missing =
        kind.answers.iter().filter(|answer| answer.is_default || answer.is_way_out).find(|answer| !labels.iter().any(|(label, _)| *label == answer.id));
    missing.map_or(Ok(()), |answer| Err(QuestionError::MissingAnswer { kind: kind.id, answer: answer.id }))
}

/// Returns `text` with the replacement character for each character that disguises it, line breaks among them.
pub(crate) fn on_one_line(text: &SharedString) -> SharedString {
    if text.contains(disguises) { text.replace(disguises, REPLACEMENT).into() } else { text.clone() }
}

/// Returns `text` with the replacement character for each character that disguises it, except line breaks: a line feed, with or without a carriage return
/// before it.
fn on_lines(text: &SharedString) -> SharedString {
    let mut characters = text.chars().peekable();
    let mut cleaned = String::with_capacity(text.len());
    while let Some(character) = characters.next() {
        let is_line_break = character == '\n' || (character == '\r' && characters.peek() == Some(&'\n'));
        if is_line_break || !disguises(character) {
            cleaned.push(character);
        } else {
            cleaned.push_str(REPLACEMENT);
        }
    }
    cleaned.into()
}
