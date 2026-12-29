//! The [`SectionPattern`] type.

use std::mem;

/// How many characters a pattern may have (CONVENTION-070).
const LONGEST_PATTERN: usize = 1_024;

/// How many digits a number in a path may have to be compared with a range. More do not fit in the numbers that are compared.
const MOST_DIGITS: usize = 18;

/// The pattern above a section of a convention file, which says for which files the section counts (CONVENTION-020, CONVENTION-021).
///
/// It is kept as a list of steps, and matching keeps note of which step was tried at which place of the path. So the work is at most their number times the
/// length of the path, whatever the pattern is (CONVENTION-071).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SectionPattern {
    /// The steps, one after another. The path matches when it ends after the last one.
    steps: Vec<Step>,
}

/// One step of a [`SectionPattern`].
#[derive(Debug, Clone, PartialEq, Eq)]
enum Step {
    /// This character.
    Character(char),
    /// One character except `/`.
    AnyCharacter,
    /// Any characters except `/`, also none.
    AnyInFolder,
    /// Any characters, also none.
    Anything,
    /// One character except `/` that is one of these, or none of them when `is_negated`.
    OneOf {
        /// The characters.
        characters: Vec<char>,
        /// Whether it is every other character that matches.
        is_negated: bool,
    },
    /// A whole number in this range, both ends included.
    Number(i64, i64),
    /// Goes on at one of these steps.
    Either(Vec<usize>),
}

/// What a brace or a comma of a pattern does. One without a role stands for itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BraceRole {
    /// Begins a list of patterns.
    Opens,
    /// Stands between two of them.
    Separates,
    /// Ends the list.
    Closes,
    /// Begins the range between two numbers, which ends with the brace at the position.
    Range(i64, i64, usize),
}

/// A list of patterns in braces of which the end has not been reached.
#[derive(Debug)]
struct OpenList {
    /// The step that goes to one of the patterns.
    choice: usize,
    /// Where the patterns begin.
    starts: Vec<usize>,
    /// The steps at the ends of the patterns, which go on behind the list.
    ends: Vec<usize>,
}

impl SectionPattern {
    /// Reads the pattern `name`, which stands between the outer brackets, or returns `None` when it is too long.
    pub(crate) fn new(name: &str) -> Option<Self> {
        if name.chars().nth(LONGEST_PATTERN).is_some() {
            return None;
        }
        let written: Vec<char> = name.chars().collect();
        // Paths are matched with a `/` in front, so that a pattern for every depth is only a longer one.
        let front = if !names_folder(&written) {
            "/**/"
        } else if written.first() == Some(&'/') {
            ""
        } else {
            "/"
        };
        let characters: Vec<char> = front.chars().chain(written).collect();
        Some(Self { steps: steps_of(&characters) })
    }

    /// Returns whether the file at `path` matches, which begins with `/` and goes on from the folder of the convention file, with `/` between the names.
    /// The work is taken from `work_left`; `None` says that this is not enough.
    pub(crate) fn matches(&self, path: &[char], work_left: &mut usize) -> Option<bool> {
        let row = path.len().saturating_add(1);
        let words = self.steps.len().saturating_mul(row).div_ceil(64);
        *work_left = work_left.checked_sub(words)?;
        let mut tried = vec![0_u64; words];
        let mut waiting = vec![(0_usize, 0_usize)];
        while let Some((index, position)) = waiting.pop() {
            *work_left = work_left.checked_sub(1)?;
            let Some(step) = self.steps.get(index) else {
                if position == path.len() {
                    return Some(true);
                }
                continue;
            };
            let place = index.saturating_mul(row).saturating_add(position);
            let bit = 1_u64 << (place % 64);
            let Some(word) = tried.get_mut(place / 64) else { continue };
            if mem::replace(word, *word | bit) & bit != 0 {
                continue;
            }
            let next = index.saturating_add(1);
            let after = position.saturating_add(1);
            let character = path.get(position).copied();
            let in_folder = character.filter(|found| *found != '/');
            match step {
                Step::Character(wanted) => waiting.extend((character == Some(*wanted)).then_some((next, after))),
                Step::AnyCharacter => waiting.extend(in_folder.map(|_| (next, after))),
                Step::OneOf { characters, is_negated } => {
                    *work_left = work_left.checked_sub(characters.len())?;
                    waiting.extend(in_folder.filter(|found| characters.contains(found) != *is_negated).map(|_| (next, after)));
                }
                Step::AnyInFolder => {
                    waiting.push((next, position));
                    waiting.extend(in_folder.map(|_| (index, after)));
                }
                Step::Anything => {
                    waiting.push((next, position));
                    waiting.extend(character.map(|_| (index, after)));
                }
                Step::Number(least, most) => {
                    let found = number_at(path, position).filter(|(number, _)| (least..=most).contains(&number));
                    waiting.extend(found.map(|(_, end)| (next, end)));
                }
                Step::Either(targets) => {
                    *work_left = work_left.checked_sub(targets.len())?;
                    waiting.extend(targets.iter().map(|target| (*target, position)));
                }
            }
        }
        Some(false)
    }
}

