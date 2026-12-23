//! The [`StackTraceLine`] and [`ShownStackTrace`] types.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    ptr,
    sync::{Arc, Weak},
};

use gpui::SharedString;
use parking_lot::Mutex;
use rustide_workspace::SolutionTree;

use crate::{
    result_text::{ResultText, ResultTexts},
    test_item::can_open_named_file,
};

/// The namespaces of the test frameworks and of the test platform. An entry of a stack trace whose method is in one of them is left out (TESTEXP-052).
const FRAMEWORK_NAMESPACES: [&str; 5] = ["Xunit", "NUnit", "Microsoft.VisualStudio.TestTools", "Microsoft.VisualStudio.TestPlatform", "Microsoft.TestPlatform"];

/// A line of the stack trace of a failed test, as the details show it (TESTEXP-052).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StackTraceLine {
    /// The line as the test framework wrote it.
    pub(crate) text: SharedString,
    /// The file and the line in it, counted from 1, that the line names, when it is an entry that names both.
    pub(crate) place: Option<(PathBuf, u32)>,
    /// Whether the file belongs to the open solution, so that the line is a link to the place.
    pub(crate) is_link: bool,
}

impl StackTraceLine {
    /// Returns the lines of `trace` that the details show: all but the entries inside a test framework. An entry whose file belongs to the solution with
    /// the tree `tree` is a link. The solution is asked about each file once, however many lines name it.
    pub(crate) fn shown(trace: &ResultText, tree: Option<&SolutionTree>) -> Vec<Self> {
        // What was cut may lack the end of its last line, and half a number is another line (TESTEXP-130).
        let cut_line = trace.is_cut.then(|| trace.text.lines().count().saturating_sub(1));
        let mut is_in_solution: HashMap<PathBuf, bool> = HashMap::new();
        let mut lines = Vec::new();
        for (index, line) in trace.text.lines().enumerate() {
            let entry = entry_parts(line);
            if entry.is_some_and(|(method, _)| is_in_framework(method)) {
                continue;
            }
            let place = entry.filter(|_| cut_line != Some(index)).and_then(|(_, rest)| place_in(rest));
            let is_link = match (&place, tree) {
                (Some((file, _)), Some(solution)) => *is_in_solution.entry(file.clone()).or_insert_with(|| is_solution_file(file, solution)),
                (None, _) | (_, None) => false,
            };
            lines.push(Self { text: SharedString::from(line.to_owned()), place, is_link });
        }
        lines
    }

    /// Returns the lines that the details show of the stack trace among `texts`, as [`StackTraceLine::shown`] gives them: none without a stack trace.
    pub(crate) fn of_texts(texts: Option<&ResultTexts>, tree: Option<&SolutionTree>) -> Vec<Self> {
        texts.and_then(|all| all.stack_trace.as_ref()).map_or_else(Vec::new, |trace| Self::shown(trace, tree))
    }

    /// Returns the file and the line that the line leads to, or `None` when it is no link.
    pub(crate) fn link(&self) -> Option<(&Path, u32)> {
        self.place.as_ref().filter(|_| self.is_link).map(|(file, line)| (file.as_path(), *line))
    }
}

/// Returns whether `file`, which a line of a stack trace names, belongs to the solution with the tree `solution` and may be opened, so that the line is a link
/// (TESTEXP-052). Neither the disk nor the network is asked.
pub(crate) fn is_solution_file(file: &Path, solution: &SolutionTree) -> bool {
    let folder = solution.node(solution.root()).and_then(|root| root.path()?.parent());
    can_open_named_file(file, folder) && solution.contains_file(solution.root(), file)
}

/// Returns the method of the entry that `line` is, and what follows its parameters, or `None` when the line is no entry. An entry is a word of the runtime,
/// the name of a method with its namespace and type, without a blank in it, and the parameters in parentheses: `at Shop.Cart.Add(Int32 price)`. The word
/// differs with the language of the runtime, so it is not looked at.
fn entry_parts(line: &str) -> Option<(&str, &str)> {
    let (_word, named) = line.trim_start().split_once(char::is_whitespace)?;
    let (method, after_name) = named.trim_start().split_once('(')?;
    let (_parameters, rest) = after_name.split_once(')')?;
    (!method.is_empty() && !method.contains(char::is_whitespace)).then_some((method, rest))
}

/// Returns whether `method`, written with its namespace and type, is in one of [`FRAMEWORK_NAMESPACES`] or in a namespace inside one.
fn is_in_framework(method: &str) -> bool {
    FRAMEWORK_NAMESPACES.iter().any(|namespace| method.strip_prefix(namespace).is_some_and(|rest| rest.starts_with('.')))
}

