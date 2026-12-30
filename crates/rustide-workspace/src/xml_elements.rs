//! The [`XmlElements`] type.

use std::{borrow::Cow, iter, mem, ops::Range};

use quick_xml::{Error, Reader, escape::unescape, events::Event};

use crate::{
    text_insertions::{TextInsertions, ending_at, line_start},
    text_lines::{escape_xml, indent_of},
};

/// The character that some programs write at the beginning of a file to tell its encoding.
const BYTE_ORDER_MARK: char = '\u{FEFF}';

/// How much deeper a new line goes when the file has no example.
const USUAL_STEP: &str = "  ";

/// The elements of an XML file and where they are written in its text, to change some of them and leave everything else as it is (BUILDCONFIG-055).
///
/// All places are ranges of bytes. An element is named by its index: the elements are in the order in which they begin. Of a text that is no valid XML these
/// are the elements that could be told, and [`Self::check`] says what is wrong with it.
#[derive(Debug, Clone)]
pub struct XmlElements<'text> {
    /// The text.
    text: &'text str,
    /// The elements.
    elements: Vec<XmlElement>,
    /// Everything in the file except white space and end tags, in its order.
    pieces: Vec<XmlPiece>,
    /// What is wrong with the text, if something is.
    problem: Option<String>,
}

/// One element and where it is written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XmlElement {
    /// Its name.
    pub name: String,
    /// The index of the element that it is in.
    pub parent: Option<usize>,
    /// Its first tag.
    pub tag: Range<usize>,
    /// Its last tag, or `None` when the first one is all there is.
    pub end_tag: Option<Range<usize>>,
    /// Whether its first tag also ends it.
    pub is_single_tag: bool,
}

/// Where a new child of an element goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChildPlace {
    /// Before everything in the element.
    First,
    /// After everything in the element.
    Last,
}

/// Something in the file that is neither white space nor an end tag.
#[derive(Debug, Clone)]
struct XmlPiece {
    /// The index of the element that it is in.
    parent: Option<usize>,
    /// The index of the element that begins with it, or `None` for a comment, a text and the like.
    element: Option<usize>,
    /// Where it is.
    place: Range<usize>,
}

impl XmlElement {
    /// Returns where the element is, with its tags and everything between them.
    pub fn place(&self) -> Range<usize> {
        self.tag.start..self.end_tag.as_ref().map_or(self.tag.end, |tag| tag.end)
    }
}

impl<'text> XmlElements<'text> {
    /// Reads `text`.
    pub fn of(text: &'text str) -> Self {
        // The reader leaves a mark at the beginning out without counting it, so it does not get one.
        let source = text.trim_start_matches(BYTE_ORDER_MARK);
        let mark_length = text.len().saturating_sub(source.len());
        let mut reader = Reader::from_str(source);
        let mut read = Self { text, elements: Vec::new(), pieces: Vec::new(), problem: None };
        let mut open: Vec<usize> = Vec::new();
        let mut start = mark_length;
        loop {
            let event = reader.read_event();
            let end = usize::try_from(reader.buffer_position()).unwrap_or(usize::MAX).saturating_add(mark_length);
            let place = start..end;
            match event {
                Ok(Event::Start(tag)) => {
                    let index = read.begin(tag.name().as_ref(), place, false, &open);
                    open.push(index);
                }
                Ok(Event::Empty(tag)) => {
                    read.begin(tag.name().as_ref(), place, true, &open);
                }
                Ok(Event::End(_)) => read.end(place, &mut open),
                Ok(Event::Eof) => break,
                Ok(Event::Text(_) | Event::CData(_) | Event::Comment(_) | Event::Decl(_) | Event::PI(_) | Event::DocType(_) | Event::GeneralRef(_)) => {
                    if !read.source(place.clone()).trim().is_empty() {
                        read.pieces.push(XmlPiece { parent: open.last().copied(), element: None, place });
                    }
                }
                Err(error) => {
                    read.problem.get_or_insert_with(|| error.to_string());
                    // After an end tag that fits nothing the reader can go on.
                    if !matches!(error, Error::IllFormed(_)) || end <= start || !read.source(place.clone()).starts_with("</") {
                        break;
                    }
                    read.end(place, &mut open);
                }
            }
            start = end;
        }
        if !open.is_empty() {
            read.problem.get_or_insert_with(|| "an element has no end".to_owned());
        }
        read
    }

