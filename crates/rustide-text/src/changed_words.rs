//! Finding the words that changed inside a difference between two texts.

use std::{borrow::Cow, collections::HashMap, ops::Range};

use crate::{
    WhiteSpaceAtEnds,
    shortest_changes::{equal_pairs_from_both_ends, matched_elements},
};

/// The most lines that a side of a difference may have to be compared by word.
const MOST_LINES: usize = 1_000;

/// The most characters that a side of a difference may have to be compared by word.
const MOST_CHARACTERS: usize = 100_000;

/// How many percent of the words of one side, without white space, both must have in common for any to be marked.
const LEAST_COMMON_PERCENT: usize = 55;

/// The characters of which several equal ones in a row are one word, as in an operator or before a comment.
const REPEATED_CHARACTERS: [char; 9] = ['=', '&', '|', '?', '+', '-', '*', '/', ':'];

/// Changed words that touch each other, inside one line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WordMark {
    /// The line, counted from the first one of the difference.
    pub(crate) line: usize,
    /// The bytes of the line.
    pub(crate) range: Range<usize>,
}

/// Returns the marks in `left`, the removed lines of a difference, and in `right`, the added ones, in order. There are none when a side has no line or is very
/// large, when both have too little in common, or when `is_stopped` says meanwhile that they are no longer needed.
pub(crate) fn changed_words(
    left: &[Cow<'_, str>],
    right: &[Cow<'_, str>],
    white_space: WhiteSpaceAtEnds,
    is_stopped: impl Fn() -> bool,
) -> (Vec<WordMark>, Vec<WordMark>) {
    if !can_be_compared(left) || !can_be_compared(right) {
        return (Vec::new(), Vec::new());
    }
    let mut numbers = HashMap::new();
    let (left_words, right_words) = (words_of(left, white_space, &mut numbers), words_of(right, white_space, &mut numbers));
    let numbers_of = |words: &[Word]| words.iter().map(|word| word.number).collect::<Vec<usize>>();
    let pairs = matched_elements(&numbers_of(&left_words), &numbers_of(&right_words), |one, other| equal_pairs_from_both_ends(one, other, &is_stopped));
    let is_counted = |word: &&Word| word.class != WordClass::WhiteSpace;
    let common_count = pairs.iter().filter_map(|(index, _)| left_words.get(*index)).filter(is_counted).count();
    let least_count = left_words.iter().filter(is_counted).count().min(right_words.iter().filter(is_counted).count());
    if common_count == 0 || common_count * 100 < least_count * LEAST_COMMON_PERCENT {
        return (Vec::new(), Vec::new());
    }
    (marks_of(&left_words, pairs.iter().map(|pair| pair.0)), marks_of(&right_words, pairs.iter().map(|pair| pair.1)))
}

/// What a word consists of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WordClass {
    /// Letters, digits and underscores.
    Letters,
    /// White space.
    WhiteSpace,
    /// One character of any other kind, or several equal ones of [`REPEATED_CHARACTERS`].
    Other,
}

impl WordClass {
    /// Returns the class of the words with `character`.
    fn of(character: char) -> Self {
        if character.is_alphanumeric() || character == '_' {
            Self::Letters
        } else if character.is_whitespace() {
            Self::WhiteSpace
        } else {
            Self::Other
        }
    }
}

/// A word in the lines of one side.
#[derive(Debug)]
struct Word {
    /// Its line, counted from the first one of the difference.
    line: usize,
    /// Its bytes in the line.
    range: Range<usize>,
    /// What it consists of.
    class: WordClass,
    /// The same number for equal words of both sides.
    number: usize,
}

/// Returns whether `lines`, one side of a difference, are to be compared by word.
fn can_be_compared(lines: &[Cow<'_, str>]) -> bool {
    (1..=MOST_LINES).contains(&lines.len()) && lines.iter().map(|line| line.chars().count()).sum::<usize>() <= MOST_CHARACTERS
}

/// Returns the words of `lines`. `numbers` holds the numbers given so far.
fn words_of<'text>(lines: &'text [Cow<'_, str>], white_space: WhiteSpaceAtEnds, numbers: &mut HashMap<&'text str, usize>) -> Vec<Word> {
    let mut words = Vec::new();
    for (line, text) in lines.iter().enumerate() {
        let part = white_space.compared_part(text);
        let mut characters = text.get(part.clone()).unwrap_or_default().char_indices().map(|(offset, character)| (part.start + offset, character)).peekable();
        while let Some((start, character)) = characters.next() {
            let mut end = start + character.len_utf8();
            while let Some((_, next)) = characters.next_if(|(_, next)| is_one_word(character, *next)) {
                end += next.len_utf8();
            }
            let next_number = numbers.len();
            let number = *numbers.entry(text.get(start..end).unwrap_or_default()).or_insert(next_number);
            words.push(Word { line, range: start..end, class: WordClass::of(character), number });
        }
    }
    words
}

/// Returns whether `next` belongs to the word that `character` begins, when it follows that or others of the word.
fn is_one_word(character: char, next: char) -> bool {
    match WordClass::of(character) {
        WordClass::Other => character == next && REPEATED_CHARACTERS.contains(&character),
        class @ (WordClass::Letters | WordClass::WhiteSpace) => class == WordClass::of(next),
    }
}

/// Returns the marks for those of `words` whose indexes are not in `matched`, which is in order.
fn marks_of(words: &[Word], matched: impl Iterator<Item = usize>) -> Vec<WordMark> {
    let mut matched = matched.peekable();
    let mut marks: Vec<WordMark> = Vec::new();
    let mut index = 0;
    for words_of_line in words.chunk_by(|one, other| one.line == other.line) {
        let leading = words_of_line.first().filter(|first| first.class == WordClass::WhiteSpace).map(|first| &first.range);
        for word in words_of_line {
            let is_matched = matched.next_if_eq(&index).is_some();
            index += 1;
            if is_matched {
                continue;
            }
            // White space that a line begins with is marked only when nothing else in the line is.
            marks.pop_if(|mark| mark.line == word.line && Some(&mark.range) == leading);
            match marks.last_mut().filter(|mark| mark.line == word.line && mark.range.end == word.range.start) {
                Some(mark) => mark.range.end = word.range.end,
                None => marks.push(WordMark { line: word.line, range: word.range.clone() }),
            }
        }
    }
    marks
}