/// Returns the steps of the pattern `characters`.
fn steps_of(characters: &[char]) -> Vec<Step> {
    let roles = brace_roles(characters);
    let mut steps = Vec::with_capacity(characters.len());
    let mut lists: Vec<OpenList> = Vec::new();
    let mut position = 0;
    while let Some(character) = characters.get(position).copied() {
        let mut next = position.saturating_add(1);
        match (character, roles.get(position).copied().flatten()) {
            (_, Some(BraceRole::Opens)) => {
                let choice = steps.len();
                steps.push(Step::Either(Vec::new()));
                lists.push(OpenList { choice, starts: vec![steps.len()], ends: Vec::new() });
            }
            (_, Some(BraceRole::Separates)) => {
                if let Some(list) = lists.last_mut() {
                    list.ends.push(steps.len());
                    steps.push(Step::Either(Vec::new()));
                    list.starts.push(steps.len());
                }
            }
            (_, Some(BraceRole::Closes)) => close_list(lists.pop(), &mut steps),
            (_, Some(BraceRole::Range(least, most, end))) => {
                steps.push(Step::Number(least, most));
                next = end.saturating_add(1);
            }
            ('\\', None) => {
                steps.push(Step::Character(characters.get(next).copied().unwrap_or(character)));
                next = next.saturating_add(1);
            }
            ('?', None) => steps.push(Step::AnyCharacter),
            ('*', None) => {
                let stars = run_of_stars(characters, position);
                steps.push(if stars > 1 { Step::Anything } else { Step::AnyInFolder });
                next = position.saturating_add(stars);
            }
            ('/', None) => {
                steps.push(Step::Character('/'));
                let folders = any_folders_after(characters, next);
                if folders > next {
                    // Nothing, or any folders and the `/` behind them.
                    let first = steps.len().saturating_add(1);
                    steps.extend([Step::Either(vec![first, first.saturating_add(2)]), Step::Anything, Step::Character('/')]);
                    next = folders;
                }
            }
            ('[', None) => match set_end(characters, position) {
                Some(end) => {
                    let inside = characters.get(next..end).unwrap_or_default();
                    let negated = inside.strip_prefix(&['!']).filter(|rest| !rest.is_empty());
                    steps.push(Step::OneOf { characters: negated.unwrap_or(inside).to_vec(), is_negated: negated.is_some() });
                    next = end.saturating_add(1);
                }
                None => steps.push(Step::Character(character)),
            },
            (_, None) => steps.push(Step::Character(character)),
        }
        position = next;
    }
    steps
}

/// Lets the steps of `list`, whose end was reached, go to its patterns and from their ends on.
fn close_list(list: Option<OpenList>, steps: &mut [Step]) {
    let Some(OpenList { choice, starts, ends }) = list else { return };
    let behind = steps.len();
    if let Some(step) = steps.get_mut(choice) {
        *step = Step::Either(starts);
    }
    for end in ends {
        if let Some(step) = steps.get_mut(end) {
            *step = Step::Either(vec![behind]);
        }
    }
}

