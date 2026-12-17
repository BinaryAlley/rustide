//! The parts of a documentation comment's XML (SYNTAX-031, SYNTAX-032, SYNTAX-034): attribute names, quotes and values,
//! and CDATA content stand out from the rest, which is all one color.

use std::ops::Range;

use rustide_syntax::Classification;

/// Returns the parts of the documentation comment `text` that are not plain documentation comment, in order: each
/// attribute's name and quoted value as attribute, and CDATA content.
pub(crate) fn markup_ranges(text: &str) -> Vec<(Range<usize>, Classification)> {
    let mut ranges = Vec::new();
    let mut position = 0_usize;
    while let Some(found) = text.get(position..).and_then(|rest| rest.find('<')) {
        let tag_start = position.saturating_add(found);
        let rest = text.get(tag_start..).unwrap_or_default();
        if let Some(content) = rest.strip_prefix("<![CDATA[") {
            let content_start = tag_start.saturating_add("<![CDATA[".len());
            let content_length = content.find("]]>").unwrap_or(content.len());
            ranges.push((content_start..content_start.saturating_add(content_length), Classification::COMMENT_DOCUMENTATION_CDATA));
            position = content_start.saturating_add(content_length);
            continue;
        }
        if rest.starts_with("<!--") {
            position = rest.find("-->").map_or(text.len(), |end| tag_start.saturating_add(end).saturating_add(3));
            continue;
        }
        let tag_length = rest.find('>').unwrap_or(rest.len());
        attribute_ranges(text, tag_start..tag_start.saturating_add(tag_length), &mut ranges);
        position = tag_start.saturating_add(tag_length).max(tag_start.saturating_add(1));
    }
    ranges
}

/// Adds the attribute names and quoted values of the tag at `tag` in `text` to `ranges`.
fn attribute_ranges(text: &str, tag: Range<usize>, ranges: &mut Vec<(Range<usize>, Classification)>) {
    let tag_text = text.get(tag.clone()).unwrap_or_default();
    let name_end = tag_text.find(char::is_whitespace).unwrap_or(tag_text.len());
    let mut position = name_end;
    while let Some(equals) = tag_text.get(position..).and_then(|rest| rest.find('=')) {
        let equals_at = position.saturating_add(equals);
        let before = tag_text.get(..equals_at).unwrap_or_default().trim_end();
        let name_start = before.rfind(char::is_whitespace).map_or(0, |space| space.saturating_add(1));
        if name_start < before.len() {
            ranges.push((tag.start.saturating_add(name_start)..tag.start.saturating_add(before.len()), Classification::COMMENT_DOCUMENTATION_ATTRIBUTE));
        }
        let after = tag_text.get(equals_at.saturating_add(1)..).unwrap_or_default();
        let value_start = equals_at.saturating_add(1).saturating_add(after.len().saturating_sub(after.trim_start().len()));
        let quote = tag_text.get(value_start..).and_then(|value| value.chars().next()).filter(|quote| matches!(quote, '"' | '\''));
        let Some(quote) = quote else {
            position = equals_at.saturating_add(1);
            continue;
        };
        let closing = tag_text.get(value_start.saturating_add(1)..).and_then(|value| value.find(quote));
        let value_end = closing.map_or(tag_text.len(), |closing| value_start.saturating_add(1).saturating_add(closing).saturating_add(1));
        ranges.push((tag.start.saturating_add(value_start)..tag.start.saturating_add(value_end), Classification::COMMENT_DOCUMENTATION_ATTRIBUTE));
        position = value_end;
    }
}

#[cfg(test)]
#[path = "../tests/unit/documentation_markup.rs"]
mod tests;
