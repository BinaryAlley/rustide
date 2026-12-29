//! Finding the argument of a call that the caret stands in, from the characters between the brackets alone (PARAMINFO-007, PARAMINFO-012). It runs for each key
//! while the box about the parameters is open, on code that is mostly unfinished, so it needs no syntax tree.

use std::collections::VecDeque;

use rustide_editor::{ArgumentName, ArgumentPlace, ArgumentSign};
use rustide_text::{ByteOffset, TextSnapshot};

/// How many characters of a call are read. Behind them the caret is taken for one outside of the call, so that no key waits for a text without an end.
const MAXIMUM_LENGTH: usize = 100_000;

/// How far is looked ahead for the end of a list of types, for the sign behind a name and for the signs before a quote.
const MAXIMUM_LOOK_AHEAD: usize = 256;

/// How deep strings in the holes of strings are followed.
const MAXIMUM_STRING_DEPTH: usize = 16;

/// Returns which argument `caret` stands in of the call whose bracket opens at `open`, or `None` when the caret is not between its brackets or no bracket opens
/// there.
pub(crate) fn argument_place(snapshot: &TextSnapshot, open: ByteOffset, caret: ByteOffset) -> Option<ArgumentPlace> {
    if caret <= open {
        return None;
    }
    let mut code = CodeAhead { characters: snapshot.chars_after(open), read: VecDeque::new(), offset: open.get(), taken: 0 };
    let closing = closing_of(code.take()?)?;
    let mut arguments = Arguments {
        caret: caret.get(),
        closing,
        nested: Vec::new(),
        names: Vec::new(),
        has_begun: false,
        name: None,
        place: None,
        previous: Previous::Other,
        is_function_ahead: false,
    };
    let is_closed = arguments.read(&mut code)?;
    arguments.finish(is_closed)
}

/// Returns the bracket that closes what `opening` opens, or `None` when it opens nothing.
const fn closing_of(opening: char) -> Option<char> {
    match opening {
        '(' => Some(')'),
        '[' => Some(']'),
        '{' => Some('}'),
        '<' => Some('>'),
        _ => None,
    }
}

/// Returns whether `character` can be part of a name or a number.
fn is_in_word(character: char) -> bool {
    character.is_alphanumeric() || character == '_'
}

/// The characters from a place on, of which no more are read than are looked at.
struct CodeAhead<Characters> {
    /// The characters that were not looked at yet.
    characters: Characters,
    /// Those that were looked at and not taken.
    read: VecDeque<char>,
    /// Where the next character begins.
    offset: usize,
    /// How many characters were taken.
    taken: usize,
}

impl<Characters: Iterator<Item = char>> CodeAhead<Characters> {
    /// Returns the character `distance` characters ahead, or `None` behind the end of the text or of what is read of a call.
    fn peek(&mut self, distance: usize) -> Option<char> {
        while self.read.len() <= distance {
            if self.taken.saturating_add(self.read.len()) >= MAXIMUM_LENGTH {
                return None;
            }
            self.read.push_back(self.characters.next()?);
        }
        self.read.get(distance).copied()
    }

    /// Takes the next character.
    fn take(&mut self) -> Option<char> {
        let next = self.peek(0)?;
        self.read.pop_front();
        self.offset = self.offset.saturating_add(next.len_utf8());
        self.taken = self.taken.saturating_add(1);
        Some(next)
    }

    /// Takes `count` characters, or as many as there are.
    fn take_many(&mut self, count: usize) {
        for _ in 0..count {
            self.take();
        }
    }

    /// Returns how many characters equal to `wanted` stand from `distance` on.
    fn run_of(&mut self, wanted: char, distance: usize) -> usize {
        let mut length = 0_usize;
        while self.peek(distance.saturating_add(length)) == Some(wanted) {
            length = length.saturating_add(1);
        }
        length
    }

    /// Returns how many blanks stand from `distance` on, as far as one looks ahead.
    fn blanks_from(&mut self, distance: usize) -> usize {
        let mut length = 0_usize;
        while length < MAXIMUM_LOOK_AHEAD && self.peek(distance.saturating_add(length)).is_some_and(char::is_whitespace) {
            length = length.saturating_add(1);
        }
        length
    }

