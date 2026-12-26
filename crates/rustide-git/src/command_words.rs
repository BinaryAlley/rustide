//! The words of a command that Git hands to a shell (GITBASE-101).

use std::{iter::Peekable, mem, str::Chars};

/// How many commands inside each other are taken apart. What is deeper counts as unknown.
const MOST_LEVELS: usize = 16;

/// A word of a command, as the program gets it that the shell runs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct CommandWord {
    /// Its text without quotes. A `$` stands for what the shell puts in and nobody knows here.
    pub(crate) text: String,
    /// Whether the shell puts in something that nobody knows here, such as the output of a program.
    pub(crate) has_unknown: bool,
}

/// Takes `command` apart into words as a shell does, with quotes, escaped characters and the commands whose output is put in. `home` is the folder of the user,
/// which `~` and `$HOME` stand for. What separates commands separates words too.
pub(crate) fn command_words(command: &str, home: Option<&str>) -> Vec<CommandWord> {
    words_at(command, home, 0)
}

/// Does what [`command_words`] does for a command that lies in `level` others.
fn words_at(command: &str, home: Option<&str>, level: usize) -> Vec<CommandWord> {
    if level > MOST_LEVELS {
        return vec![CommandWord { text: "$/".to_owned(), has_unknown: true }];
    }
    let mut splitter = Splitter { rest: command.chars().peekable(), home, words: Vec::new(), word: None, inner_commands: Vec::new() };
    splitter.split();
    let Splitter { mut words, inner_commands, .. } = splitter;
    for inner in inner_commands {
        words.extend(words_at(&inner, home, level.saturating_add(1)));
    }
    words
}

/// A command that is being taken apart.
struct Splitter<'command> {
    /// What was not read yet.
    rest: Peekable<Chars<'command>>,
    /// The folder of the user, if it is known.
    home: Option<&'command str>,
    /// The words that have ended.
    words: Vec<CommandWord>,
    /// The word that has begun.
    word: Option<CommandWord>,
    /// The commands whose output the shell puts in.
    inner_commands: Vec<String>,
}

impl Splitter<'_> {
    /// Reads the whole command.
    fn split(&mut self) {
        while let Some(character) = self.rest.next() {
            match character {
                ';' | '|' | '&' | '(' | ')' | '<' | '>' => self.end_word(),
                _ if character.is_whitespace() => self.end_word(),
                '\\' => self.read_escaped(),
                '\'' => self.read_plain_quotes(),
                '"' => self.read_quotes(),
                '$' => self.read_substitution(),
                '`' => self.read_old_substitution(),
                '~' if self.word.is_none() => self.read_home(),
                '*' | '?' | '[' | '{' => {
                    let word = self.word.get_or_insert_default();
                    word.has_unknown = true;
                    word.text.push(character);
                }
                _ => self.push(character),
            }
        }
        self.end_word();
    }

    /// Adds `character` to the word.
    fn push(&mut self, character: char) {
        self.word.get_or_insert_default().text.push(character);
    }

    /// Adds something to the word that nobody knows.
    fn push_unknown(&mut self) {
        let word = self.word.get_or_insert_default();
        word.has_unknown = true;
        word.text.push('$');
    }

    /// Adds the folder of the user to the word.
    fn push_home(&mut self) {
        match self.home {
            Some(home) => self.word.get_or_insert_default().text.push_str(home),
            None => self.push_unknown(),
        }
    }

    /// Ends the word, if one has begun.
    fn end_word(&mut self) {
        self.words.extend(self.word.take());
    }

    /// Reads what follows a backslash outside of quotes. A line that ends in one goes on.
    fn read_escaped(&mut self) {
        match self.rest.next() {
            Some('\n') | None => {}
            Some(character) => self.push(character),
        }
    }

    /// Reads to the end of single quotes, in which nothing means anything.
    fn read_plain_quotes(&mut self) {
        let word = self.word.get_or_insert_default();
        word.text.extend(self.rest.by_ref().take_while(|character| *character != '\''));
    }

    /// Reads to the end of double quotes, in which a backslash keeps its meaning only before a few characters.
    fn read_quotes(&mut self) {
        self.word.get_or_insert_default();
        while let Some(character) = self.rest.next() {
            match character {
                '"' => return,
                '\\' => match self.rest.next_if(|next| matches!(next, '"' | '\\' | '$' | '`' | '\n')) {
                    Some('\n') => {}
                    Some(escaped) => self.push(escaped),
                    None => self.push('\\'),
                },
                '$' => self.read_substitution(),
                '`' => self.read_old_substitution(),
                _ => self.push(character),
            }
        }
    }

    /// Reads what follows a tilde at the beginning of a word: the folder of the user, or of somebody else.
    fn read_home(&mut self) {
        if self.rest.peek().is_none_or(|next| *next == '/' || next.is_whitespace()) { self.push_home() } else { self.push_unknown() }
    }

    /// Reads what follows a dollar sign: a command in parentheses, or a variable, of which only `HOME` is known.
    fn read_substitution(&mut self) {
        if self.rest.next_if_eq(&'(').is_some() {
            self.read_inner_command();
            self.push_unknown();
            return;
        }
        let mut name = String::new();
        let mut is_whole = true;
        if self.rest.next_if_eq(&'{').is_some() {
            name.extend(self.rest.by_ref().take_while(|character| *character != '}'));
        } else {
            while let Some(character) = self.rest.next_if(|next| next.is_ascii_alphanumeric() || *next == '_') {
                name.push(character);
            }
            // Such as `$@` and `$?`, or a dollar sign that means nothing.
            is_whole = !name.is_empty();
        }
        if is_whole && name == "HOME" { self.push_home() } else { self.push_unknown() }
    }

    /// Reads the command that began with an opening parenthesis, to the one that closes it.
    fn read_inner_command(&mut self) {
        let mut command = String::new();
        let mut open_count = 0_usize;
        for character in self.rest.by_ref() {
            match character {
                '(' => open_count = open_count.saturating_add(1),
                ')' if open_count == 0 => break,
                ')' => open_count = open_count.saturating_sub(1),
                _ => {}
            }
            command.push(character);
        }
        self.inner_commands.push(command);
    }

    /// Reads the command that began with a backquote, to the next one.
    fn read_old_substitution(&mut self) {
        let mut command = String::new();
        while let Some(character) = self.rest.next() {
            match character {
                '`' => break,
                '\\' => command.extend(self.rest.next()),
                _ => command.push(character),
            }
        }
        self.inner_commands.push(mem::take(&mut command));
        self.push_unknown();
    }
}

#[cfg(test)]
#[path = "../tests/unit/command_words.rs"]
mod tests;
