//! The [`NamePattern`] type: the one place that decides which names match what was typed, and how well (GOTOALL-009, GOTOALL-010).

use std::ops::Range;

use crate::small_letters::{begins_with, find, same_letter, small_letters};

/// The fewest letters of a text that is compared with names in which a letter differs. Shorter ones would find too much.
const FEWEST_LETTERS_WITH_MISTAKE: usize = 4;

/// The fewest capitals that stand for a name.
const FEWEST_CAPITALS: usize = 2;

/// How well a name matches, the best first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum MatchQuality {
    /// The name is the text.
    Equal,
    /// It begins with the text.
    Begins,
    /// The text is the first letters of its words.
    Capitals,
    /// It contains the text.
    Contains,
    /// It contains each word of the text.
    Words,
    /// The path of the file contains the text.
    Path,
    /// It is the text but for a wrong letter, or two that are swapped.
    Similar,
}

/// How a name matches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NameMatch {
    /// How well.
    pub(crate) quality: MatchQuality,
    /// The parts of the name, or of the path for [`MatchQuality::Path`], that match, as bytes.
    pub(crate) marks: Vec<Range<usize>>,
}

/// A text to compare many names with. Upper and lower case make no difference.
#[derive(Debug, Clone)]
pub(crate) struct NamePattern {
    /// The text in small letters.
    text: Vec<char>,
    /// Its words, when there are several.
    words: Vec<Vec<char>>,
    /// What is before its last dot, and the text behind it as a pattern of its own.
    member: Option<(Vec<char>, Box<Self>)>,
}

impl NamePattern {
    /// Creates the pattern for `text`, without the white space around it.
    pub(crate) fn new(text: &str) -> Self {
        let trimmed = text.trim();
        let words: Vec<Vec<char>> = trimmed.split_whitespace().map(small_letters).collect();
        let member = trimmed.rsplit_once('.').filter(|(container, _)| !container.is_empty());
        Self {
            text: small_letters(trimmed),
            words: if words.len() > 1 { words } else { Vec::new() },
            member: member.map(|(container, name)| (small_letters(container), Box::new(Self::new(name)))),
        }
    }

    /// Compares the type or member `name`, which is declared in `container`.
    pub(crate) fn match_declaration(&self, name: &str, container: &str) -> Option<NameMatch> {
        if let Some(found) = self.match_name(name) {
            return Some(found);
        }
        let (wanted_container, member) = self.member.as_ref()?;
        let nearest = container.rsplit('.').next().unwrap_or(container);
        if find(nearest, wanted_container).is_none() && find(container, wanted_container).is_none() {
            return None;
        }
        // With nothing behind the dot yet, it is every member.
        if member.text.is_empty() { Some(NameMatch { quality: MatchQuality::Begins, marks: Vec::new() }) } else { member.match_name(name) }
    }

    /// Compares the file `name`, whose path in the solution is `place`.
    pub(crate) fn match_file(&self, name: &str, place: &str) -> Option<NameMatch> {
        let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
        let in_name = self.match_name(name).map(|found| if self.is_whole(stem) { NameMatch { quality: MatchQuality::Equal, ..found } } else { found });
        in_name
            .or_else(|| find(place, &self.text).map(|mark| NameMatch { quality: MatchQuality::Path, marks: vec![mark] }))
            .or_else(|| self.is_similar(stem).then(|| NameMatch { quality: MatchQuality::Similar, marks: Vec::new() }))
    }

    /// Compares `name` alone.
    fn match_name(&self, name: &str) -> Option<NameMatch> {
        let found = |quality, marks| Some(NameMatch { quality, marks });
        if self.text.is_empty() {
            return None;
        }
        if let Some(length) = begins_with(name, &self.text) {
            let quality = if length == name.len() { MatchQuality::Equal } else { MatchQuality::Begins };
            return found(quality, vec![0..length]);
        }
        if let Some(marks) = self.capitals_in(name) {
            return found(MatchQuality::Capitals, marks);
        }
        if let Some(mark) = find(name, &self.text) {
            return found(MatchQuality::Contains, vec![mark]);
        }
        if let Some(marks) = self.words_in(name) {
            return found(MatchQuality::Words, marks);
        }
        if self.is_similar(name) { found(MatchQuality::Similar, Vec::new()) } else { None }
    }

