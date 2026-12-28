//! The check of the texts that the debugger evaluates (DEBUGRUN-151).

use std::str::Chars;

use crate::EvaluatedTextError;

/// The most characters of a text that the debugger is given. The pinned one took a name of 100,000 letters and ended at one of 1,000,000.
const MAXIMUM_LENGTH: usize = 65_536;

/// The most names, numbers, texts and signs of a text that the debugger is given. Nothing can lie deeper in each other than it has parts, so this limits every
/// kind of nesting, also those that are not brackets. The pinned debugger ended at 700 to 1,000 levels of type arguments, which have two parts each.
const MAXIMUM_PARTS: usize = 500;

/// The most brackets that are open at once in a text that the debugger is given. The pinned one ended at 550 to 700 levels of the worst kinds, and at 1,100 to
/// 1,200 round brackets.
const MAXIMUM_DEPTH: usize = 100;

/// Checks that `text` can be given to the debugger to be evaluated: that nothing in it is known to end the debugger and the program with it, or to have it
/// evaluate something else than the text (DEBUGRUN-151). Whether it is an expression at all is not looked at.
///
/// The text is read as the pinned debugger reads it, which is C# 7: it does not know texts between three quotation marks.
///
/// # Errors
///
/// Returns why the debugger must not get it.
pub fn check_evaluated_text(text: &str) -> Result<(), EvaluatedTextError> {
    if text.chars().nth(MAXIMUM_LENGTH).is_some() {
        return Err(EvaluatedTextError::TooLong);
    }
    if text.contains('\0') {
        return Err(EvaluatedTextError::NulCharacter);
    }
    let mut reader = PartReader { rest: text.chars(), part_count: 0, depth: 0, is_in_word: false };
    while let Some(character) = reader.rest.next() {
        reader.take(character)?;
    }
    Ok(())
}

/// Goes through a text part by part, without a call for each level of what lies in each other.
struct PartReader<'text> {
    /// What was not read yet.
    rest: Chars<'text>,
    /// How many parts there were.
    part_count: usize,
    /// How many brackets are open.
    depth: usize,
    /// Whether the character before belongs to a name or a number, which goes on with the next letter.
    is_in_word: bool,
}

