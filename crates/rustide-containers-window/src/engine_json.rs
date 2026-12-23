//! Reading the JSON that the client of a container engine prints, none of which is trusted (CONTAINERS-112).

use std::mem;

use serde_json::{Deserializer, Map, Value};

use crate::error::EngineError;

/// How deep JSON may be nested to be read.
pub(crate) const DEPTH_LIMIT: usize = 64;

/// A line of a listing: the object that it begins with, and what stands behind the object on the line, without the spaces around that.
pub(crate) type ObjectLine = (Map<String, Value>, String);

/// What was read of a JSON list.
struct ListItems<Thing> {
    /// What was made of its objects.
    things: Vec<Thing>,
    /// How many values of any kind were read of it.
    value_count: usize,
}

/// Returns the value that `text` is as JSON, or `None` when it is no JSON or is nested deeper than [`DEPTH_LIMIT`].
pub(crate) fn parse_value(text: &str) -> Option<Value> {
    if !is_shallow(text, DEPTH_LIMIT) {
        return None;
    }
    serde_json::from_str(text).ok()
}

/// Returns the first `limit` things that `read` makes of the objects that the client printed as `output`, each given with what stands behind it on its line,
/// without the spaces around that: one object at the beginning of each line, or all in one list, in which nothing stands behind an object. `read` leaves out
/// an object by returning `None`. Bytes that are no UTF-8 are replaced, and a line that does not begin with an object is left out. Output that begins like a
/// list and is none is read line by line. Nothing behind the last thing that is returned is looked at (CONTAINERS-114).
///
/// # Errors
///
/// Returns [`EngineError::NotUnderstood`] when the output has lines and nothing was made of any of them.
pub(crate) fn read_lines<Thing>(
    output: &[u8],
    limit: usize,
    mut read: impl FnMut(Map<String, Value>, &str) -> Option<Thing>,
) -> Result<Vec<Thing>, EngineError> {
    let text = String::from_utf8_lossy(output);
    let text = text.trim();
    let listed = text.strip_prefix('[').and_then(|items| read_list(items, limit, &mut read));
    let things = match listed {
        Some(ListItems { value_count: 0, .. }) => return Ok(Vec::new()),
        Some(ListItems { things, .. }) => things,
        None => text.lines().filter_map(|line| parse_line(line).and_then(|(object, behind)| read(object, &behind))).take(limit).collect(),
    };
    if things.is_empty() && !text.is_empty() { Err(EngineError::NotUnderstood) } else { Ok(things) }
}

/// Returns the objects that the client printed as `output`, each with what stands behind it on its line, as [`read_lines`] reads them.
///
/// # Errors
///
/// Returns [`EngineError::NotUnderstood`] when the output has lines and none of them begins with an object.
pub(crate) fn parse_lines(output: &[u8]) -> Result<Vec<ObjectLine>, EngineError> {
    read_lines(output, usize::MAX, |object, behind| Some((object, behind.to_owned())))
}

/// Returns the objects that the client printed as `output`: one on each line, or all in one list. Bytes that are no UTF-8 are replaced, and a line that is
/// no object, or that holds more than one, is left out.
///
/// # Errors
///
/// Returns [`EngineError::NotUnderstood`] when the output has lines and none of them is an object.
pub(crate) fn parse_objects(output: &[u8]) -> Result<Vec<Map<String, Value>>, EngineError> {
    let lines = parse_lines(output)?;
    let has_lines = !lines.is_empty();
    let objects: Vec<Map<String, Value>> = lines.into_iter().filter(|(_, behind)| behind.is_empty()).map(|(object, _)| object).collect();
    if objects.is_empty() && has_lines { Err(EngineError::NotUnderstood) } else { Ok(objects) }
}

/// Returns the text that `behind` begins with as JSON, or `None` when it begins with anything else. Nothing behind that text is read.
pub(crate) fn leading_text(behind: &str) -> Option<String> {
    Deserializer::from_str(behind).into_iter::<String>().next()?.ok()
}

/// Returns the text that `object` holds under the first of `names` that holds a text. A field of another type counts as absent.
pub(crate) fn text_of<'object>(object: &'object Map<String, Value>, names: &[&str]) -> Option<&'object str> {
    names.iter().find_map(|name| object.get(*name).and_then(Value::as_str))
}

