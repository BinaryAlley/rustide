//! The [`FakeExpressionReader`] type.

use std::{
    collections::{HashMap, HashSet},
    path::Path,
    sync::Arc,
};

use futures_channel::oneshot;
use parking_lot::Mutex;
use rustide_host_protocol::ReadExpressionOutcome;
use rustide_language::LanguageServiceError;

use crate::{ExpressionReader, ExpressionToRead, PendingExpressionReading, PlainSyntax};

/// What a language service answers.
type Answer = Result<ReadExpressionOutcome, LanguageServiceError>;

/// A reader of the expressions in every file, whose answers a test sets, and which records what it is asked. What has no answer yet waits for one.
#[derive(Debug, Clone, Default)]
pub struct FakeExpressionReader {
    /// What the reader does, shared with the test.
    behavior: Arc<Mutex<Behavior>>,
}

/// What a [`FakeExpressionReader`] does, and what it was asked.
#[derive(Debug, Default)]
struct Behavior {
    /// The answers by the text of their expression.
    answers: HashMap<String, Answer>,
    /// The answers for setting an expression, by its text. One without such an answer gets that for the expression.
    setting_answers: HashMap<String, Answer>,
    /// The expressions that do not look as if they could be set.
    unsettable: HashSet<String>,
    /// What the expressions set that look like assignments.
    targets: HashMap<String, String>,
    /// What the syntax of an expression shows; [`PlainSyntax::Other`] for every other one.
    syntaxes: HashMap<String, PlainSyntax>,
    /// The version of the text of every file.
    version: Option<u64>,
    /// What was asked.
    asked: Vec<ExpressionToRead>,
    /// Who waits for an answer, in the order in which they asked.
    waiting: Vec<(String, oneshot::Sender<Answer>)>,
}

impl FakeExpressionReader {
    /// Makes the reader answer `answer` at once each time that it is asked for `expression` from now on.
    pub fn set_answer(&self, expression: &str, answer: Answer) {
        self.behavior.lock().answers.insert(expression.to_owned(), answer);
    }

    /// Makes the reader answer `answer` at once each time that it is asked for a new value of `expression` from now on.
    pub fn set_setting_answer(&self, expression: &str, answer: Answer) {
        self.behavior.lock().setting_answers.insert(expression.to_owned(), answer);
    }

    /// Makes `expression` look like something without a place for a value, which every other one looks to have.
    pub fn set_unsettable(&self, expression: &str) {
        self.behavior.lock().unsettable.insert(expression.to_owned());
    }

    /// Lets every question wait again until [`Self::answer_waiting`], whatever was to be answered at once.
    pub fn forget_answers(&self) {
        let mut behavior = self.behavior.lock();
        behavior.answers.clear();
        behavior.setting_answers.clear();
    }

    /// Makes the syntax of `expression` show `syntax`.
    pub fn set_syntax(&self, expression: &str, syntax: PlainSyntax) {
        self.behavior.lock().syntaxes.insert(expression.to_owned(), syntax);
    }

    /// Makes `expression` look like an assignment to `target`, which no other one does.
    pub fn set_target(&self, expression: &str, target: &str) {
        self.behavior.lock().targets.insert(expression.to_owned(), target.to_owned());
    }

    /// Makes `version` the version of the text of every file.
    pub fn set_version(&self, version: Option<u64>) {
        self.behavior.lock().version = version;
    }

    /// Answers `answer` to the first one that waits for `expression`, and returns whether somebody still wanted it.
    pub fn answer_waiting(&self, expression: &str, answer: Answer) -> bool {
        let mut behavior = self.behavior.lock();
        let Some(index) = behavior.waiting.iter().position(|(waiting, _)| waiting == expression) else { return false };
        let (_, sender) = behavior.waiting.remove(index);
        sender.send(answer).is_ok()
    }

    /// Returns what was asked, in the order in which it was.
    pub fn asked(&self) -> Vec<ExpressionToRead> {
        self.behavior.lock().asked.clone()
    }
}

impl ExpressionReader for FakeExpressionReader {
    fn can_read(&self, _path: &Path) -> bool {
        true
    }

    fn document_version(&self, _path: &Path) -> Option<u64> {
        self.behavior.lock().version
    }

    fn read(&self, asked: ExpressionToRead) -> PendingExpressionReading {
        let mut behavior = self.behavior.lock();
        behavior.asked.push(asked.clone());
        let for_setting = behavior.setting_answers.get(&asked.expression).filter(|_| asked.value.is_some());
        if let Some(answer) = for_setting.or_else(|| behavior.answers.get(&asked.expression)) {
            let answer = answer.clone();
            return Box::pin(async move { answer });
        }
        let (sender, receiver) = oneshot::channel();
        behavior.waiting.push((asked.expression, sender));
        Box::pin(async move { receiver.await.unwrap_or(Err(LanguageServiceError::Outdated)) })
    }

    fn plain_syntax(&self, expression: &str) -> PlainSyntax {
        self.behavior.lock().syntaxes.get(expression).copied().unwrap_or(PlainSyntax::Other)
    }

    fn looks_settable(&self, expression: &str) -> bool {
        !self.behavior.lock().unsettable.contains(expression)
    }

    fn assigned_target(&self, expression: &str) -> Option<String> {
        self.behavior.lock().targets.get(expression).cloned()
    }
}