    /// Takes what is left of the line, without its end.
    fn skip_line(&mut self) {
        while self.peek(0).is_some_and(|next| next != '\n') {
            self.take();
        }
    }

    /// Takes the comment that begins here, if one does, or the line of an instruction for the compiler, and returns whether one did.
    fn skip_comment(&mut self) -> bool {
        match (self.peek(0), self.peek(1)) {
            (Some('/'), Some('/')) | (Some('#'), _) => self.skip_line(),
            (Some('/'), Some('*')) => {
                self.take_many(2);
                while let Some(next) = self.take() {
                    if next == '*' && self.peek(0) == Some('/') {
                        self.take();
                        break;
                    }
                }
            }
            _ => return false,
        }
        true
    }

    /// Takes the string or the character in quotes that begins here, if one does, and returns whether one did. `depth` says in how many strings this one is.
    fn skip_text(&mut self, depth: usize) -> bool {
        if self.peek(0) == Some('\'') {
            self.take();
            self.skip_plain_text('\'', false, depth);
            return true;
        }
        let (mut prefix, mut dollars, mut is_verbatim) = (0_usize, 0_usize, false);
        while prefix < MAXIMUM_LOOK_AHEAD {
            match self.peek(prefix) {
                Some('$') => dollars = dollars.saturating_add(1),
                Some('@') => is_verbatim = true,
                _ => break,
            }
            prefix = prefix.saturating_add(1);
        }
        let quotes = self.run_of('"', prefix);
        if quotes == 0 {
            return false;
        }
        if is_verbatim {
            self.take_many(prefix.saturating_add(1));
            self.skip_verbatim_text(dollars > 0, depth);
        } else if quotes >= 3 {
            self.take_many(prefix.saturating_add(quotes));
            self.skip_raw_text(quotes, dollars, depth);
        } else if quotes == 2 {
            self.take_many(prefix.saturating_add(quotes));
        } else {
            self.take_many(prefix.saturating_add(quotes));
            self.skip_plain_text('"', dollars > 0, depth);
        }
        true
    }

    /// Takes what is left of a text up to `quote`, or up to the end of the line where the quote is missing. `has_holes` says whether braces hold code.
    fn skip_plain_text(&mut self, quote: char, has_holes: bool, depth: usize) {
        while let Some(next) = self.peek(0).filter(|next| *next != '\n') {
            self.take();
            if next == '\\' {
                self.take();
            } else if next == quote {
                return;
            } else if has_holes && next == '{' {
                self.skip_hole(depth);
            }
        }
    }

    /// Takes what is left of a text behind `@"`, in which a quote is written twice. `has_holes` says whether braces hold code.
    fn skip_verbatim_text(&mut self, has_holes: bool, depth: usize) {
        while let Some(next) = self.take() {
            if next == '"' {
                if self.peek(0) != Some('"') {
                    return;
                }
                self.take();
            } else if has_holes && next == '{' {
                self.skip_hole(depth);
            }
        }
    }

    /// Takes what is left of a text that begins with `quotes` quotes and ends with as many. As many braces as it has `dollars` hold code.
    fn skip_raw_text(&mut self, quotes: usize, dollars: usize, depth: usize) {
        while let Some(next) = self.peek(0) {
            let run = match next {
                '"' | '{' => self.run_of(next, 0),
                _ => 1,
            };
            self.take_many(run);
            if next == '"' && run >= quotes {
                return;
            }
            if next == '{' && dollars > 0 && run >= dollars {
                // The first of the braces that end the hole ends it here, and the others are text.
                self.skip_hole_body(depth);
            }
        }
    }

    /// Takes the code of a hole behind its brace with its end, or the second of two braces, which stand for one in the text.
    fn skip_hole(&mut self, depth: usize) {
        if self.peek(0) == Some('{') {
            self.take();
        } else {
            self.skip_hole_body(depth);
        }
    }