/// Returns the lines of the JSON `text` indented by two spaces for each level, with its fields in their order and its values as they are written
/// (CONTAINERS-044). The text has to be JSON.
pub(crate) fn indented(text: &str) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    let mut depth = 0_usize;
    let mut characters = text.chars().peekable();
    while let Some(character) = characters.next() {
        match character {
            '"' => {
                line.push(character);
                while let Some(inside) = characters.next() {
                    line.push(inside);
                    match inside {
                        '\\' => line.extend(characters.next()),
                        '"' => break,
                        _ => {}
                    }
                }
            }
            '{' | '[' => {
                line.push(character);
                while characters.next_if(|next| next.is_whitespace()).is_some() {}
                if let Some(closing) = characters.next_if(|next| matches!(next, '}' | ']')) {
                    line.push(closing);
                } else {
                    depth += 1;
                    start_line(&mut lines, &mut line, depth);
                }
            }
            '}' | ']' => {
                depth = depth.saturating_sub(1);
                start_line(&mut lines, &mut line, depth);
                line.push(character);
            }
            ',' => {
                line.push(character);
                start_line(&mut lines, &mut line, depth);
            }
            ':' => line.push_str(": "),
            _ if character.is_whitespace() => {}
            _ => line.push(character),
        }
    }
    if !line.trim().is_empty() {
        lines.push(line);
    }
    lines
}

/// Ends `line`, which goes to `lines`, and starts the next one at `depth`.
fn start_line(lines: &mut Vec<String>, line: &mut String, depth: usize) {
    lines.push(mem::replace(line, "  ".repeat(depth)));
}

/// Returns whether the lists and objects of the JSON `text` are nested at most `limit` deep. Brackets inside a text of the JSON do not count.
fn is_shallow(text: &str, limit: usize) -> bool {
    let mut depth = 0_usize;
    let mut bytes = text.bytes();
    while let Some(byte) = bytes.next() {
        match byte {
            b'"' => {
                while let Some(inside) = bytes.next() {
                    match inside {
                        b'\\' => {
                            let _escaped: Option<u8> = bytes.next();
                        }
                        b'"' => break,
                        _ => {}
                    }
                }
            }
            b'[' | b'{' => {
                depth += 1;
                if depth > limit {
                    return false;
                }
            }
            b']' | b'}' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    true
}

/// Returns the object that `line` begins with, when it is nested at most [`DEPTH_LIMIT`] deep, and what stands behind it on the line.
fn parse_line(line: &str) -> Option<ObjectLine> {
    let line = line.trim();
    let mut values = Deserializer::from_str(line).into_iter::<Value>();
    let Some(Ok(Value::Object(object))) = values.next() else { return None };
    let (written, behind) = line.split_at_checked(values.byte_offset())?;
    is_shallow(written, DEPTH_LIMIT).then(|| (object, behind.trim().to_owned()))
}

/// Returns the first `limit` things that `read` makes of the objects in the JSON list whose text behind its first bracket is `items`, one value after the
/// other. Returns `None` when that is no list, or is nested deeper than [`DEPTH_LIMIT`], as far as it was read.
fn read_list<Thing>(items: &str, limit: usize, read: &mut impl FnMut(Map<String, Value>, &str) -> Option<Thing>) -> Option<ListItems<Thing>> {
    let mut found = ListItems { things: Vec::new(), value_count: 0 };
    if let Some(behind) = items.trim_start().strip_prefix(']') {
        return behind.is_empty().then_some(found);
    }
    let mut rest = items;
    loop {
        let mut values = Deserializer::from_str(rest).into_iter::<Value>();
        let value = values.next()?.ok()?;
        let (written, behind) = rest.split_at_checked(values.byte_offset())?;
        // The list itself is the first level.
        if !is_shallow(written, DEPTH_LIMIT - 1) {
            return None;
        }
        found.value_count += 1;
        if let Value::Object(object) = value {
            found.things.extend(read(object, ""));
        }
        if found.things.len() >= limit {
            return Some(found);
        }
        let behind = behind.trim_start();
        match behind.strip_prefix(',') {
            Some(next) => rest = next,
            None => return (behind == "]").then_some(found),
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/engine_json.rs"]
mod tests;
