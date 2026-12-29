//! Reads the README of a package from Markdown (NUGET-081). It never fails: what it does not understand is text.

use std::{collections::HashMap, mem};

use crate::{harmless_text::harmless_character, inline_markdown::InlineText};

/// The most bytes in one block. A longer paragraph becomes several, so that none takes long to lay out.
const LONGEST_BLOCK: usize = 4_000;

/// The most blocks. What follows is left out, and the last block says so.
const MOST_BLOCKS: usize = 20_000;

/// The most cells in a row of a table.
const MOST_CELLS: usize = 20;

/// How deep a list can be in others.
const DEEPEST_LIST: usize = 8;

/// The last block of a text that is too long.
const CUT_NOTE: &str = "The text is longer. The rest is not shown.";

/// A part of a text that stands in lines of its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TextBlock {
    /// A heading, from the level 1 on.
    Heading(usize, InlineText),
    /// A paragraph.
    Paragraph(InlineText),
    /// An item of a list.
    Item {
        /// How many lists it is in, besides its own.
        depth: usize,
        /// The number or the dot before it.
        marker: String,
        /// What it says.
        text: InlineText,
    },
    /// A paragraph of somebody else's words.
    Quotation(InlineText),
    /// A line of code.
    Code(String),
    /// A line of a text that has no Markdown.
    Plain(String),
    /// A row of a table.
    TableRow {
        /// Whether it names the columns.
        is_heading: bool,
        /// Its cells.
        cells: Vec<InlineText>,
    },
    /// A line across.
    Rule,
}

/// What the lines that were read last belong to.
#[derive(Debug, Clone, PartialEq, Eq)]
enum OpenBlock {
    /// A paragraph.
    Paragraph,
    /// An item of a list, with its depth and what stands before it.
    Item(usize, String),
    /// Somebody else's words.
    Quotation,
}

/// Returns the blocks of `text`, which is written in Markdown. `is_cut` says that its end is missing.
pub(crate) fn read_markdown(text: &str, is_cut: bool) -> Vec<TextBlock> {
    let mut reader = BlockReader {
        blocks: Vec::new(),
        references: text.lines().filter_map(reference).collect(),
        open: OpenBlock::Paragraph,
        lines: String::new(),
        fence: None,
        is_in_comment: false,
    };
    let mut is_too_long = is_cut;
    for line in text.lines() {
        if reader.blocks.len() >= MOST_BLOCKS {
            is_too_long = true;
            break;
        }
        reader.read_line(line);
    }
    reader.close();
    with_cut_note(reader.blocks, is_too_long)
}

/// Returns the lines of `text` as they are, for a license. `is_cut` says that its end is missing.
pub(crate) fn read_plain_text(text: &str, is_cut: bool) -> Vec<TextBlock> {
    let mut lines = text.lines();
    let blocks = lines.by_ref().take(MOST_BLOCKS).flat_map(pieces).map(|line| TextBlock::Plain(harmless(line))).collect();
    let is_too_long = is_cut || lines.next().is_some();
    with_cut_note(blocks, is_too_long)
}

/// Returns `blocks`, with a note at the end when the text `is_too_long`.
fn with_cut_note(mut blocks: Vec<TextBlock>, is_too_long: bool) -> Vec<TextBlock> {
    if is_too_long {
        blocks.push(TextBlock::Paragraph(InlineText { text: CUT_NOTE.to_owned(), spans: Vec::new() }));
    }
    blocks
}

/// Reads the lines of a text one after the other.
struct BlockReader {
    /// What was read.
    blocks: Vec<TextBlock>,
    /// The addresses that links name, by their names in small letters.
    references: HashMap<String, String>,
    /// What `lines` will be.
    open: OpenBlock,
    /// The text of the block that is not complete yet.
    lines: String,
    /// The sign that ends the code in which the reader is.
    fence: Option<String>,
    /// Whether the reader is within a comment of HTML.
    is_in_comment: bool,
}

