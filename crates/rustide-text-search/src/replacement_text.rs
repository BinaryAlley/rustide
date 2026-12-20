//! The [`ReplacementText`] type and the [`PatternReplacement`] made of it.

use std::{
    iter::Peekable,
    ops::Range,
    str::CharIndices,
    sync::atomic::{AtomicBool, Ordering},
};

use regex::{Captures, Regex};
use rustide_text::{ByteOffset, LineEnding, TextEdit};

use crate::SearchedParts;

/// The most bytes that a text has after its matches were replaced: 64 MB (FINDFILES-057).
pub const MAXIMUM_REPLACED_LENGTH: usize = 64_000_000;

/// Why a text is left as it is that would be larger than that.
const TOO_LARGE: &str = "The text would be larger than 64 MB afterwards.";

/// What takes the place of a match, as a person typed it, and how it is meant (FINDFILES-056, FINDFILES-058).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplacementText {
    /// The new text. An empty one deletes the matches.
    pub text: String,
    /// Whether the text to find is a regular expression: the new text can then name its groups and has escapes.
    pub should_use_expressions: bool,
    /// Whether the new text takes over the capitals of the match.
    pub should_preserve_case: bool,
}

impl ReplacementText {
    /// Returns the new text ready to take the place of matches of `pattern`, whose groups it can name.
    pub fn for_pattern(&self, pattern: &Regex) -> PatternReplacement {
        let parts = if self.should_use_expressions { PartReader::new(&self.text, pattern).read() } else { plain_parts(&self.text) };
        PatternReplacement { parts, should_preserve_case: self.should_preserve_case }
    }
}

/// A new text ready to take the place of the matches of one pattern. It does not change and can be shared by threads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PatternReplacement {
    /// What the new text consists of, in its order.
    parts: Vec<Part>,
    /// Whether the new text takes over the capitals of the match.
    should_preserve_case: bool,
}

impl PatternReplacement {
    /// Returns what takes the place of the match that `found` describes, in a text whose lines end with `line_break`.
    pub fn for_match(&self, found: &Captures<'_>, line_break: &str) -> String {
        let mut text = String::new();
        for part in &self.parts {
            text.push_str(match part {
                Part::Text(typed) => typed,
                Part::LineBreak => line_break,
                Part::Group(index) => found.get(*index).map_or("", |group| group.as_str()),
            });
        }
        if self.should_preserve_case { with_capitals_of(found.get_match().as_str(), text) } else { text }
    }

    /// Returns the edits that put the new text in the place of every match of `pattern` in `text`, or `None` when `is_stopped` was set meanwhile. It reads the
    /// whole text, so it runs off the user interface thread.
    ///
    /// # Errors
    ///
    /// Returns in a sentence that the text would be too large afterwards.
    pub fn edits(&self, text: &str, pattern: &Regex, is_stopped: &AtomicBool) -> Option<Result<Vec<TextEdit>, String>> {
        self.edits_within(text, pattern, None, is_stopped)
    }

    /// Returns the same for the matches that count in a search limited to `parts` of the text, or for every match without them.
    ///
    /// # Errors
    ///
    /// Returns in a sentence that the text would be too large afterwards.
    pub fn edits_within(&self, text: &str, pattern: &Regex, parts: Option<&SearchedParts>, is_stopped: &AtomicBool) -> Option<Result<Vec<TextEdit>, String>> {
        let line_break = line_break_of(text);
        let mut edits: Vec<TextEdit> = Vec::new();
        let (mut inserted_length, mut removed_length) = (0_usize, 0_usize);
        let last_end = parts.map_or(text.len(), |searched| searched.extent().map_or(0, |extent| extent.end.get()));
        for found in pattern.captures_iter(text).take_while(|found| found.get_match().start() <= last_end) {
            if is_stopped.load(Ordering::Relaxed) {
                return None;
            }
            let place = found.get_match().range();
            let range = ByteOffset::new(place.start)..ByteOffset::new(place.end);
            if parts.is_some_and(|searched| !searched.contains(&range)) {
                continue;
            }
            let new_text = self.for_match(&found, line_break);
            inserted_length = inserted_length.saturating_add(new_text.len());
            removed_length = removed_length.saturating_add(place.len());
            if inserted_length > MAXIMUM_REPLACED_LENGTH {
                return Some(Err(TOO_LARGE.to_owned()));
            }
            edits.push(TextEdit::new(range, new_text));
        }
        let length = text.len().saturating_sub(removed_length).saturating_add(inserted_length);
        Some(if !edits.is_empty() && length > MAXIMUM_REPLACED_LENGTH { Err(TOO_LARGE.to_owned()) } else { Ok(edits) })
    }

    /// Returns the edit that puts the new text in the place of the match of `pattern` at `place` in `text`, or `None` when exactly that place is none of the
    /// matches, which are counted from the start of the text, or is empty. It reads the text up to there, so it runs off the user interface thread.
    pub fn edit_at(&self, text: &str, pattern: &Regex, place: &Range<usize>) -> Option<TextEdit> {
        let is_match = !place.is_empty() && pattern.find_iter(text).take_while(|found| found.start() <= place.start).any(|found| found.range() == *place);
        // A place that is no match can be outside of the text, where looking for one is not allowed.
        let found = is_match.then(|| pattern.captures_at(text, place.start))??;
        Some(TextEdit::new(ByteOffset::new(place.start)..ByteOffset::new(place.end), self.for_match(&found, line_break_of(text))))
    }
}

