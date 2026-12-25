//! The [`ExceptionText`] type.

use gpui::SharedString;
use rustide_debug_adapter::{ExceptionBreakMode, ExceptionDetails, ThrownException};
use rustide_text::turns_direction;
use rustide_user_interface::single_line;

use crate::type_name::TypeName;

/// How many characters of the text of an exception are shown at once (DEBUGRUN-125).
pub(crate) const PART_LENGTH: usize = 4_096;

/// What the lines begin with that are written here. No other line begins so, or the program could forge one (DEBUGRUN-125).
const INNER_EXCEPTION: &str = "Inner exception:";
/// See [`INNER_EXCEPTION`].
const MODULE: &str = "Module:";
/// See [`INNER_EXCEPTION`].
const STACK_TRACE: &str = "Stack trace:";

/// What stands before a line of the program that must not stand at the edge.
const INDENTATION: &str = "    ";

/// The heading as long as the exception is only thrown, or nobody knows more of it (DEBUGRUN-061).
const THROWN: &str = "Exception Thrown";

/// What the exception window says of an exception (DEBUGRUN-061, DEBUGRUN-125). The words come from the debugged program, so they are cleaned first: no text
/// can pose as something else (DEBUGRUN-083). They can be as long as an answer of the debugger, so this is made on a background thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ExceptionText {
    /// The heading of the window.
    pub(crate) heading: &'static str,
    /// The text, in parts of at most [`PART_LENGTH`] characters. There is at least one.
    pub(crate) parts: Vec<SharedString>,
    /// Why the debugger did not tell the exception, or `None` when it did.
    pub(crate) reason: Option<SharedString>,
    /// How many bytes at the beginning of the first part are the type with its colon.
    pub(crate) bold_length: usize,
    /// The full name of the type, cut off when it is long; `None` when the debugger did not tell it.
    pub(crate) type_name: Option<SharedString>,
    /// The type as the list of Exception Settings has it, or `None` when it cannot be in the list.
    pub(crate) listed_as: Option<TypeName>,
    /// The name of the module that threw it, cut off when it is long; `None` when the debugger did not tell it.
    pub(crate) module: Option<SharedString>,
    /// Whether the program paused because the type is checked in Exception Settings (DEBUGRUN-062).
    pub(crate) is_type_checked: bool,
    /// What Copy Details copies.
    pub(crate) details: String,
}

impl ExceptionText {
    /// Returns what the window says of `thrown`.
    pub(crate) fn of_exception(thrown: &ThrownException) -> Self {
        let exceptions = with_inner(&thrown.details);
        let mut lines: Vec<String> = exceptions.iter().map(|details| sentence(details)).collect();
        let indentation = lines.first_mut().map_or(0, indent_forged);
        let details = exceptions.iter().zip(&lines).map(|(told, line)| format!("{line}{}", origin_of(told)));
        let type_name = one_line(&thrown.details.full_type_name);
        let parts = parts_of(&joined(lines.iter().cloned()));
        let colon_length = usize::from(!type_name.is_empty() && thrown.details.message.is_some());
        let bold_length = if type_name.is_empty() { 0 } else { indentation.saturating_add(type_name.len()).saturating_add(colon_length) };
        Self {
            heading: match thrown.break_mode {
                ExceptionBreakMode::Unhandled => "Exception Unhandled",
                ExceptionBreakMode::UserUnhandled => "Exception Unhandled in User Code",
                ExceptionBreakMode::Always | ExceptionBreakMode::Never => THROWN,
            },
            reason: None,
            bold_length: parts.first().map_or(0, |first| bold_length.min(first.len())),
            parts,
            listed_as: TypeName::parse(&thrown.details.full_type_name).ok(),
            type_name: told(&type_name),
            module: told(&one_line(&thrown.details.source)),
            is_type_checked: thrown.break_mode == ExceptionBreakMode::Always,
            details: joined(details),
        }
    }

    /// Returns what the window says when the debugger did not tell the exception because of `reason`, with `pause_text`, what it said of the pause.
    pub(crate) fn of_reason(reason: &str, pause_text: Option<&str>) -> Self {
        let why = one_line(reason);
        let mut lines: Vec<String> =
            [Some(why.as_str()), pause_text.map(one_line).as_deref()].into_iter().flatten().map(|line| single_line(line).into()).collect();
        for line in &mut lines {
            indent_forged(line);
        }
        let details = lines.join("\n");
        Self {
            heading: THROWN,
            reason: told(&why),
            parts: parts_of(&details),
            bold_length: 0,
            type_name: None,
            listed_as: None,
            module: None,
            is_type_checked: false,
            details,
        }
    }
}