    /// Takes the code of a hole with the brace that ends it.
    fn skip_hole_body(&mut self, depth: usize) {
        let mut brackets = 0_usize;
        loop {
            if depth < MAXIMUM_STRING_DEPTH && self.skip_text(depth.saturating_add(1)) {
                continue;
            }
            match self.take() {
                Some('}') if brackets == 0 => return,
                Some('(' | '[' | '{') => brackets = brackets.saturating_add(1),
                Some(')' | ']' | '}') => brackets = brackets.saturating_sub(1),
                Some(_) => {}
                None => return,
            }
        }
    }

    /// Returns whether the `<` here opens a list of types and is not the sign for "less than", by what stands in it and behind it, as the language tells the
    /// two apart.
    fn is_list_of_types(&mut self) -> bool {
        let (mut lists, mut tuples) = (0_usize, 0_usize);
        for distance in 0..MAXIMUM_LOOK_AHEAD {
            match self.peek(distance) {
                Some('<') => lists = lists.saturating_add(1),
                Some('>') if lists <= 1 => {
                    let behind = distance.saturating_add(1);
                    let behind = behind.saturating_add(self.blanks_from(behind));
                    return tuples == 0 && self.ends_list_of_types(behind);
                }
                Some('>') => lists = lists.saturating_sub(1),
                Some('(') => tuples = tuples.saturating_add(1),
                Some(')') if tuples > 0 => tuples = tuples.saturating_sub(1),
                Some(',' | '.' | '?' | '[' | ']' | ':' | '*' | '@') => {}
                Some(other) if is_in_word(other) || other.is_whitespace() => {}
                _ => return false,
            }
        }
        false
    }

    /// Returns whether what stands `distance` characters ahead can follow a list of types.
    fn ends_list_of_types(&mut self, distance: usize) -> bool {
        match self.peek(distance) {
            None | Some('(' | ')' | '[' | ']' | '{' | '}' | ':' | ';' | ',' | '.' | '?' | '|' | '^' | '&') => true,
            Some('=' | '!') => self.peek(distance.saturating_add(1)) == Some('='),
            Some(_) => false,
        }
    }
}

/// The kind of what was read last.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Previous {
    /// A name, a number or a keyword.
    Word,
    /// `=>`, behind which a brace opens the body of a function.
    Arrow,
    /// Anything else.
    Other,
}

/// A bracket that is open between those of the call.
struct Nested {
    /// What closes it.
    closing: char,
    /// Whether it holds statements.
    is_block: bool,
}

/// The arguments of a call while they are read.
struct Arguments {
    /// The caret.
    caret: usize,
    /// What closes the call.
    closing: char,
    /// The brackets that are open.
    nested: Vec<Nested>,
    /// The arguments that a comma has ended, each with its name.
    names: Vec<Option<ArgumentName>>,
    /// Whether something was read of the argument that is being read.
    has_begun: bool,
    /// The name of that argument, if it has one.
    name: Option<ArgumentName>,
    /// The index of the argument with the caret, and whether something stands before the caret in it, once the caret was reached.
    place: Option<(usize, bool)>,
    /// What was read last.
    previous: Previous,
    /// Whether the word `delegate` was read, whose parameters come before its brace.
    is_function_ahead: bool,
}