/// A part of a new text.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Part {
    /// Text that stands for itself.
    Text(String),
    /// The line break of the text that is changed.
    LineBreak,
    /// What the group with this index in the pattern matched, the whole match for 0.
    Group(usize),
}

/// Reads the parts of a new text that can name the groups of a regular expression.
struct PartReader<'a> {
    /// The new text.
    text: &'a str,
    /// The characters not read yet.
    characters: Peekable<CharIndices<'a>>,
    /// The pattern whose groups the text can name.
    pattern: &'a Regex,
    /// The index in the pattern of each group by its number in the new text, which begins with 1.
    numbered: Vec<usize>,
    /// The text read since the last part.
    plain: String,
    /// The parts read.
    parts: Vec<Part>,
}

impl<'a> PartReader<'a> {
    /// Returns a reader of `text`, which can name the groups of `pattern`.
    fn new(text: &'a str, pattern: &'a Regex) -> Self {
        // As in .NET the groups without a name have the first numbers, and those with one follow (FINDFILES-058).
        let groups = |is_named: bool| pattern.capture_names().enumerate().skip(1).filter(move |(_, name)| name.is_some() == is_named).map(|(index, _)| index);
        let numbered = groups(false).chain(groups(true)).collect();
        Self { text, characters: text.char_indices().peekable(), pattern, numbered, plain: String::new(), parts: Vec::new() }
    }

    /// Reads the whole text.
    fn read(mut self) -> Vec<Part> {
        while let Some((start, character)) = self.characters.next() {
            match character {
                '$' => self.read_sign(start),
                '\\' => self.read_escape(),
                _ => self.plain.push(character),
            }
        }
        self.end_plain_text();
        self.parts
    }

    /// Reads what follows the dollar sign at `start`. One that stands for nothing stays as it was written.
    fn read_sign(&mut self, start: usize) {
        let rest = self.text.get(start.saturating_add(1)..).unwrap_or_default();
        if rest.starts_with('$') {
            self.characters.next();
            self.plain.push('$');
            return;
        }
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        let (group, length) = if let Some((name, _)) = rest.strip_prefix('{').and_then(|inner| inner.split_once('}')) {
            (self.group_called(name), name.len().saturating_add(2))
        } else {
            (self.group_numbered(rest.get(..digits).unwrap_or_default()), digits)
        };
        let Some(index) = group else {
            self.plain.push('$');
            return;
        };
        self.end_plain_text();
        self.parts.push(Part::Group(index));
        let end = start.saturating_add(1).saturating_add(length);
        while self.characters.next_if(|(at, _)| *at < end).is_some() {}
    }

    /// Reads what follows a backslash. One that begins no escape stays as it was written.
    fn read_escape(&mut self) {
        let meant = match self.characters.peek() {
            Some((_, 'n')) => '\n',
            Some((_, 't')) => '\t',
            Some((_, '\\')) => '\\',
            Some(_) | None => {
                self.plain.push('\\');
                return;
            }
        };
        self.characters.next();
        self.plain.push(meant);
    }

    /// Returns the index of the group that `${name}` stands for, by its number or its name.
    fn group_called(&self, name: &str) -> Option<usize> {
        self.group_numbered(name).or_else(|| self.pattern.capture_names().position(|group| group == Some(name)))
    }

    /// Returns the index of the group with the number that `digits` write.
    fn group_numbered(&self, digits: &str) -> Option<usize> {
        if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        match digits.parse::<usize>().ok()?.checked_sub(1) {
            None => Some(0),
            Some(place) => self.numbered.get(place).copied(),
        }
    }

    /// Makes parts of the plain text read so far.
    fn end_plain_text(&mut self) {
        self.parts.append(&mut plain_parts(&self.plain));
        self.plain.clear();
    }
}

/// Returns the line break that `text` has, or that of the system when it has none.
fn line_break_of(text: &str) -> &'static str {
    LineEnding::detect(text).unwrap_or_else(LineEnding::of_system).as_str()
}

/// Returns the parts of `text`, in which only line breaks mean something: each stands for that of the text that is changed.
fn plain_parts(text: &str) -> Vec<Part> {
    let mut parts = Vec::new();
    for (index, line) in text.replace("\r\n", "\n").split(['\n', '\r']).enumerate() {
        if index > 0 {
            parts.push(Part::LineBreak);
        }
        if !line.is_empty() {
            parts.push(Part::Text(line.to_owned()));
        }
    }
    parts
}

/// Returns `text` with the capitals of `found`: all in capitals when `found` is, and otherwise with a first letter like that of `found`.
fn with_capitals_of(found: &str, text: String) -> String {
    let is_in_capitals = found.chars().any(char::is_uppercase) && !found.chars().any(char::is_lowercase);
    if is_in_capitals {
        return text.to_uppercase();
    }
    let Some(model) = found.chars().find(|character| character.is_alphabetic()) else { return text };
    let Some((start, letter)) = text.char_indices().find(|(_, character)| character.is_alphabetic()) else { return text };
    let changed: String = if model.is_uppercase() {
        letter.to_uppercase().collect()
    } else if model.is_lowercase() {
        letter.to_lowercase().collect()
    } else {
        return text;
    };
    let mut result = text;
    result.replace_range(start..start.saturating_add(letter.len_utf8()), &changed);
    result
}