/// Returns `outermost` and all exceptions inside it in their order, each with those inside it before the next one.
fn with_inner(outermost: &ExceptionDetails) -> Vec<&ExceptionDetails> {
    let mut exceptions = Vec::new();
    // Those that are still to come, the next one last.
    let mut waiting = vec![outermost];
    while let Some(next) = waiting.pop() {
        exceptions.push(next);
        waiting.extend(next.inner.iter().rev());
    }
    exceptions
}

/// Returns `lines` below each other, those behind the first as what they tell of an inner exception.
fn joined(lines: impl Iterator<Item = String>) -> String {
    lines.collect::<Vec<_>>().join(&format!("\n{INNER_EXCEPTION} "))
}

/// Returns whether `text` begins as a line that is written here.
fn looks_written_here(text: &str) -> bool {
    [INNER_EXCEPTION, MODULE, STACK_TRACE].iter().any(|beginning| text.starts_with(beginning))
}

/// Indents `line`, which begins with words of the program or the debugger, if it looks like one that is written here. Returns by how many bytes.
fn indent_forged(line: &mut String) -> usize {
    if !looks_written_here(line) {
        return 0;
    }
    line.insert_str(0, INDENTATION);
    INDENTATION.len()
}

/// Returns the type of the exception with `details` and its message in quotation marks, or the one of them that there is. The lines of the message but its
/// first are indented.
fn sentence(details: &ExceptionDetails) -> String {
    let type_name = one_line(&details.full_type_name);
    match &details.message {
        Some(message) if type_name.is_empty() => format!("'{}'", indented(message)),
        Some(message) => format!("{type_name}: '{}'", indented(message)),
        None => type_name,
    }
}

/// Returns the lines with the module and the stack trace of the exception with `details`, as far as the debugger told them.
fn origin_of(details: &ExceptionDetails) -> String {
    let (module, stack_trace) = (one_line(&details.source), indented(&details.stack_trace));
    let module_line = if module.is_empty() { String::new() } else { format!("\n{MODULE} {module}") };
    let trace_lines = if stack_trace.is_empty() { String::new() } else { format!("\n{STACK_TRACE}\n{INDENTATION}{stack_trace}") };
    format!("{module_line}{trace_lines}")
}

/// Returns `text` as [`clean`] does, with every line but the first indented.
fn indented(text: &str) -> String {
    clean(text).replace('\n', &format!("\n{INDENTATION}"))
}

/// Returns `text` as it is shown and kept in the state, or `None` when it is empty.
fn told(text: &str) -> Option<SharedString> {
    (!text.is_empty()).then(|| single_line(text))
}

/// Returns `text` in parts of at most [`PART_LENGTH`] characters, at least one. No part begins in the middle of a line with what looks written here.
fn parts_of(text: &str) -> Vec<SharedString> {
    let mut parts = Vec::new();
    let mut rest = text;
    loop {
        let end = rest.char_indices().nth(PART_LENGTH).map_or(rest.len(), |(index, _)| index);
        let (longest, behind) = rest.split_at(end);
        let is_forged = looks_written_here(behind) && !longest.ends_with('\n');
        let (part, later) = if is_forged { rest.split_at(longest.char_indices().next_back().map_or(end, |(index, _)| index)) } else { (longest, behind) };
        parts.push(SharedString::from(part.to_owned()));
        if later.is_empty() {
            return parts;
        }
        rest = later;
    }
}

/// Returns `text` as [`clean`] does, with a space in place of each line break.
fn one_line(text: &str) -> String {
    clean(text).replace('\n', " ")
}

/// Returns `text` with every line break as one line feed, without marks that turn the direction of writing, and with a space in place of each other control
/// character (DEBUGRUN-125).
fn clean(text: &str) -> String {
    let mut characters = text.chars().peekable();
    let mut cleaned = String::with_capacity(text.len());
    while let Some(character) = characters.next() {
        match character {
            '\r' if characters.peek() == Some(&'\n') => {}
            '\r' | '\n' | '\u{2028}' | '\u{2029}' => cleaned.push('\n'),
            mark if turns_direction(mark) => {}
            other if other.is_control() => cleaned.push(' '),
            other => cleaned.push(other),
        }
    }
    cleaned
}

#[cfg(test)]
#[path = "../tests/unit/exception_text.rs"]
mod tests;