    /// Checks that the text is valid XML, as far as that decides where its elements are.
    ///
    /// # Errors
    ///
    /// Returns what is wrong with it.
    pub fn check(&self) -> Result<(), String> {
        self.problem.clone().map_or(Ok(()), Err)
    }

    /// Returns the element at `index`.
    pub fn get(&self, index: usize) -> Option<&XmlElement> {
        self.elements.get(index)
    }

    /// Returns the elements with their indices.
    pub fn all(&self) -> impl DoubleEndedIterator<Item = (usize, &XmlElement)> {
        self.elements.iter().enumerate()
    }

    /// Returns the elements directly in the one at `index`, with their indices.
    pub fn children(&self, index: usize) -> impl Iterator<Item = (usize, &XmlElement)> {
        let end = self.get(index).map_or(0, |element| if element.is_single_tag { 0 } else { element.end_tag.as_ref().map_or(usize::MAX, |tag| tag.start) });
        let after = self.all().skip(index.saturating_add(1)).take_while(move |(_, element)| element.tag.start < end);
        after.filter(move |(_, element)| element.parent == Some(index))
    }

    /// Returns the elements that the one at `index` is in, the innermost first.
    pub fn ancestors(&self, index: usize) -> impl Iterator<Item = &XmlElement> {
        let mut next = self.get(index).and_then(|element| element.parent);
        iter::from_fn(move || {
            let element = self.get(next?)?;
            next = element.parent;
            Some(element)
        })
    }