impl Arguments {
    /// Reads the arguments up to the end of the call, and returns whether its bracket is closed, or `None` when the caret is in statements in it.
    fn read<Characters: Iterator<Item = char>>(&mut self, code: &mut CodeAhead<Characters>) -> Option<bool> {
        loop {
            if self.place.is_none() && code.offset >= self.caret {
                if self.nested.iter().any(|nested| nested.is_block) {
                    return None;
                }
                self.place = Some((self.names.len(), self.has_begun));
            }
            let Some(next) = code.peek(0) else { return Some(false) };
            if next.is_whitespace() {
                code.take();
            } else if code.skip_comment() {
            } else if code.skip_text(0) {
                self.note(Previous::Other);
            } else if is_in_word(next) || next == '@' {
                self.read_word(code);
            } else if next == ',' && self.nested.is_empty() {
                code.take();
                self.names.push(self.name.take());
                (self.previous, self.is_function_ahead, self.has_begun) = (Previous::Other, false, false);
            } else if next == '=' && code.peek(1) == Some('>') {
                code.take_many(2);
                self.note(Previous::Arrow);
            } else if next == ';' && !self.nested.iter().any(|nested| nested.is_block) {
                // The statement has ended before the call.
                return Some(false);
            } else if matches!(next, ')' | ']' | '}') || next == '>' && self.awaits_end_of_types() {
                if let Some(is_closed) = self.close(next) {
                    return Some(is_closed);
                }
                code.take();
                self.note(Previous::Other);
            } else {
                self.read_sign(next, code);
            }
        }
    }

    /// Notes that something of the argument was read, and of what kind it was.
    fn note(&mut self, previous: Previous) {
        self.has_begun = true;
        self.previous = previous;
    }

    /// Reads the word here, which is the name of the argument when it is the first of it and a sign for that stands behind it.
    fn read_word<Characters: Iterator<Item = char>>(&mut self, code: &mut CodeAhead<Characters>) {
        let mut word = String::new();
        if code.peek(0) == Some('@') {
            code.take();
        }
        while let Some(next) = code.peek(0).filter(|next| is_in_word(*next)) {
            word.push(next);
            code.take();
        }
        self.is_function_ahead |= word == "delegate";
        if !self.has_begun && self.nested.is_empty() && word.chars().next().is_some_and(|first| !first.is_numeric()) {
            let distance = code.blanks_from(0);
            let sign = match (code.peek(distance), code.peek(distance.saturating_add(1))) {
                (Some(':'), behind) if behind != Some(':') => Some(ArgumentSign::Colon),
                (Some('='), behind) if !matches!(behind, Some('=' | '>')) => Some(ArgumentSign::Equals),
                _ => None,
            };
            self.name = sign.map(|sign| ArgumentName { text: word, sign });
        }
        self.note(Previous::Word);
    }

    /// Reads the sign `next`, which can open a bracket.
    fn read_sign<Characters: Iterator<Item = char>>(&mut self, next: char, code: &mut CodeAhead<Characters>) {
        let opens = next != '<' || self.previous == Previous::Word && (self.closing == '>' || code.is_list_of_types());
        code.take();
        if let Some(closing) = closing_of(next).filter(|_| opens) {
            let is_block = next == '{' && (self.previous == Previous::Arrow || self.is_function_ahead);
            if next == '{' {
                self.is_function_ahead = false;
            }
            self.nested.push(Nested { closing, is_block });
        }
        self.note(Previous::Other);
    }

    /// Returns whether a `>` ends a list of types here.
    fn awaits_end_of_types(&self) -> bool {
        self.nested.last().map_or(self.closing, |nested| nested.closing) == '>'
    }

    /// Closes the innermost bracket that `closing` closes, with those in it that were left open. Where there is none, the call ends, and this returns whether
    /// `closing` is its own bracket.
    fn close(&mut self, closing: char) -> Option<bool> {
        match self.nested.iter().rposition(|nested| nested.closing == closing) {
            Some(index) => {
                self.nested.truncate(index);
                None
            }
            None => Some(closing == self.closing),
        }
    }

    /// Returns the place of the caret once the call has ended, or `None` when the caret is behind its end. `is_closed` says whether its bracket was closed.
    fn finish(self, is_closed: bool) -> Option<ArgumentPlace> {
        let (index, has_text) = self.place?;
        let mut names = self.names;
        if self.has_begun || !names.is_empty() {
            names.push(self.name);
        }
        if !is_closed {
            // What follows an open bracket is other code, not more arguments.
            names.truncate(if has_text || index > 0 { index.saturating_add(1) } else { 0 });
        }
        Some(ArgumentPlace { index, names })
    }
}

#[cfg(test)]
#[path = "../tests/unit/csharp_arguments.rs"]
mod tests;
