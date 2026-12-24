//! The [`BreakpointMessage`] type, and what a message is made of.

use std::mem;

use crate::{BreakpointSettingsError, breakpoint_expression::check_text};

/// How many of the newest functions `$CALLSTACK` names at most.
const NAMED_CALLS: u32 = 50;

/// The names of the public documentation that the debugger does not tell (BREAKPOINT-084).
const NAMES_NOT_KNOWN: [&str; 2] = ["$ADDRESS", "$TICK"];

/// What a breakpoint writes to the output when it takes effect (BREAKPOINT-084).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BreakpointMessage {
    /// The message as the user wrote it.
    text: String,
    /// What it is made of, in order.
    pieces: Vec<MessagePiece>,
}

/// A part of a message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum MessagePiece {
    /// Text that is written as it is.
    Text(String),
    /// An expression of the program, whose value is written.
    Expression(String),
    /// A name, for which something that the session knows is written.
    Name(MessageName),
}

/// What the names that begin with a dollar sign stand for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MessageName {
    /// The function in which the breakpoint is.
    Function,
    /// The function that called it.
    Caller,
    /// The functions on the call stack.
    CallStack,
    /// The number of the thread.
    ThreadId,
    /// The name of the thread.
    ThreadName,
    /// The number of the process.
    ProcessId,
    /// The name of the process.
    ProcessName,
}

impl MessageName {
    /// Every name with what is written in a message for it.
    const ALL: [(&'static str, Self); 7] = [
        ("$FUNCTION", Self::Function),
        ("$CALLER", Self::Caller),
        ("$CALLSTACK", Self::CallStack),
        ("$TID", Self::ThreadId),
        ("$TNAME", Self::ThreadName),
        ("$PID", Self::ProcessId),
        ("$PNAME", Self::ProcessName),
    ];
}

impl BreakpointMessage {
    /// Creates the message `text`.
    ///
    /// # Errors
    ///
    /// Returns [`BreakpointSettingsError::Empty`], [`BreakpointSettingsError::TooLong`] or [`BreakpointSettingsError::ControlCharacter`] for a text that is
    /// no message, [`BreakpointSettingsError::UnbalancedBraces`] and [`BreakpointSettingsError::EmptyBraces`] for braces without an expression, and
    /// [`BreakpointSettingsError::NameNotKnown`] for a name that the debugger does not tell.
    pub fn new(text: String) -> Result<Self, BreakpointSettingsError> {
        check_text(&text)?;
        let pieces = pieces_of(&text)?;
        Ok(Self { text, pieces })
    }

    /// Returns the message as the user wrote it.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Returns what the message is made of, in order.
    pub(crate) fn pieces(&self) -> &[MessagePiece] {
        &self.pieces
    }

    /// Returns how many of the newest frames of the call stack the message needs, of which the newest is always one.
    pub(crate) fn frame_count(&self) -> u32 {
        let needed = self.pieces.iter().map(|piece| match piece {
            MessagePiece::Name(MessageName::CallStack) => NAMED_CALLS,
            MessagePiece::Name(MessageName::Caller) => 2,
            MessagePiece::Name(MessageName::Function | MessageName::ThreadId | MessageName::ThreadName | MessageName::ProcessId | MessageName::ProcessName)
            | MessagePiece::Text(_)
            | MessagePiece::Expression(_) => 1,
        });
        needed.max().unwrap_or(1)
    }
}

/// Takes the message `text` apart.
///
/// # Errors
///
/// Returns what is wrong with its braces and names, as [`BreakpointMessage::new`] says.
fn pieces_of(text: &str) -> Result<Vec<MessagePiece>, BreakpointSettingsError> {
    let mut pieces = Vec::new();
    let mut plain = String::new();
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        let special = if let Some(after) = rest.strip_prefix("{{") {
            plain.push('{');
            rest = after;
            continue;
        } else if let Some(after) = rest.strip_prefix("}}") {
            plain.push('}');
            rest = after;
            continue;
        } else if let Some(after) = rest.strip_prefix('{') {
            let (expression, behind) = expression_in(after)?;
            rest = behind;
            Some(MessagePiece::Expression(expression))
        } else if first == '}' {
            return Err(BreakpointSettingsError::UnbalancedBraces);
        } else {
            let word = if first == '$' { word_at(rest) } else { "" };
            if let Some(name) = NAMES_NOT_KNOWN.into_iter().find(|name| *name == word) {
                return Err(BreakpointSettingsError::NameNotKnown { name });
            }
            let known = MessageName::ALL.into_iter().find(|(name, _)| *name == word).map(|(_, known)| MessagePiece::Name(known));
            let length = if known.is_some() { word.len() } else { first.len_utf8() };
            let (taken, behind) = rest.split_at(length);
            rest = behind;
            if known.is_none() {
                plain.push_str(taken);
            }
            known
        };
        if let Some(piece) = special {
            if !plain.is_empty() {
                pieces.push(MessagePiece::Text(mem::take(&mut plain)));
            }
            pieces.push(piece);
        }
    }
    if !plain.is_empty() {
        pieces.push(MessagePiece::Text(plain));
    }
    Ok(pieces)
}

/// Returns the dollar sign at the start of `text` with the letters, digits and underscores that follow it.
fn word_at(text: &str) -> &str {
    let is_of_word = |character: char| character.is_alphanumeric() || character == '_';
    let end = text.char_indices().skip(1).find(|(_, character)| !is_of_word(*character)).map_or(text.len(), |(index, _)| index);
    text.get(..end).unwrap_or_default()
}

/// Returns the expression that begins `text`, up to the brace that closes it, and what is behind that brace. Braces inside of the expression come in pairs.
///
/// # Errors
///
/// Returns [`BreakpointSettingsError::UnbalancedBraces`] when no brace closes it and [`BreakpointSettingsError::EmptyBraces`] when there is nothing in it.
fn expression_in(text: &str) -> Result<(String, &str), BreakpointSettingsError> {
    let mut depth = 0_usize;
    for (index, character) in text.char_indices() {
        match character {
            '{' => depth = depth.saturating_add(1),
            '}' if depth == 0 => {
                let (expression, behind) = text.split_at(index);
                let trimmed = expression.trim();
                let after = behind.strip_prefix('}').unwrap_or_default();
                return if trimmed.is_empty() { Err(BreakpointSettingsError::EmptyBraces) } else { Ok((trimmed.to_owned(), after)) };
            }
            '}' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    Err(BreakpointSettingsError::UnbalancedBraces)
}

#[cfg(test)]
#[path = "../tests/unit/breakpoint_message.rs"]
mod tests;