    /// Returns whether `name` is the text.
    fn is_whole(&self, name: &str) -> bool {
        begins_with(name, &self.text) == Some(name.len())
    }

    /// Returns the first letters of words of `name` that follow each other and are the text.
    fn capitals_in(&self, name: &str) -> Option<Vec<Range<usize>>> {
        if self.text.len() < FEWEST_CAPITALS || !self.text.iter().all(|letter| letter.is_alphanumeric()) {
            return None;
        }
        // Most names have fewer words than the text has letters, which this finds out without keeping any.
        if word_starts(name).nth(self.text.len().saturating_sub(1)).is_none() {
            return None;
        }
        let starts: Vec<(usize, char)> = word_starts(name).collect();
        let fits = |window: &&[(usize, char)]| window.iter().zip(&self.text).all(|((_, letter), wanted)| same_letter(*letter, *wanted));
        let window = starts.windows(self.text.len()).find(fits)?;
        Some(joined(window.iter().map(|(start, letter)| *start..start.saturating_add(letter.len_utf8())).collect()))
    }

    /// Returns where each word of the text is in `name`, when there are several and each is there.
    fn words_in(&self, name: &str) -> Option<Vec<Range<usize>>> {
        if self.words.is_empty() {
            return None;
        }
        self.words.iter().map(|word| find(name, word)).collect::<Option<Vec<_>>>().map(joined)
    }

    /// Returns whether `name` is the text but for one wrong letter, or two that are swapped.
    fn is_similar(&self, name: &str) -> bool {
        // A letter takes at most four bytes, so a name of another length is out without looking at it.
        if self.text.len() < FEWEST_LETTERS_WITH_MISTAKE || name.len() < self.text.len() || name.chars().count() != self.text.len() {
            return false;
        }
        let mut wrong = name.chars().zip(&self.text).enumerate().filter(|(_, (letter, wanted))| !same_letter(*letter, **wanted));
        match (wrong.next(), wrong.next(), wrong.next()) {
            (Some(_), None, None) => true,
            (Some((first, (first_letter, first_wanted))), Some((second, (second_letter, second_wanted))), None) => {
                second == first.saturating_add(1) && same_letter(first_letter, *second_wanted) && same_letter(second_letter, *first_wanted)
            }
            (None | Some(_), _, _) => false,
        }
    }
}

/// Returns where the words of `name` begin, each with its first letter: at a capital behind a small letter or before one, at a digit behind a letter, and
/// behind anything that is no letter.
fn word_starts(name: &str) -> impl Iterator<Item = (usize, char)> {
    let mut before = None;
    let mut letters = name.char_indices().peekable();
    std::iter::from_fn(move || {
        loop {
            let (start, letter) = letters.next()?;
            let earlier = before.replace(letter);
            if !letter.is_alphanumeric() {
                continue;
            }
            let follows_none = earlier.is_none_or(|character: char| !character.is_alphanumeric());
            if follows_none || letter.is_uppercase() || (letter.is_ascii_digit() && !earlier.is_some_and(|character| character.is_ascii_digit())) {
                return Some((start, letter));
            }
        }
    })
}

/// Returns `marks` in order, with those that touch or overlap as one.
fn joined(mut marks: Vec<Range<usize>>) -> Vec<Range<usize>> {
    marks.sort_by_key(|mark| (mark.start, mark.end));
    let mut all: Vec<Range<usize>> = Vec::with_capacity(marks.len());
    for mark in marks {
        match all.last_mut() {
            Some(last) if mark.start <= last.end => last.end = last.end.max(mark.end),
            Some(_) | None => all.push(mark),
        }
    }
    all
}

#[cfg(test)]
#[path = "../tests/unit/name_pattern.rs"]
mod tests;
