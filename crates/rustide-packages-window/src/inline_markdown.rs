//! Reads what stands within a paragraph of Markdown (NUGET-081): bold, italic, code, links, pictures and HTML.

use std::{collections::HashMap, ops::Range};

use rustide_user_interface::WebPages;

use crate::harmless_text::harmless_character;

/// How deep emphasis and links can be in each other. What is deeper is shown as text.
const DEEPEST: usize = 6;

/// The most bytes of an address in a text.
const LONGEST_ADDRESS: usize = 1_000;

/// The characters at which something other than text can begin.
const SPECIAL: [char; 9] = ['\\', '`', '*', '_', '!', '[', '<', '&', 'h'];

/// The names of characters in HTML that are read. All others stay as they are.
const ENTITIES: [(&str, &str); 7] = [("&amp;", "&"), ("&lt;", "<"), ("&gt;", ">"), ("&quot;", "\""), ("&apos;", "'"), ("&#39;", "'"), ("&nbsp;", " ")];

/// How a part of a text looks, and where it leads.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct SpanStyle {
    /// Whether it is bold.
    pub(crate) is_bold: bool,
    /// Whether it is italic.
    pub(crate) is_italic: bool,
    /// Whether it is code.
    pub(crate) is_code: bool,
    /// The address of the page that it opens.
    pub(crate) link: Option<String>,
}

/// The text of a paragraph, ready to be shown.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct InlineText {
    /// The text, without the signs of Markdown.
    pub(crate) text: String,
    /// The parts that do not look like the rest, in their order.
    pub(crate) spans: Vec<(Range<usize>, SpanStyle)>,
}

impl InlineText {
    /// Reads `source`, in which `references` are the addresses that links name.
    pub(crate) fn read(source: &str, references: &HashMap<String, String>) -> Self {
        let mut reader = InlineReader { source, brackets: matching_brackets(source), references, read: Self::default() };
        reader.read_part(0..source.len(), &SpanStyle::default(), 0);
        reader.read
    }

    /// Adds `text` in `style`, made harmless.
    fn push(&mut self, text: &str, style: &SpanStyle) {
        let start = self.text.len();
        // A line break within a paragraph was put there on purpose.
        self.text.extend(text.chars().map(|character| if character == '\n' { character } else { harmless_character(character) }));
        let end = self.text.len();
        if start == end || *style == SpanStyle::default() {
            return;
        }
        match self.spans.last_mut() {
            Some((range, last)) if range.end == start && last == style => range.end = end,
            Some(_) | None => self.spans.push((start..end, style.clone())),
        }
    }
}

/// Reads one text from its beginning to its end. Every search for the end of something that is not there is made once only, so that the time grows with the
/// length of the text alone, whatever a stranger has written.
struct InlineReader<'text> {
    /// The text.
    source: &'text str,
    /// The places of the closing brackets by those of the opening ones.
    brackets: HashMap<usize, usize>,
    /// The addresses that links name.
    references: &'text HashMap<String, String>,
    /// What was read.
    read: InlineText,
}

impl<'text> InlineReader<'text> {
    /// Reads the part `part` in `style`, `depth` levels deep.
    fn read_part(&mut self, part: Range<usize>, style: &SpanStyle, depth: usize) {
        // The signs that do not come again in this part.
        let mut missing: Vec<&'text str> = Vec::new();
        let mut place = part.start;
        while let Some(rest) = self.source.get(place..part.end).filter(|rest| !rest.is_empty()) {
            let plain_length = rest.find(SPECIAL).unwrap_or(rest.len());
            let (plain, special) = rest.split_at_checked(plain_length).unwrap_or((rest, ""));
            self.read.push(plain, style);
            place = place.saturating_add(plain_length);
            let Some(first) = special.chars().next() else { continue };
            let length = self.read_special(place, special, (style, depth), &mut missing).unwrap_or_else(|| {
                self.read.push(first.encode_utf8(&mut [0; 4]), style);
                first.len_utf8()
            });
            place = place.saturating_add(length);
        }
    }

