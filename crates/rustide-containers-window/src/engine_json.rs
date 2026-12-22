//! Reading the JSON that the client of a container engine prints, none of which is trusted (CONTAINERS-112).

use std::mem;

use serde_json::{Map, Value};

use crate::error::EngineError;

/// How deep JSON may be nested to be read.
pub(crate) const DEPTH_LIMIT: usize = 64;

/// Returns the value that `text` is as JSON, or `None` when it is no JSON or is nested deeper than [`DEPTH_LIMIT`].
pub(crate) fn parse_value(text: &str) -> Option<Value> {
    if !is_shallow(text) {
        return None;
    }
    serde_json::from_str(text).ok()
}

/// Returns the objects that the client printed as `output`: one on each line, or all in one list. Bytes that are no UTF-8 are replaced, and what is no object
/// is left out.
///
/// # Errors
///
/// Returns [`EngineError::NotUnderstood`] when the output has lines and nothing in it is an object.
pub(crate) fn parse_objects(output: &[u8]) -> Result<Vec<Map<String, Value>>, EngineError> {
    let text = String::from_utf8_lossy(output);
    let text = text.trim();
    let values: Vec<Value> = if text.starts_with('[') {
        match parse_value(text) {
            Some(Value::Array(values)) if values.is_empty() => return Ok(Vec::new()),
            Some(Value::Array(values)) => values,
            Some(_) | None => return Err(EngineError::NotUnderstood),
        }
    } else {
        text.lines().filter_map(|line| parse_value(line.trim())).collect()
    };
    let objects: Vec<Map<String, Value>> = values
        .into_iter()
        .filter_map(|value| match value {
            Value::Object(object) => Some(object),
            Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) | Value::Array(_) => None,
        })
        .collect();
    if objects.is_empty() && !text.is_empty() { Err(EngineError::NotUnderstood) } else { Ok(objects) }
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

/// Returns whether the lists and objects of the JSON `text` are nested at most [`DEPTH_LIMIT`] deep. Brackets inside a text of the JSON do not count.
fn is_shallow(text: &str) -> bool {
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
                if depth > DEPTH_LIMIT {
                    return false;
                }
            }
            b']' | b'}' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    true
}

#[cfg(test)]
#[path = "../tests/unit/engine_json.rs"]
mod tests;