impl BlockReader {
    /// Reads the next line.
    fn read_line(&mut self, line: &str) {
        if let Some(fence) = &self.fence {
            if line.trim().starts_with(fence.as_str()) {
                self.fence = None;
            } else {
                self.push_code(line);
            }
            return;
        }
        let line = self.without_comments(line);
        let content = line.trim();
        if content.is_empty() || reference(content).is_some() {
            self.close();
        } else if let Some(fence) = fence_of(content) {
            self.close();
            self.fence = Some(fence);
        } else if let Some((level, text)) = heading(content) {
            self.close();
            let text = self.inline(text);
            self.blocks.push(TextBlock::Heading(level, text));
        } else if let Some(level) = underline_level(content).filter(|_| !self.lines.is_empty() && self.open == OpenBlock::Paragraph) {
            let lines = mem::take(&mut self.lines);
            let text = self.inline(&lines);
            self.blocks.push(TextBlock::Heading(level, text));
        } else if is_rule(content) {
            self.close();
            self.blocks.push(TextBlock::Rule);
        } else if content.starts_with('|') {
            self.close();
            self.read_table_row(content);
        } else {
            self.read_text(&line, content);
        }
    }

    /// Reads a line of a paragraph, a list, a quotation or of code that stands further to the right.
    fn read_text(&mut self, line: &str, content: &str) {
        let indent = line.chars().take_while(|character| character.is_whitespace()).map(|character| if character == '\t' { 4 } else { 1_usize }).sum::<usize>();
        if let Some((marker, text)) = item(content) {
            self.close();
            self.open = OpenBlock::Item(indent.div_ceil(2).min(DEEPEST_LIST), marker);
            self.push_line(text, line);
        } else if content.starts_with('>') {
            if self.open != OpenBlock::Quotation {
                self.close();
                self.open = OpenBlock::Quotation;
            }
            self.push_line(content.trim_start_matches(['>', ' ']), line);
        } else if indent >= 4 && self.lines.is_empty() && !matches!(self.blocks.last(), Some(TextBlock::Item { .. })) {
            self.push_code(line.get(4..).unwrap_or(content));
        } else {
            self.push_line(content, line);
        }
    }

    /// Adds `content`, the text of `line`, to the open block. Two spaces or a backslash at the end of the line before keep the line break.
    fn push_line(&mut self, content: &str, line: &str) {
        if !self.lines.is_empty() && !self.lines.ends_with('\n') {
            self.lines.push(' ');
        }
        let (content, has_break) = content.strip_suffix('\\').map_or_else(|| (content, line.ends_with("  ")), |before| (before, true));
        self.lines.push_str(content);
        if has_break {
            self.lines.push('\n');
        }
        if self.lines.len() > LONGEST_BLOCK {
            self.close();
        }
    }

    /// Ends the open block.
    fn close(&mut self) {
        let (open, lines) = (mem::replace(&mut self.open, OpenBlock::Paragraph), mem::take(&mut self.lines));
        for piece in pieces(lines.trim_end()) {
            let text = self.inline(piece);
            // A line of nothing but tags says nothing.
            if text.text.trim().is_empty() {
                continue;
            }
            self.blocks.push(match &open {
                OpenBlock::Paragraph => TextBlock::Paragraph(text),
                OpenBlock::Item(depth, marker) => TextBlock::Item { depth: *depth, marker: marker.clone(), text },
                OpenBlock::Quotation => TextBlock::Quotation(text),
            });
        }
    }

    /// Reads a row of a table. The line of dashes below the first row says that this one names the columns.
    fn read_table_row(&mut self, content: &str) {
        if content.chars().all(|character| matches!(character, '|' | '-' | ':' | ' ' | '\t')) {
            if let Some(TextBlock::TableRow { is_heading, .. }) = self.blocks.last_mut() {
                *is_heading = true;
            }
            return;
        }
        let inner = content.strip_prefix('|').unwrap_or(content);
        let inner = inner.strip_suffix('|').unwrap_or(inner);
        let cells = inner.split('|').take(MOST_CELLS).map(|cell| self.inline(pieces(cell.trim()).first().copied().unwrap_or_default())).collect();
        self.blocks.push(TextBlock::TableRow { is_heading: false, cells });
    }

    /// Adds a line of code.
    fn push_code(&mut self, line: &str) {
        self.blocks.extend(pieces(line).into_iter().map(|piece| TextBlock::Code(harmless(piece))));
    }

