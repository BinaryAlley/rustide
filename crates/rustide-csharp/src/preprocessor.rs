//! C#'s conditional compilation, as far as the text of one file decides it: which lines are directives, which code
//! the directives leave out, and how directive lines are classified (SYNTAX-040, SYNTAX-041).

use std::{collections::HashSet, ops::Range};

use rustide_syntax::{Classification, ClassifiedSpan, Preprocessed};
use rustide_text::{ByteOffset, LineIndex, TextSnapshot};

/// The directive names after which keyword arguments follow: `#nullable enable`, `#pragma warning disable`.
const KEYWORD_ARGUMENTS: [(&str, &[&str]); 2] =
    [("nullable", &["enable", "disable", "restore", "warnings", "annotations"]), ("pragma", &["warning", "disable", "restore", "checksum"])];

/// Splits `snapshot` into the code the C# grammar parses and the directive lines and left-out code, classified here.
///
/// Symbols are those the file itself defines with `#define` and removes with `#undef`; symbols a project defines are
/// not known from the text, so code under them counts as left out until the language host says otherwise.
pub(crate) fn preprocess(snapshot: &TextSnapshot) -> Preprocessed {
    let mut state = ConditionState::default();
    let mut preprocessed = Preprocessed::default();
    let mut parsed_start = ByteOffset::default();
    let mut has_exclusions = false;
    for line in (0..snapshot.line_count()).map(LineIndex::new) {
        let (Some(start), Some(end)) = (snapshot.line_start(line), snapshot.line_end(line)) else { continue };
        let next_start = snapshot.line_start(LineIndex::new(line.get().saturating_add(1))).unwrap_or_else(|| snapshot.length());
        let text = snapshot.line_text(line).unwrap_or_default();
        let trimmed = text.trim_start();
        let is_directive = trimmed.starts_with('#');
        let was_active = state.is_active();
        if is_directive {
            let indent = text.len().saturating_sub(trimmed.len());
            let directive = Directive::parse(trimmed);
            state.apply(&directive);
            let is_shown_as_directive = was_active || state.is_active() || directive.is_conditional();
            preprocessed.shape.push(format!("{}{}", u8::from(state.is_active()), trimmed.trim_end()));
            if is_shown_as_directive {
                classify_directive(&mut preprocessed.spans, start.get().saturating_add(indent), trimmed, &directive);
            } else {
                preprocessed.spans.push(inactive(start..end));
            }
        } else if !was_active {
            preprocessed.spans.extend((start < end).then(|| inactive(start..end)));
        }
        if is_directive || !was_active {
            has_exclusions = true;
            if parsed_start < start {
                preprocessed.parsed.push(parsed_start..start);
            }
            parsed_start = next_start;
        }
    }
    if has_exclusions {
        if parsed_start < snapshot.length() {
            preprocessed.parsed.push(parsed_start..snapshot.length());
        }
        if preprocessed.parsed.is_empty() {
            preprocessed.parsed.push(snapshot.length()..snapshot.length());
        }
    }
    preprocessed
}

/// Returns an inactive span over `range`.
const fn inactive(range: Range<ByteOffset>) -> ClassifiedSpan {
    ClassifiedSpan { range, classification: Classification::INACTIVE }
}

/// Adds the spans of the directive `text`, which starts at byte `start` of the document, to `spans`: the `#`, its name
/// and its keyword arguments as preprocessor keywords, the rest of the line as preprocessor text.
fn classify_directive(spans: &mut Vec<ClassifiedSpan>, start: usize, text: &str, directive: &Directive<'_>) {
    let mut keyword_end = directive.name_end;
    if let Some((_, arguments)) = KEYWORD_ARGUMENTS.iter().find(|(name, _)| *name == directive.name) {
        let mut position = keyword_end;
        loop {
            let rest = text.get(position..).unwrap_or_default();
            let word_start = position.saturating_add(rest.len().saturating_sub(rest.trim_start().len()));
            let word: String = text.get(word_start..).unwrap_or_default().chars().take_while(char::is_ascii_alphabetic).collect();
            if word.is_empty() || !arguments.contains(&word.as_str()) {
                break;
            }
            position = word_start.saturating_add(word.len());
            keyword_end = position;
        }
    }
    let span = |range: Range<usize>, classification| ClassifiedSpan {
        range: ByteOffset::new(start.saturating_add(range.start))..ByteOffset::new(start.saturating_add(range.end)),
        classification,
    };
    spans.push(span(0..keyword_end, Classification::PREPROCESSOR_KEYWORD));
    let rest = text.get(keyword_end..).unwrap_or_default();
    let text_start = keyword_end.saturating_add(rest.len().saturating_sub(rest.trim_start().len()));
    let text_end = text.trim_end().len();
    if text_start < text_end {
        spans.push(span(text_start..text_end, Classification::PREPROCESSOR_TEXT));
    }
}

/// A directive line, split into its name and the rest.
#[derive(Debug)]
struct Directive<'text> {
    /// The directive's name, such as `if` or `define`.
    name: &'text str,
    /// Where the name ends, in bytes from the `#`.
    name_end: usize,
    /// What follows the name, trimmed.
    argument: &'text str,
}

impl<'text> Directive<'text> {
    /// Splits `text`, a line starting with `#`, into a directive.
    fn parse(text: &'text str) -> Self {
        let after_hash = text.get(1..).unwrap_or_default();
        let spaces = after_hash.len().saturating_sub(after_hash.trim_start().len());
        let name_start = spaces.saturating_add(1);
        let name_length = text.get(name_start..).unwrap_or_default().chars().take_while(char::is_ascii_alphabetic).count();
        let name_end = name_start.saturating_add(name_length);
        let name = text.get(name_start..name_end).unwrap_or_default();
        let argument = text.get(name_end..).unwrap_or_default();
        let argument = argument.split_once("//").map_or(argument, |(before, _)| before).trim();
        Self { name, name_end, argument }
    }