/// Returns what the braces and commas of `characters` do, each at its position.
fn brace_roles(characters: &[char]) -> Vec<Option<BraceRole>> {
    let mut roles = vec![None; characters.len()];
    let mut set_role = |position: usize, role: BraceRole| {
        if let Some(place) = roles.get_mut(position) {
            *place = Some(role);
        }
    };
    let mut open: Vec<(usize, Vec<usize>)> = Vec::new();
    let mut position = 0;
    while let Some(character) = characters.get(position) {
        match character {
            '\\' => position = position.saturating_add(1),
            '[' => position = set_end(characters, position).unwrap_or(position),
            '{' => open.push((position, Vec::new())),
            ',' => {
                if let Some((_, commas)) = open.last_mut() {
                    commas.push(position);
                }
            }
            '}' => {
                if let Some((start, commas)) = open.pop() {
                    if !commas.is_empty() {
                        set_role(start, BraceRole::Opens);
                        set_role(position, BraceRole::Closes);
                        for comma in commas {
                            set_role(comma, BraceRole::Separates);
                        }
                    } else if let Some((least, most)) = range_of(characters.get(start.saturating_add(1)..position).unwrap_or_default()) {
                        set_role(start, BraceRole::Range(least, most, position));
                    }
                }
            }
            _ => {}
        }
        position = position.saturating_add(1);
    }
    roles
}

/// Returns the range that `inside` is, such as `3..12`, whichever of its ends is written first.
fn range_of(inside: &[char]) -> Option<(i64, i64)> {
    let text: String = inside.iter().collect();
    let (first, last) = text.split_once("..")?;
    let (one, other) = (whole_number(first)?, whole_number(last)?);
    Some((one.min(other), one.max(other)))
}

/// Returns the whole number that `text` is, or the nearest one that there is when it is too large.
fn whole_number(text: &str) -> Option<i64> {
    let digits = text.strip_prefix(['-', '+']).unwrap_or(text);
    if digits.is_empty() || !digits.bytes().all(|digit| digit.is_ascii_digit()) {
        return None;
    }
    let too_large = if text.starts_with('-') { i64::MIN } else { i64::MAX };
    Some(text.parse().unwrap_or(too_large))
}

/// Returns the whole number that stands at `position` of `path`, with its end. One with a zero in front is none.
fn number_at(path: &[char], position: usize) -> Option<(i64, usize)> {
    let rest = path.get(position..)?;
    let sign = usize::from(rest.first() == Some(&'-'));
    let digits: String = rest.iter().skip(sign).take_while(|character| character.is_ascii_digit()).take(MOST_DIGITS.saturating_add(1)).collect();
    if digits.len() > MOST_DIGITS || (digits.starts_with('0') && (digits.len() > 1 || sign == 1)) {
        return None;
    }
    let size: i64 = digits.parse().ok()?;
    Some((if sign == 1 { size.saturating_neg() } else { size }, position.saturating_add(sign).saturating_add(digits.len())))
}

/// Returns where the set of characters ends that begins at `position`, or `None` when the bracket there stands for itself.
fn set_end(characters: &[char], position: usize) -> Option<usize> {
    let first = position.saturating_add(1);
    let length = characters.get(first..)?.iter().position(|character| *character == ']' || *character == '/')?;
    let end = first.saturating_add(length);
    (length > 0 && characters.get(end) == Some(&']')).then_some(end)
}

/// Returns whether the pattern `characters` has a `/` outside of sets, so that it is meant from the folder of its file.
fn names_folder(characters: &[char]) -> bool {
    let mut position = 0;
    while let Some(character) = characters.get(position) {
        match character {
            '/' => return true,
            '[' => position = set_end(characters, position).unwrap_or(position),
            _ => {}
        }
        position = position.saturating_add(1);
    }
    false
}

/// Returns how many `*` stand at `position` in a row.
fn run_of_stars(characters: &[char], position: usize) -> usize {
    characters.iter().skip(position).take_while(|character| **character == '*').count()
}

/// Returns the position behind every `**/` that stands at `position`, one after another.
fn any_folders_after(characters: &[char], position: usize) -> usize {
    let mut end = position;
    while characters.get(end..).is_some_and(|rest| rest.starts_with(&['*', '*', '/'])) {
        end = end.saturating_add(3);
    }
    end
}

#[cfg(test)]
#[path = "../tests/unit/section_pattern.rs"]
mod tests;
