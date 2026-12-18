//! The [`SearchQuery`] type.

use std::{borrow::Cow, ops::Range};

use rustide_text::ByteOffset;

/// The mark that encloses a phrase.
const QUOTATION_MARK: char = '"';

/// What a search of the solution's tree looks for: the text the user typed, taken apart once so that each name is compared quickly (SESEARCH-035 to
/// SESEARCH-039).
///
/// Two queries are equal when they find the same: white space at the ends of the typed text makes no difference (SESEARCH-031).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchQuery {
    /// The text, without white space at its ends.
    text: String,
    /// The text as names are compared with it: in small letters, unless it has a capital letter.
    compared_text: String,
    /// The words and quoted phrases of the text as names are compared with them; empty when the text is a single word, which says nothing more than the text
    /// itself.
    words: Vec<String>,
    /// Whether letter case has to match, because the text has a capital letter (SESEARCH-037).
    is_case_sensitive: bool,
    /// Whether the text is two or more capital letters and nothing else, so that it also matches the capital letters of a name (SESEARCH-039).
    is_all_capitals: bool,
}

impl SearchQuery {
    /// Takes `text` as the user typed it, or returns `None` when it is empty or only white space, which searches for nothing.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        if text.is_empty() {
            return None;
        }
        let is_case_sensitive = text.chars().any(char::is_uppercase);
        let compared = |part: &str| if is_case_sensitive { part.to_owned() } else { part.chars().flat_map(char::to_lowercase).collect() };
        let mut words = split_words(text);
        words.sort_unstable();
        words.dedup();
        if words == [text] {
            words.clear();
        }
        Some(Self {
            text: text.to_owned(),
            compared_text: compared(text),
            words: words.into_iter().map(compared).collect(),
            is_case_sensitive,
            is_all_capitals: text.chars().nth(1).is_some() && text.chars().all(char::is_uppercase),
        })
    }

    /// Returns the text searched for, without white space at its ends.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Returns the parts of `name` to highlight when it matches, in order, or `None` when it does not match.
    ///
    /// Every occurrence of the whole text is highlighted; of occurrences that overlap, the one further left counts. A name that matches by its words or by its
    /// capital letters has nothing to highlight (SESEARCH-043, SESEARCH-044).
    pub fn find_in(&self, name: &str) -> Option<Vec<Range<ByteOffset>>> {
        let compared_name = ComparedName::new(name, self.is_case_sensitive);
        let occurrences = compared_name.occurrences(&self.compared_text);
        if !occurrences.is_empty() {
            return Some(occurrences);
        }
        let has_every_word = !self.words.is_empty() && self.words.iter().all(|word| compared_name.text.contains(word));
        (has_every_word || self.is_all_capitals && self.matches_capitals(name)).then(Vec::new)
    }

    /// Returns whether the capital letters of `name` contain those of the text in the same order.
    fn matches_capitals(&self, name: &str) -> bool {
        let mut capitals = name.chars().filter(|character| character.is_uppercase());
        self.text.chars().all(|wanted| capitals.any(|capital| capital == wanted))
    }
}

/// A name as a query is compared with it, and the way back from there to the name itself.
struct ComparedName<'name> {
    /// The name, in small letters when letter case does not count.
    text: Cow<'name, str>,
    /// For each character of the name, where it starts in `text` and which part of the name it is; `None` when both texts have the same offsets. Some letters
    /// change their length in bytes with their case.
    characters: Option<Vec<(usize, Range<usize>)>>,
}

impl<'name> ComparedName<'name> {
    /// Prepares `name`, keeping its letter case only when `is_case_sensitive`.
    fn new(name: &'name str, is_case_sensitive: bool) -> Self {
        if is_case_sensitive {
            return Self { text: Cow::Borrowed(name), characters: None };
        }
        if name.is_ascii() {
            return Self { text: Cow::Owned(name.to_ascii_lowercase()), characters: None };
        }
        let mut text = String::with_capacity(name.len());
        let mut characters = Vec::with_capacity(name.len());
        for (start, character) in name.char_indices() {
            characters.push((text.len(), start..start.saturating_add(character.len_utf8())));
            text.extend(character.to_lowercase());
        }
        Self { text: Cow::Owned(text), characters: Some(characters) }
    }

    /// Returns the parts of the name where `wanted` occurs, from the left, without overlaps.
    fn occurrences(&self, wanted: &str) -> Vec<Range<ByteOffset>> {
        let mut occurrences: Vec<Range<ByteOffset>> = Vec::new();
        for (start, found) in self.text.match_indices(wanted) {
            let part = self.part_of_name(start..start.saturating_add(found.len()));
            if occurrences.last().is_none_or(|previous| previous.end.get() <= part.start) {
                occurrences.push(ByteOffset::new(part.start)..ByteOffset::new(part.end));
            }
        }
        occurrences
    }

    /// Returns the whole characters of the name that the bytes `found` of the compared text stand for.
    fn part_of_name(&self, found: Range<usize>) -> Range<usize> {
        let Some(characters) = &self.characters else { return found };
        let character_at = |offset: usize| characters.partition_point(|(start, _)| *start <= offset).checked_sub(1).and_then(|index| characters.get(index));
        let first = character_at(found.start).map_or(0, |(_, part)| part.start);
        let last = character_at(found.end.saturating_sub(1)).map_or(first, |(_, part)| part.end);
        first..last
    }
}

/// Returns the words of `text`, separated by white space. Text between quotation marks is one word without them; a quotation mark inside a word, one without
/// a partner and an empty pair are ordinary characters (SESEARCH-038).
fn split_words(text: &str) -> Vec<&str> {
    let mut words = Vec::new();
    let mut rest = text.trim_start();
    while !rest.is_empty() {
        let phrase = rest.strip_prefix(QUOTATION_MARK).and_then(|quoted| quoted.split_once(QUOTATION_MARK)).filter(|(phrase, _)| !phrase.is_empty());
        let (word, after) = phrase.unwrap_or_else(|| rest.split_once(char::is_whitespace).unwrap_or((rest, "")));
        words.push(word);
        rest = after.trim_start();
    }
    words
}

#[cfg(test)]
#[path = "../tests/unit/search_query.rs"]
mod tests;