    /// Returns `text` read as the text of a block.
    fn inline(&self, text: &str) -> InlineText {
        InlineText::read(text, &self.references)
    }

    /// Returns `line` without the comments of HTML, which can go on over many lines.
    fn without_comments(&mut self, line: &str) -> String {
        let (mut kept, mut rest) = (String::new(), line);
        while !rest.is_empty() {
            let sign = if self.is_in_comment { "-->" } else { "<!--" };
            let (before, after) = rest.split_once(sign).map_or((rest, None), |(before, after)| (before, Some(after)));
            if !self.is_in_comment {
                kept.push_str(before);
            }
            let Some(after) = after else { break };
            self.is_in_comment = !self.is_in_comment;
            rest = after;
        }
        kept
    }
}

/// Returns `line` with nothing in it that could reach out of its place.
fn harmless(line: &str) -> String {
    line.replace('\t', "    ").chars().map(harmless_character).collect()
}

/// Returns `text` in pieces that are no longer than a block can be. An empty text is one empty piece.
fn pieces(text: &str) -> Vec<&str> {
    let (mut parts, mut rest) = (Vec::new(), text);
    while rest.len() > LONGEST_BLOCK {
        let Some(end) = (0..=LONGEST_BLOCK).rev().find(|place| *place > 0 && rest.is_char_boundary(*place)) else { break };
        let Some((piece, after)) = rest.split_at_checked(end) else { break };
        parts.push(piece);
        rest = after;
    }
    parts.push(rest);
    parts
}

/// Returns the name in small letters and the address of a line such as `[name]: https://example.com`.
fn reference(line: &str) -> Option<(String, String)> {
    let (name, after) = line.trim().strip_prefix('[')?.split_once("]:")?;
    let address = after.split_whitespace().next()?;
    (!name.is_empty() && !name.contains(']')).then(|| (name.to_lowercase(), address.trim_matches(['<', '>']).to_owned()))
}

/// Returns the sign that ends the code that begins with the line `content`, if code does.
fn fence_of(content: &str) -> Option<String> {
    let sign = content.chars().next().filter(|character| matches!(character, '`' | '~'))?;
    let count = content.chars().take_while(|character| *character == sign).count();
    // Code within a line can begin with three backticks too, and then they come again.
    let is_fence = count >= 3 && !content.trim_start_matches(sign).contains(sign);
    is_fence.then(|| sign.to_string().repeat(count))
}

/// Returns the level and the text of a heading.
fn heading(content: &str) -> Option<(usize, &str)> {
    let text = content.trim_start_matches('#');
    let level = content.len().saturating_sub(text.len());
    let is_heading = (1..=6).contains(&level) && (text.is_empty() || text.starts_with([' ', '\t']));
    is_heading.then(|| (level, text.trim().trim_end_matches('#').trim_end()))
}

/// Returns the level of the heading above the line `content`, when that line underlines one.
fn underline_level(content: &str) -> Option<usize> {
    let consists_of = |sign: char| content.len() >= 2 && content.chars().all(|character| character == sign);
    if consists_of('=') { Some(1) } else { consists_of('-').then_some(2) }
}

/// Returns whether `content` is a line across.
fn is_rule(content: &str) -> bool {
    let is_of = |sign: char| {
        content.chars().all(|character| character == sign || character == ' ') && content.chars().filter(|character| *character == sign).count() >= 3
    };
    ['-', '*', '_'].into_iter().any(is_of)
}

/// Returns what stands before an item of a list, and its text.
fn item(content: &str) -> Option<(String, &str)> {
    let (sign, text) = content.split_once([' ', '\t'])?;
    if matches!(sign, "-" | "*" | "+") {
        return Some(("\u{2022}".to_owned(), text.trim_start()));
    }
    let number = sign.strip_suffix(['.', ')'])?;
    let is_number = (1..=9).contains(&number.len()) && number.chars().all(|character| character.is_ascii_digit());
    is_number.then(|| (format!("{number}."), text.trim_start()))
}

#[cfg(test)]
#[path = "../tests/unit/markdown.rs"]
mod tests;
