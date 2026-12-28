//! The [`FakeExpressionReader`] type.

use std::{collections::HashMap, path::Path, sync::Arc};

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

    /// Makes the syntax of `expression` show `syntax`.
    pub fn set_syntax(&self, expression: &str, syntax: PlainSyntax) {
        self.behavior.lock().syntaxes.insert(expression.to_owned(), syntax);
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
        if let Some(answer) = behavior.answers.get(&asked.expression) {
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
}