    /// Returns whether the directive opens, continues or closes a conditional block.
    fn is_conditional(&self) -> bool {
        matches!(self.name, "if" | "elif" | "else" | "endif")
    }
}

/// The open conditional blocks and the defined symbols at a point in the file.
#[derive(Debug, Default)]
struct ConditionState {
    /// The symbols defined so far.
    symbols: HashSet<String>,
    /// The open `#if` blocks, innermost last.
    blocks: Vec<ConditionBlock>,
}

impl ConditionState {
    /// Returns whether code at this point is compiled.
    fn is_active(&self) -> bool {
        self.blocks.last().is_none_or(|block| block.is_active)
    }

    /// Takes `directive` into account.
    fn apply(&mut self, directive: &Directive<'_>) {
        let is_active = self.is_active();
        match directive.name {
            "define" if is_active => {
                self.symbols.insert(directive.argument.to_owned());
            }
            "undef" if is_active => {
                self.symbols.remove(directive.argument);
            }
            "if" => {
                let is_taken = is_active && evaluate(directive.argument, &self.symbols);
                self.blocks.push(ConditionBlock { is_parent_active: is_active, is_taken, is_active: is_taken });
            }
            "elif" => {
                let symbols = &self.symbols;
                if let Some(block) = self.blocks.last_mut() {
                    block.is_active = block.is_parent_active && !block.is_taken && evaluate(directive.argument, symbols);
                    block.is_taken |= block.is_active;
                }
            }
            "else" => {
                if let Some(block) = self.blocks.last_mut() {
                    block.is_active = block.is_parent_active && !block.is_taken;
                    block.is_taken = true;
                }
            }
            "endif" => {
                self.blocks.pop();
            }
            _ => {}
        }
    }
}

/// An open `#if` block.
#[derive(Debug, Clone, Copy)]
struct ConditionBlock {
    /// Whether the code around the block is compiled.
    is_parent_active: bool,
    /// Whether one of the block's branches has been compiled.
    is_taken: bool,
    /// Whether the current branch is compiled.
    is_active: bool,
}

/// Returns the value of the condition `expression` with `symbols` defined: symbols, `true`, `false`, `!`, `&&`, `||`,
/// `==`, `!=` and parentheses. A condition it cannot read is false.
fn evaluate(expression: &str, symbols: &HashSet<String>) -> bool {
    let tokens = tokenize(expression);
    let mut parser = ConditionParser { tokens: &tokens, position: 0, symbols };
    parser.or().unwrap_or(false)
}

/// Splits a condition into tokens: names and operators.
fn tokenize(expression: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut characters = expression.chars().peekable();
    while let Some(character) = characters.next() {
        if character.is_whitespace() {
            continue;
        }
        if character.is_alphanumeric() || character == '_' {
            let mut name = String::from(character);
            while let Some(next) = characters.next_if(|next| next.is_alphanumeric() || *next == '_') {
                name.push(next);
            }
            tokens.push(name);
        } else if let Some(second) = characters.next_if(|next| matches!((character, *next), ('&', '&') | ('|', '|') | ('=' | '!', '='))) {
            tokens.push([character, second].iter().collect());
        } else {
            tokens.push(character.to_string());
        }
    }
    tokens
}

/// Reads a condition's tokens by precedence: `||`, then `&&`, then `==` and `!=`, then `!` and parentheses.
struct ConditionParser<'tokens> {
    /// The tokens.
    tokens: &'tokens [String],
    /// The next token to read.
    position: usize,
    /// The defined symbols.
    symbols: &'tokens HashSet<String>,
}

impl ConditionParser<'_> {
    /// Reads alternatives joined by `||`.
    fn or(&mut self) -> Option<bool> {
        let mut value = self.and()?;
        while self.take("||") {
            value |= self.and()?;
        }
        Some(value)
    }

    /// Reads terms joined by `&&`.
    fn and(&mut self) -> Option<bool> {
        let mut value = self.equality()?;
        while self.take("&&") {
            value &= self.equality()?;
        }
        Some(value)
    }

    /// Reads terms compared with `==` or `!=`.
    fn equality(&mut self) -> Option<bool> {
        let mut value = self.unary()?;
        loop {
            if self.take("==") {
                value = value == self.unary()?;
            } else if self.take("!=") {
                value = value != self.unary()?;
            } else {
                return Some(value);
            }
        }
    }

    /// Reads a negation, a parenthesized condition or a symbol.
    fn unary(&mut self) -> Option<bool> {
        if self.take("!") {
            return self.unary().map(|value| !value);
        }
        if self.take("(") {
            let value = self.or()?;
            return self.take(")").then_some(value);
        }
        let token = self.tokens.get(self.position)?;
        self.position = self.position.saturating_add(1);
        match token.as_str() {
            "true" => Some(true),
            "false" => Some(false),
            name if name.chars().all(|character| character.is_alphanumeric() || character == '_') => Some(self.symbols.contains(name)),
            _ => None,
        }
    }

    /// Moves past the next token when it is `token`, and returns whether it was.
    fn take(&mut self, token: &str) -> bool {
        let is_next = self.tokens.get(self.position).is_some_and(|next| next == token);
        if is_next {
            self.position = self.position.saturating_add(1);
        }
        is_next
    }
}

#[cfg(test)]
#[path = "../tests/unit/preprocessor.rs"]
mod tests;
