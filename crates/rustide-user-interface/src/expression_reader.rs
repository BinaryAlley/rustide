//! The extension point by which a language reads what a user typed for the debugger: [`ExpressionReader`] and [`ExpressionReaders`] (EXPREAD-001).

use std::{
    fmt,
    future::Future,
    path::{Path, PathBuf},
    pin::Pin,
    sync::Arc,
};

use gpui::{App, Global};
use rustide_host_protocol::ReadExpressionOutcome;
use rustide_language::LanguageServiceError;

/// The answer to an [`ExpressionToRead`]. Dropping it before it is ready says that nobody needs it any more.
pub type PendingExpressionReading = Pin<Box<dyn Future<Output = Result<ReadExpressionOutcome, LanguageServiceError>> + Send>>;

/// An expression that a user typed, and the statement where it is to be read as if it stood directly before it (EXPREAD-010).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ExpressionToRead {
    /// The path of the file with the statement, as the debugger writes it.
    pub path: PathBuf,
    /// The version of the file's text, or `None` when the file is not open.
    pub version: Option<u64>,
    /// The line of the statement, counted from zero.
    pub line: u32,
    /// The column of the statement, counted from zero in UTF-16 units.
    pub column: u32,
    /// The expression.
    pub expression: String,
    /// What the user typed as its new value, or `None` when nothing is to be set.
    pub value: Option<String>,
}

/// What the syntax of an expression shows without anything being known of its names (EXPREAD-004).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlainSyntax {
    /// It is only the name of a variable, whose value can rightly be an exception.
    Name,
    /// It has only names, members, elements, literals, and arithmetic or comparisons of these, which a debugger evaluates as the language does.
    Compound,
    /// It has something else in it, or it is no expression.
    Other,
}

/// What reads expressions in the files of a language before the debugger evaluates them (EXPREAD-001 to EXPREAD-005).
///
/// This is the expression reading extension point on the language's side. Its contract:
///
/// - A language registers a reader with [`ExpressionReaders::register`]. Of several that can read a file, the one registered last does.
/// - The files need not be open in an editor, since a program can be paused in any of them. That is why this is no part of what a language offers for an open
///   document.
/// - [`crate::ExpressionService`] is the only one who asks. It calls every method on the user interface thread, so none may block (AGENTS.md rule 24).
/// - The reader alone judges the expression. The service checks the limits of a plan and carries it out as it is.
/// - What the language service knows can change. The language says so with [`crate::LanguageKnowledge::mark_changed`], after which everything is read again.
pub trait ExpressionReader: fmt::Debug + Send + Sync {
    /// Returns whether the file at `path` is one of the language.
    fn can_read(&self, path: &Path) -> bool;

    /// Returns the version of the text of the file at `path` that the language service has, or `None` when the file is not open.
    fn document_version(&self, path: &Path) -> Option<u64>;

    /// Asks the language service what `asked` means and how the debugger can evaluate it.
    fn read(&self, asked: ExpressionToRead) -> PendingExpressionReading;

    /// Returns what the syntax of `expression` shows, for when the language service does not answer. It goes by a list of what is allowed.
    fn plain_syntax(&self, expression: &str) -> PlainSyntax;

    /// Returns whether `expression` is a name, a member or an element as far as the syntax shows, so that a value could be assigned to it (VARIABLES-118).
    fn looks_settable(&self, expression: &str) -> bool;

    /// Returns what `expression` gives another value as far as the syntax shows, when it is an assignment as a whole, such as `basket.Count` of
    /// `basket.Count += 2`. The service reads that afterwards when setting it told no value (EXPREAD-022).
    fn assigned_target(&self, expression: &str) -> Option<String>;
}

/// The registered [`ExpressionReader`]s.
#[derive(Debug, Default)]
pub struct ExpressionReaders(Vec<Arc<dyn ExpressionReader>>);

impl Global for ExpressionReaders {}

impl ExpressionReaders {
    /// Registers `reader` for the files that it can read, before all that were registered earlier.
    pub fn register(app: &mut App, reader: Arc<dyn ExpressionReader>) {
        app.default_global::<Self>().0.push(reader);
    }

    /// Returns what reads expressions in the file at `path`, or `None` when no language does.
    pub(crate) fn reader_for(app: &App, path: &Path) -> Option<Arc<dyn ExpressionReader>> {
        app.try_global::<Self>()?.0.iter().rev().find(|reader| reader.can_read(path)).cloned()
    }
}