    /// Reads what begins at `place`, where `rest` stands, and returns its length, or `None` when its first character is only a character.
    fn read_special(&mut self, place: usize, rest: &'text str, (style, depth): (&SpanStyle, usize), missing: &mut Vec<&'text str>) -> Option<usize> {
        match rest.chars().next()? {
            '\\' => {
                let escaped = rest.get(1..2).filter(|next| next.chars().all(|character| character.is_ascii_punctuation()))?;
                self.read.push(escaped, style);
                Some(2)
            }
            '`' => self.read_code(rest, style, missing),
            '*' | '_' => self.read_emphasis(place, rest, (style, depth), missing),
            '!' => {
                let opening = place.saturating_add(1);
                let closing = *self.brackets.get(&opening)?;
                let (_, end) = self.target(closing).unwrap_or_else(|| (None, closing.saturating_add(1)));
                self.read.push(self.source.get(opening.saturating_add(1)..closing)?, style);
                end.checked_sub(place)
            }
            '[' => {
                let closing = *self.brackets.get(&place)?;
                let (address, end) = self.target(closing)?;
                if depth >= DEEPEST {
                    return None;
                }
                let link = address.filter(|address| WebPages::is_address(address)).or_else(|| style.link.clone());
                self.read_part(place.saturating_add(1)..closing, &SpanStyle { link, ..style.clone() }, depth.saturating_add(1));
                end.checked_sub(place)
            }
            '<' => self.read_tag(rest, style, missing),
            '&' => {
                let (name, character) = ENTITIES.into_iter().find(|(name, _)| rest.starts_with(name))?;
                self.read.push(character, style);
                Some(name.len())
            }
            _ => self.read_address(place, rest, style),
        }
    }

    /// Reads code between two equal rows of backticks.
    fn read_code(&mut self, rest: &'text str, style: &SpanStyle, missing: &mut Vec<&'text str>) -> Option<usize> {
        let sign_length = rest.len().saturating_sub(rest.trim_start_matches('`').len());
        let (sign, inner) = rest.split_at_checked(sign_length)?;
        let length = find_once(inner, sign, missing)?;
        self.read.push(inner.get(..length)?.trim(), &SpanStyle { is_code: true, ..style.clone() });
        Some(length.saturating_add(sign_length.saturating_mul(2)))
    }

    /// Reads bold or italic text. A sign with a space behind it, or an underscore within a word, is only a character.
    fn read_emphasis(&mut self, place: usize, rest: &'text str, (style, depth): (&SpanStyle, usize), missing: &mut Vec<&'text str>) -> Option<usize> {
        let is_bold = rest.starts_with("**") || rest.starts_with("__");
        let sign_length = if is_bold { 2 } else { 1 };
        let (sign, inner) = rest.split_at_checked(sign_length)?;
        let before = self.source.get(..place)?.chars().next_back();
        let is_in_word = sign.starts_with('_') && before.is_some_and(char::is_alphanumeric);
        if depth >= DEEPEST || is_in_word || inner.starts_with(char::is_whitespace) {
            return None;
        }
        let length = find_once(inner, sign, missing).filter(|length| *length > 0)?;
        if inner.get(..length)?.ends_with(char::is_whitespace) {
            return None;
        }
        let inner_start = place.saturating_add(sign_length);
        let inner_style = SpanStyle { is_bold: style.is_bold || is_bold, is_italic: style.is_italic || !is_bold, ..style.clone() };
        self.read_part(inner_start..inner_start.saturating_add(length), &inner_style, depth.saturating_add(1));
        Some(length.saturating_add(sign_length.saturating_mul(2)))
    }

    /// Reads an address in angle brackets, or leaves out a tag of HTML.
    fn read_tag(&mut self, rest: &'text str, style: &SpanStyle, missing: &mut Vec<&'text str>) -> Option<usize> {
        let inner = rest.get(1..)?;
        if !inner.starts_with(|character: char| character.is_ascii_alphabetic() || matches!(character, '/' | '!' | '?')) {
            return None;
        }
        let length = find_once(inner, ">", missing)?;
        let content = inner.get(..length)?;
        if WebPages::is_address(content) {
            self.read.push(content, &SpanStyle { link: Some(content.to_owned()), ..style.clone() });
        } else if content.get(..2).is_some_and(|name| name.eq_ignore_ascii_case("br")) {
            self.read.push("\n", style);
        }
        Some(length.saturating_add(2))
    }