    /// Returns what is written at `place`.
    pub fn source(&self, place: Range<usize>) -> &'text str {
        self.text.get(place).unwrap_or_default()
    }

    /// Returns where the value of the attribute `name` of the element at `index` is, without its quotes.
    pub fn attribute_place(&self, index: usize, name: &str) -> Option<Range<usize>> {
        self.get(index).and_then(|element| attribute_place(self.text, &element.tag, name))
    }

    /// Returns the value of the attribute `name` of the element at `index`.
    pub fn attribute(&self, index: usize, name: &str) -> Option<String> {
        unescape(self.source(self.attribute_place(index, name)?)).ok().map(Cow::into_owned)
    }

    /// Returns how much deeper than an element what is in it stands in this file.
    pub fn step(&self) -> &'text str {
        let example = self.elements.iter().find_map(|element| {
            let own = self.indentation(element.tag.start)?;
            let around = self.indentation(self.get(element.parent?)?.tag.start)?;
            own.strip_prefix(around).filter(|step| !step.is_empty())
        });
        example.unwrap_or(USUAL_STEP)
    }

    /// Gives the attribute `name` of the element at `index` the value `value`. An attribute that is not there stays so.
    pub fn set_attribute(&self, edits: &mut TextInsertions<'_>, index: usize, name: &str, value: &str) {
        if let Some(place) = self.attribute_place(index, name) {
            let written = self.written_at(&place, value);
            edits.replace(place, written);
        }
    }

    /// Puts `new` in the place of the bytes `part` of the value of the attribute `name` of the element at `index`, as [`Self::attribute`] returns it. The rest
    /// of the value stays as it is written.
    pub fn replace_in_attribute(&self, edits: &mut TextInsertions<'_>, index: usize, name: &str, part: &Range<usize>, new: &str) {
        if let Some(place) = self.attribute_place(index, name) {
            let written = self.source(place.clone());
            let start = place.start.saturating_add(written_length(written, part.start));
            let end = place.start.saturating_add(written_length(written, part.end));
            edits.replace(start..end, self.written_at(&place, new));
        }
    }

    /// Returns how `value` is written in the attribute whose value is at `place`, which depends on its quotes.
    pub fn written_at(&self, place: &Range<usize>, value: &str) -> String {
        let escaped = escape_attribute(value);
        if self.source(0..place.start).ends_with('\'') { escaped.replace('\'', "&apos;") } else { escaped }
    }

    /// Returns whether `edited` has the same text, except the values of the attributes `name` of the elements that `may_change` takes.
    pub fn is_same_without(&self, edited: &XmlElements<'_>, name: &str, may_change: impl Fn(&XmlElement) -> bool) -> bool {
        self.text_without(name, &may_change) == edited.text_without(name, &may_change)
    }

    /// Puts `lines` into the element at `index`, indented as what is in it already. An element that has only one tag gets a second one.
    pub fn insert_child(&self, edits: &mut TextInsertions<'_>, index: usize, place: ChildPlace, lines: &[String]) {
        let Some(element) = self.get(index) else { return };
        let own_indent = self.indentation(element.tag.start).unwrap_or_default();
        let neighbor = self.children(index).filter_map(|(_, child)| self.indentation(child.tag.start)).last();
        let child_indent = neighbor.map_or_else(|| format!("{own_indent}{}", self.step()), str::to_owned);
        let indented: Vec<String> = lines.iter().map(|line| format!("{child_indent}{line}")).collect();
        let ending = ending_at(self.text, element.tag.end);
        let block = indented.join(ending);
        if element.is_single_tag {
            let kept = self.source(element.tag.clone()).trim_end_matches("/>").trim_end().len();
            let opened = format!(">{ending}{block}{ending}{own_indent}</{}>", element.name);
            edits.replace(element.tag.start.saturating_add(kept)..element.tag.end, opened);
            return;
        }
        match element.end_tag.as_ref().filter(|_| place == ChildPlace::Last) {
            Some(end_tag) if self.indentation(end_tag.start).is_some() => edits.add_lines(line_start(self.text, end_tag.start), &indented),
            Some(end_tag) => edits.replace(end_tag.start..end_tag.start, format!("{ending}{block}{ending}{own_indent}")),
            None => match self.next_line(element.tag.end) {
                Some(next_line) => edits.add_lines(next_line, &indented),
                None => edits.replace(element.tag.end..element.tag.end, lines.concat()),
            },
        }
    }

    /// Puts `lines` before the element at `index`, on lines of their own if it begins its line.
    pub fn insert_before(&self, edits: &mut TextInsertions<'_>, index: usize, lines: &[String]) {
        let Some(element) = self.get(index) else { return };
        let start = element.tag.start;
        match self.indentation(start) {
            Some(indent) => {
                let indented: Vec<String> = lines.iter().map(|line| format!("{indent}{line}")).collect();
                edits.add_lines(line_start(self.text, start), &indented);
            }
            None => edits.replace(start..start, lines.iter().map(|line| line.trim_start()).collect()),
        }
    }

    /// Puts `line` after the element at `index`, on a line of its own if the element has one.
    pub fn insert_after(&self, edits: &mut TextInsertions<'_>, index: usize, line: &str) {
        let Some(element) = self.get(index) else { return };
        let end = element.place().end;
        match self.indentation(element.tag.start).zip(self.next_line(end)) {
            Some((indent, next_line)) => edits.add_lines(next_line, &[format!("{indent}{line}")]),
            None => edits.replace(end..end, line.to_owned()),
        }
    }

    /// Puts `lines` after the element at `index`, on lines of their own if the element has one. An empty line stands before them unless something else follows
    /// at once, so that taking them out again with [`remove_with_blank_line`](crate::project_properties::remove_with_blank_line) leaves the text as it was.
    pub(crate) fn insert_block_after(&self, edits: &mut TextInsertions<'_>, index: usize, lines: &[String]) {
        let Some(element) = self.get(index) else { return };
        let end = element.place().end;
        let Some((indent, next_line)) = self.indentation(element.tag.start).zip(self.next_line(end)) else {
            edits.replace(end..end, lines.iter().map(|line| line.trim_start()).collect());
            return;
        };
        let following = self.source(next_line..self.line_end(next_line)).trim();
        let is_free_below = following.is_empty() || following.starts_with("</");
        let indented = lines.iter().map(|line| format!("{indent}{line}"));
        let block: Vec<String> = is_free_below.then(String::new).into_iter().chain(indented).collect();
        edits.add_lines(next_line, &block);
    }

    /// Takes the element at `index` out, with its line if nothing else is in that.
    pub fn remove(&self, edits: &mut TextInsertions<'_>, index: usize) {
        if let Some(place) = self.place_with_line(index) {
            edits.replace(place, String::new());
        }
    }

    /// Returns where the element at `index` is, with its line if nothing else is in that.
    pub(crate) fn place_with_line(&self, index: usize) -> Option<Range<usize>> {
        let place = self.get(index)?.place();
        let line_end = self.line_end(place.end);
        let is_alone = self.indentation(place.start).is_some() && self.source(place.end..line_end).trim().is_empty();
        Some(if is_alone { line_start(self.text, place.start)..line_end } else { place })
    }

    /// Returns whether `edited`, which was made from this text, still has everything that is in it, in the same order and as deep as before: the elements with
    /// their attributes, the comments and the texts. The elements that `may_change` takes, and the texts in them, do not count.
    pub fn is_kept_in(&self, edited: &XmlElements<'_>, may_change: impl Fn(&XmlElements<'_>, usize) -> bool) -> bool {
        let mut left = edited.kept_pieces(&may_change);
        self.kept_pieces(&may_change).all(|piece| left.any(|other| other == piece))
    }

    /// Returns the parts of the text between the values of the attributes `name` of the elements that `may_change` takes.
    fn text_without(&self, name: &str, may_change: &impl Fn(&XmlElement) -> bool) -> Vec<&'text str> {
        let mut parts = Vec::new();
        let mut copied = 0;
        for place in self.all().filter(|(_, element)| may_change(element)).filter_map(|(index, _)| self.attribute_place(index, name)) {
            parts.push(self.source(copied..place.start));
            copied = place.end;
        }
        parts.push(self.source(copied..self.text.len()));
        parts
    }

    /// Returns how deep each piece is and how it is written, except those that `may_change` takes.
    fn kept_pieces(&self, may_change: &impl Fn(&XmlElements<'_>, usize) -> bool) -> impl Iterator<Item = (usize, &'text str)> {
        self.pieces.iter().filter_map(move |piece| {
            let source = self.source(piece.place.clone());
            let is_free = match piece.element {
                Some(element) => may_change(self, element),
                None => !source.starts_with('<') && piece.parent.is_some_and(|parent| may_change(self, parent)),
            };
            let depth = piece.parent.map_or(0, |parent| self.ancestors(parent).count().saturating_add(1));
            // An element that gets its first child gets a second tag.
            let shown = if piece.element.is_some() { source.trim_end_matches('>').trim_end_matches('/') } else { source };
            (!is_free).then(|| (depth, shown.trim()))
        })
    }

    /// Takes in that an element called `name` begins with the tag at `tag`, inside those of `open`, and returns its index.
    fn begin(&mut self, name: &[u8], tag: Range<usize>, is_single_tag: bool, open: &[usize]) -> usize {
        let index = self.elements.len();
        let parent = open.last().copied();
        self.pieces.push(XmlPiece { parent, element: Some(index), place: tag.clone() });
        self.elements.push(XmlElement { name: String::from_utf8_lossy(name).into_owned(), parent, tag, end_tag: None, is_single_tag });
        index
    }

    /// Takes in the end tag at `tag`: it ends the innermost element of `open` that has its name.
    fn end(&mut self, tag: Range<usize>, open: &mut Vec<usize>) {
        let name = self.source(tag.clone()).trim_start_matches("</").trim_end_matches('>').trim_end();
        if let Some(depth) = open.iter().rposition(|index| self.get(*index).is_some_and(|element| element.name == name)) {
            let ended = open.get(depth).copied();
            open.truncate(depth);
            if let Some(element) = ended.and_then(|index| self.elements.get_mut(index)) {
                element.end_tag = Some(tag);
            }
        }
    }

    /// Returns the white space before the byte `place` in its line, or `None` when something else stands there.
    fn indentation(&self, place: usize) -> Option<&'text str> {
        let before = self.source(line_start(self.text, place)..place).trim_start_matches(BYTE_ORDER_MARK);
        (indent_of(before).len() == before.len()).then_some(before)
    }

    /// Returns the end of the line that the byte `place` is in, with its line ending.
    fn line_end(&self, place: usize) -> usize {
        self.source(place..self.text.len()).find('\n').map_or(self.text.len(), |length| place.saturating_add(length).saturating_add(1))
    }

    /// Returns where the line after the byte `place` begins, or `None` when something other than one comment follows in its line, or no line does.
    fn next_line(&self, place: usize) -> Option<usize> {
        let end = self.line_end(place);
        let rest = self.source(place..end);
        let is_free = |written: &str| {
            written.is_empty() || written.strip_prefix("<!--").and_then(|comment| comment.strip_suffix("-->")).is_some_and(|inner| !inner.contains("-->"))
        };
        (rest.ends_with('\n') && is_free(rest.trim())).then_some(end)
    }
}