impl PartReader<'_> {
    /// Takes `character`, which is outside of texts, character literals and comments, and what belongs to it.
    fn take(&mut self, character: char) -> Result<(), EvaluatedTextError> {
        let following = self.rest.as_str();
        match character {
            '"' | '\'' => {
                self.count_part()?;
                self.pass_literal(character)
            }
            '@' if following.starts_with('"') => {
                self.count_part()?;
                self.pass_verbatim_text();
                Ok(())
            }
            '$' if following.starts_with('"') || following.starts_with("@\"") => Err(EvaluatedTextError::InterpolatedText),
            '#' => Err(EvaluatedTextError::Directive),
            '/' if following.starts_with('/') => self.pass_line_comment(),
            '/' if following.starts_with('*') => self.pass_block_comment(),
            _ if character > '\u{FFFF}' => Err(EvaluatedTextError::WideCharacter),
            _ => self.take_plain(character),
        }
    }

    /// Counts `character`, which is a sign, a space, or a letter of a name or a number.
    fn take_plain(&mut self, character: char) -> Result<(), EvaluatedTextError> {
        if character.is_whitespace() {
            self.is_in_word = false;
            return Ok(());
        }
        if character.is_alphanumeric() || character == '_' {
            if !self.is_in_word {
                self.count_part()?;
                self.is_in_word = true;
            }
            return Ok(());
        }
        match character {
            '(' | '[' | '{' => self.depth = self.depth.saturating_add(1),
            ')' | ']' | '}' => self.depth = self.depth.saturating_sub(1),
            _ => {}
        }
        if self.depth > MAXIMUM_DEPTH {
            return Err(EvaluatedTextError::NestedTooDeeply);
        }
        self.count_part()
    }

    /// Counts a part that is no name and no number, or the first letter of one.
    const fn count_part(&mut self) -> Result<(), EvaluatedTextError> {
        self.is_in_word = false;
        self.part_count = self.part_count.saturating_add(1);
        if self.part_count > MAXIMUM_PARTS { Err(EvaluatedTextError::TooManyParts) } else { Ok(()) }
    }

    /// Goes past the rest of a text or a character literal that `quote` has begun. One that is not closed ends with the whole text.
    fn pass_literal(&mut self, quote: char) -> Result<(), EvaluatedTextError> {
        let mut is_half_open = false;
        while let Some(character) = self.rest.next() {
            if is_line_break(character) {
                return Err(EvaluatedTextError::LineBreakInLiteral);
            }
            let half = if character == '\\' { self.escaped_half()? } else { None };
            if is_half_open != (half == Some(CharacterHalf::Second)) {
                return Err(EvaluatedTextError::HalfCharacter);
            }
            is_half_open = half == Some(CharacterHalf::First);
            if character == quote {
                return Ok(());
            }
        }
        if is_half_open { Err(EvaluatedTextError::HalfCharacter) } else { Ok(()) }
    }

    /// Goes past what belongs to a backslash in a text, and returns which half of a character beyond the basic plane it stands for, if it does for one.
    fn escaped_half(&mut self) -> Result<Option<CharacterHalf>, EvaluatedTextError> {
        let digit_limit = match self.rest.next() {
            Some('u' | 'x') => 4,
            Some('U') => 8,
            Some(character) if is_line_break(character) => return Err(EvaluatedTextError::LineBreakInLiteral),
            Some(_) | None => return Ok(None),
        };
        let mut value = 0_u32;
        for _ in 0..digit_limit {
            let Some(digit) = self.rest.as_str().chars().next().and_then(|character| character.to_digit(16)) else { break };
            self.rest.next();
            value = (value << 4) | digit;
        }
        Ok(match value {
            0xD800..=0xDBFF => Some(CharacterHalf::First),
            0xDC00..=0xDFFF => Some(CharacterHalf::Second),
            _ => None,
        })
    }

    /// Goes past the rest of a verbatim text, whose first quotation mark comes next. In it, two of them stand for one, and a backslash for itself.
    fn pass_verbatim_text(&mut self) {
        self.rest.next();
        while let Some(character) = self.rest.next() {
            if character == '"' {
                if !self.rest.as_str().starts_with('"') {
                    return;
                }
                self.rest.next();
            }
        }
    }

    /// Goes past the rest of a comment that ends with its line, whose second slash comes next.
    fn pass_line_comment(&mut self) -> Result<(), EvaluatedTextError> {
        self.is_in_word = false;
        self.rest.next();
        let is_documentation = self.rest.as_str().starts_with('/');
        while let Some(character) = self.rest.next().filter(|character| !is_line_break(*character)) {
            self.take_from_comment(character, is_documentation)?;
        }
        Ok(())
    }

    /// Goes past the rest of a comment that ends with `*/`, whose first asterisk comes next.
    fn pass_block_comment(&mut self) -> Result<(), EvaluatedTextError> {
        self.is_in_word = false;
        self.rest.next();
        let is_documentation = self.rest.as_str().starts_with('*');
        while let Some(character) = self.rest.next() {
            if character == '*' && self.rest.as_str().starts_with('/') {
                self.rest.next();
                break;
            }
            self.take_from_comment(character, is_documentation)?;
        }
        Ok(())
    }

    /// Takes `character` of a comment. The debugger reads the elements in a documentation comment, which can lie in each other, so its signs count.
    const fn take_from_comment(&mut self, character: char, is_documentation: bool) -> Result<(), EvaluatedTextError> {
        if is_documentation && character.is_ascii_punctuation() { self.count_part() } else { Ok(()) }
    }
}

/// Which half of a character beyond the basic plane an escape in a text stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CharacterHalf {
    /// The one that has to be first.
    First,
    /// The one that has to be right behind it.
    Second,
}

/// Returns whether a line ends at `character` in the language of the program.
const fn is_line_break(character: char) -> bool {
    matches!(character, '\r' | '\n' | '\u{85}' | '\u{2028}' | '\u{2029}')
}

#[cfg(test)]
#[path = "../tests/unit/evaluated_text.rs"]
mod tests;