/// Returns the file and the line that `rest` names, which follows the parameters of an entry: `in C:\shop\Cart.cs:line 14`. The words are the runtime's, so
/// only their places count: the number ends the text, after the last colon, and the path stands before that colon, after one word at most. A path that is
/// not absolute names no file that could be opened.
fn place_in(rest: &str) -> Option<(PathBuf, u32)> {
    let (before, after) = rest.trim().rsplit_once(':')?;
    let line = after.split_whitespace().next_back()?.parse::<u32>().ok().filter(|number| *number > 0)?;
    let whole = before.trim();
    let after_a_word = whole.split_once(char::is_whitespace).map(|(_word, path)| path.trim_start());
    let file = [Some(whole), after_a_word].into_iter().flatten().map(Path::new).find(|path| path.is_absolute())?;
    Some((file.to_path_buf(), line))
}

/// The lines of the stack trace that the details showed last. They are kept for as long as they are asked for the same result and the same solution.
///
/// Asking the solution about every file takes longer the more projects there are, so a background thread does that with [`Self::lines`], and the user interface
/// shows what [`Self::shown`] returns meanwhile.
#[derive(Debug, Default)]
pub(crate) struct ShownStackTrace {
    /// What was asked for last, and the answer.
    kept: Mutex<Option<KeptLines>>,
}

/// The lines of one stack trace, with what they were found for.
#[derive(Debug)]
struct KeptLines {
    /// The texts of the result.
    texts: Arc<ResultTexts>,
    /// The tree of the solution, which is not kept alive for this.
    tree: Option<Weak<SolutionTree>>,
    /// The lines.
    lines: Arc<[StackTraceLine]>,
}

impl ShownStackTrace {
    /// Returns the lines that the details show of the stack trace among `texts`, as [`StackTraceLine::of_texts`] gives them for the solution with the tree
    /// `tree`. They are looked for again only when the texts or the tree are others than the last time.
    pub(crate) fn lines(&self, texts: Option<&Arc<ResultTexts>>, tree: Option<&Arc<SolutionTree>>) -> Arc<[StackTraceLine]> {
        let Some(texts) = texts.filter(|all| all.stack_trace.is_some()) else { return Arc::default() };
        if let Some(same) = self.kept.lock().as_ref().filter(|last| last.is_for(texts, tree)) {
            return Arc::clone(&same.lines);
        }
        // The lock is not held while the solution is asked, because the user interface takes it.
        let lines: Arc<[StackTraceLine]> = StackTraceLine::of_texts(Some(texts), tree.map(Arc::as_ref)).into();
        *self.kept.lock() = Some(KeptLines { texts: Arc::clone(texts), tree: tree.map(Arc::downgrade), lines: Arc::clone(&lines) });
        lines
    }

    /// Returns the lines to show of the stack trace among `texts` right now, without asking the solution about a file: those found last for these texts,
    /// although the solution may have changed since, or else the lines without a link.
    pub(crate) fn shown(&self, texts: Option<&Arc<ResultTexts>>) -> Arc<[StackTraceLine]> {
        let Some(texts) = texts else { return Arc::default() };
        let found = self.kept.lock().as_ref().filter(|last| Arc::ptr_eq(&last.texts, texts)).map(|last| Arc::clone(&last.lines));
        found.unwrap_or_else(|| StackTraceLine::of_texts(Some(texts), None).into())
    }

    /// Returns whether [`Self::lines`] has nothing to look for: it was asked last for `texts` and the solution with the tree `tree`, or there is no stack
    /// trace.
    pub(crate) fn is_found(&self, texts: &Arc<ResultTexts>, tree: Option<&Arc<SolutionTree>>) -> bool {
        texts.stack_trace.is_none() || self.kept.lock().as_ref().is_some_and(|last| last.is_for(texts, tree))
    }
}

impl KeptLines {
    /// Returns whether the lines were found for these very texts and this very tree.
    fn is_for(&self, texts: &Arc<ResultTexts>, tree: Option<&Arc<SolutionTree>>) -> bool {
        let is_same_tree = match (&self.tree, tree) {
            (None, None) => true,
            (Some(kept), Some(asked)) => ptr::eq(kept.as_ptr(), Arc::as_ptr(asked)),
            (None, Some(_)) | (Some(_), None) => false,
        };
        is_same_tree && Arc::ptr_eq(&self.texts, texts)
    }
}

#[cfg(test)]
#[path = "../tests/unit/stack_trace.rs"]
mod tests;
