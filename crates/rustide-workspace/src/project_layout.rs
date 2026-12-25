//! The [`ProjectLayout`] type.

use std::ops::Range;

use quick_xml::{Reader, events::Event};

/// The character that some programs write at the beginning of a file to tell its encoding.
const BYTE_ORDER_MARK: char = '\u{feff}';

/// Where the parts of a project file stand in its text that matter for its project references. All places are ranges of bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ProjectLayout {
    /// The root element, with its tags.
    pub(crate) root: Range<usize>,
    /// What stands between the tags of the root element, or `None` when it has a single tag.
    pub(crate) root_content: Option<Range<usize>>,
    /// Each element and comment directly in the root element.
    pub(crate) children: Vec<Range<usize>>,
    /// Where the first element begins that stands in one of those.
    pub(crate) first_grandchild: Option<usize>,
    /// The item groups that name project references, except those of targets, which exist only while a target runs.
    pub(crate) groups: Vec<ReferenceGroup>,
}

/// An item group that names project references.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct ReferenceGroup {
    /// The element, with its tags.
    pub(crate) place: Range<usize>,
    /// Whether it always counts, so that a new reference can go into it.
    pub(crate) is_unconditional: bool,
    /// Whether it holds something beside its references.
    pub(crate) holds_more: bool,
    /// Its references.
    pub(crate) entries: Vec<ReferenceEntry>,
}

/// An item that names one or more referenced projects.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ReferenceEntry {
    /// The element, with its tags.
    pub(crate) place: Range<usize>,
    /// What stands between the quotes of its `Include`.
    pub(crate) include: Range<usize>,
}

/// An element whose end was not reached yet.
#[derive(Debug)]
struct OpenElement {
    /// Where it begins.
    start: usize,
    /// Where its content begins.
    content_start: usize,
    /// Whether it is a target, or stands in one.
    is_in_target: bool,
    /// The references found so far, for an item group.
    group: Option<ReferenceGroup>,
    /// Where its `Include` is, for a project reference.
    include: Option<Range<usize>>,
}

impl ProjectLayout {
    /// Finds the parts in `text`.
    ///
    /// # Errors
    ///
    /// Returns why `text` is no project file.
    pub(crate) fn of(text: &str) -> Result<Self, String> {
        // The reader leaves a mark at the beginning out without counting it, so it does not get one.
        let source = text.trim_start_matches(BYTE_ORDER_MARK);
        let mark_length = text.len() - source.len();
        let mut reader = Reader::from_str(source);
        let mut layout = Self { root: 0..0, root_content: None, children: Vec::new(), first_grandchild: None, groups: Vec::new() };
        let mut open: Vec<OpenElement> = Vec::new();
        loop {
            let start = mark_length + position(&reader);
            let event = reader.read_event().map_err(|error| format!("at byte {}: {error}", reader.error_position()))?;
            let place = start..mark_length + position(&reader);
            match event {
                Event::Start(element) => layout.open(text, place, element.name().as_ref(), &mut open)?,
                Event::Empty(element) => {
                    layout.open(text, place.clone(), element.name().as_ref(), &mut open)?;
                    layout.close(place.end, None, &mut open);
                }
                Event::End(_) => layout.close(place.end, Some(place.start), &mut open),
                Event::Comment(_) => {
                    if open.len() == 1 {
                        layout.children.push(place);
                    }
                    note_other_content(&mut open);
                }
                Event::Text(_) if text.get(place).is_some_and(|between| between.trim().is_empty()) => {}
                Event::Text(_) | Event::CData(_) | Event::PI(_) | Event::GeneralRef(_) => note_other_content(&mut open),
                Event::Decl(_) | Event::DocType(_) => {}
                Event::Eof => break,
            }
        }
        if !open.is_empty() {
            return Err("an element has no end".to_owned());
        }
        if layout.root.is_empty() { Err("there is no <Project> element".to_owned()) } else { Ok(layout) }
    }

    /// Takes in that an element called `name` begins with the tag at `tag`, inside those of `open`.
    fn open(&mut self, text: &str, tag: Range<usize>, name: &[u8], open: &mut Vec<OpenElement>) -> Result<(), String> {
        let depth = open.len();
        if depth == 0 && (name != b"Project" || !self.root.is_empty()) {
            return Err("there is more than one <Project> element, or something else".to_owned());
        }
        if depth == 2 && self.first_grandchild.is_none() {
            self.first_grandchild = Some(tag.start);
        }
        let is_in_target = open.last().is_some_and(|parent| parent.is_in_target) || name == b"Target";
        let has = |attribute: &str| attribute_place(text, &tag, attribute);
        let include = name.eq_ignore_ascii_case(b"ProjectReference").then(|| has("Include")).flatten();
        if include.is_none() {
            note_other_content(open);
        }
        let group = (name == b"ItemGroup" && !is_in_target)
            .then(|| ReferenceGroup { is_unconditional: depth == 1 && has("Condition").is_none(), ..ReferenceGroup::default() });
        open.push(OpenElement { start: tag.start, content_start: tag.end, is_in_target, group, include });
        Ok(())
    }

    /// Takes in that the innermost element of `open` ends at `end`, with an end tag that begins at `end_tag` if it has one.
    fn close(&mut self, end: usize, end_tag: Option<usize>, open: &mut Vec<OpenElement>) {
        let Some(closed) = open.pop() else { return };
        let place = closed.start..end;
        match open.last_mut() {
            None => {
                self.root = place;
                self.root_content = end_tag.map(|content_end| closed.content_start..content_end);
                return;
            }
            Some(parent) => {
                if let Some((group, include)) = parent.group.as_mut().zip(closed.include) {
                    group.entries.push(ReferenceEntry { place: place.clone(), include });
                }
            }
        }
        if let Some(group) = closed.group.filter(|group| !group.entries.is_empty()) {
            self.groups.push(ReferenceGroup { place: place.clone(), ..group });
        }
        if open.len() == 1 {
            self.children.push(place);
        }
    }
}

/// Records that the innermost item group of `open`, if that is where the reader is, holds something beside references.
fn note_other_content(open: &mut [OpenElement]) {
    if let Some(group) = open.last_mut().and_then(|parent| parent.group.as_mut()) {
        group.holds_more = true;
    }
}

/// Returns how far `reader` is in its text.
fn position(reader: &Reader<&[u8]>) -> usize {
    usize::try_from(reader.buffer_position()).unwrap_or(usize::MAX)
}

/// Returns where the value of the attribute `wanted` is that the tag at `tag` of `text` has, without the quotes.
fn attribute_place(text: &str, tag: &Range<usize>, wanted: &str) -> Option<Range<usize>> {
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