/// Returns `text` as the value of an attribute between double quotes.
pub fn escape_attribute(text: &str) -> String {
    escape_xml(text).replace('"', "&quot;")
}

/// Returns how many bytes of `written`, a value as XML holds it, stand for the first `length` bytes of what it means.
fn written_length(written: &str, length: usize) -> usize {
    let mut meant = 0_usize;
    let mut position = 0_usize;
    while let Some(rest) = written.get(position..).filter(|rest| !rest.is_empty() && meant < length) {
        let name_length = if rest.starts_with('&') { rest.find(';').map(|end| end.saturating_add(1)) } else { None };
        let step = name_length.unwrap_or_else(|| rest.chars().next().map_or(1, char::len_utf8));
        meant = meant.saturating_add(rest.get(..step).map_or(step, |unit| unescape_xml(unit).len()));
        position = position.saturating_add(step);
    }
    position
}

/// Returns the parts of `written`, a list as XML holds it. A semicolon separates two of them, unless it ends a character's name.
pub fn list_parts(written: &str) -> Vec<&str> {
    let mut is_in_character_name = false;
    let separates = |character: char| match character {
        '&' => {
            is_in_character_name = true;
            false
        }
        ';' => !mem::take(&mut is_in_character_name),
        _ => false,
    };
    written.split(separates).collect()
}

/// Returns `written` with every character that is written by its name or number as that character. What cannot be read so stays.
pub fn unescape_xml(written: &str) -> String {
    unescape(written).map_or_else(|_| written.to_owned(), Cow::into_owned)
}

/// Returns where the value of the attribute `wanted` is that the tag at `tag` of `text` has, without the quotes.
pub(crate) fn attribute_place(text: &str, tag: &Range<usize>, wanted: &str) -> Option<Range<usize>> {
    let source = text.get(tag.clone())?;
    let mut position = source.find(|character: char| character.is_ascii_whitespace())?;
    loop {
        let (before_value, value) = source.get(position..)?.split_once('=')?;
        let quoted = value.trim_start();
        let quote = quoted.chars().next().filter(|character| matches!(character, '"' | '\''))?;
        let length = quoted.get(1..)?.find(quote)?;
        let start = source.len() - quoted.len() + 1;
        if before_value.trim() == wanted {
            return Some(tag.start + start..tag.start + start + length);
        }
        position = start + length + 1;
    }
}

#[cfg(test)]
#[path = "../tests/unit/xml_elements.rs"]
mod tests;