    /// Reads an address that stands in the text as it is.
    fn read_address(&mut self, place: usize, rest: &str, style: &SpanStyle) -> Option<usize> {
        let is_in_word = self.source.get(..place)?.chars().next_back().is_some_and(char::is_alphanumeric);
        if is_in_word || style.link.is_some() || !(rest.starts_with("https://") || rest.starts_with("http://")) {
            return None;
        }
        let ends_address = |character: char| character.is_whitespace() || matches!(character, '<' | '>' | '"' | ')' | ']' | '`' | '*' | '|');
        let address = rest.split(ends_address).next()?.trim_end_matches(['.', ',', ';', ':', '!', '?', '\'']);
        if address.len() > LONGEST_ADDRESS || !WebPages::is_address(address) {
            return None;
        }
        self.read.push(address, &SpanStyle { link: Some(address.to_owned()), ..style.clone() });
        Some(address.len())
    }

    /// Returns the address behind the bracket that closes at `closing`, if one is known, and where the link ends. It is `None` when no link ends there.
    fn target(&self, closing: usize) -> Option<(Option<String>, usize)> {
        let after = closing.saturating_add(1);
        let rest = self.source.get(after..)?;
        if let Some(inner) = rest.strip_prefix('(') {
            let mut depth = 0_usize;
            let (length, _) = inner.char_indices().take(LONGEST_ADDRESS).find(|(_, character)| match character {
                '(' => {
                    depth = depth.saturating_add(1);
                    false
                }
                ')' if depth == 0 => true,
                ')' => {
                    depth = depth.saturating_sub(1);
                    false
                }
                _ => false,
            })?;
            // A title can stand behind the address.
            let address = inner.get(..length)?.split_whitespace().next().unwrap_or_default().trim_matches(['<', '>']);
            return Some((Some(address.to_owned()), after.saturating_add(length).saturating_add(2)));
        }
        let opening = self.source.get(..closing)?.len();
        let own_name = || self.brackets.iter().find(|(_, end)| **end == opening).and_then(|(start, end)| self.source.get(start.saturating_add(1)..*end));
        let (name, end) = match self.brackets.get(&after) {
            Some(end) => {
                let name = self.source.get(after.saturating_add(1)..*end)?;
                (if name.is_empty() { own_name()? } else { name }, end.saturating_add(1))
            }
            None if self.references.is_empty() => return None,
            None => (own_name()?, after),
        };
        self.references.get(&name.to_lowercase()).map(|address| (Some(address.clone()), end))
    }
}

/// Returns where `sign` stands in `text`, unless it is among those that are `missing`; one that is not found is so from now on.
fn find_once<'text>(text: &str, sign: &'text str, missing: &mut Vec<&'text str>) -> Option<usize> {
    if missing.contains(&sign) {
        return None;
    }
    let found = text.find(sign);
    // Only so many are remembered: a text of rows of backticks that are all of another length would make that list long.
    if found.is_none() && missing.len() < 64 {
        missing.push(sign);
    }
    found
}

/// Returns the places of the closing brackets of `text` by those of the opening ones, for all that have one.
fn matching_brackets(text: &str) -> HashMap<usize, usize> {
    let (mut open, mut matching, mut is_escaped) = (Vec::new(), HashMap::new(), false);
    for (place, character) in text.char_indices() {
        match character {
            '[' if !is_escaped => open.push(place),
            ']' if !is_escaped => {
                if let Some(start) = open.pop() {
                    matching.insert(start, place);
                }
            }
            _ => {}
        }
        is_escaped = character == '\\' && !is_escaped;
    }
    matching
}

#[cfg(test)]
#[path = "../tests/unit/inline_markdown.rs"]
mod tests;
