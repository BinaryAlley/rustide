//! Turning shortcut texts into keystrokes.

use rustide_platform::break_key_name;

/// The key names shortcut texts use that differ from the keystroke names, as (shortcut text, keystroke).
const KEY_NAMES: [(&str, &str); 20] = [
    ("Left Arrow", "left"),
    ("Right Arrow", "right"),
    ("Up Arrow", "up"),
    ("Down Arrow", "down"),
    ("Del", "delete"),
    ("Delete", "delete"),
    ("Esc", "escape"),
    ("Enter", "enter"),
    ("Tab", "tab"),
    ("Space", "space"),
    ("Home", "home"),
    ("End", "end"),
    ("Backspace", "backspace"),
    ("Bkspce", "backspace"),
    ("Page Up", "pageup"),
    ("Page Down", "pagedown"),
    ("PgUp", "pageup"),
    ("PgDn", "pagedown"),
    ("Ins", "insert"),
    ("Break", break_key_name()),
];

/// The modifier names of shortcut texts and their keystroke names.
const MODIFIERS: [(&str, &str); 4] = [("Ctrl", "ctrl"), ("Shift", "shift"), ("Alt", "alt"), ("Win", "cmd")];

/// Returns the keystrokes of the shortcut text `shortcut`, such as `ctrl-shift-o` for `Ctrl+Shift+O` and `ctrl-[ s`
/// for `Ctrl+[, S`, or `None` when the text is not a shortcut. Each chord is modifiers then one key, joined by `+`;
/// chords are separated by `, `.
pub fn shortcut_keystrokes(shortcut: &str) -> Option<String> {
    let chords: Option<Vec<String>> = shortcut.split(", ").map(chord_keystroke).collect();
    chords.filter(|chords| !chords.is_empty()).map(|chords| chords.join(" "))
}

/// Returns the keystroke of one chord, such as `ctrl-left` for `Ctrl+Left Arrow`.
fn chord_keystroke(chord: &str) -> Option<String> {
    let mut parts: Vec<&str> = Vec::new();
    let mut rest = chord;
    while let Some((modifier, keystroke)) =
        MODIFIERS.iter().find_map(|(name, keystroke)| rest.strip_prefix(name).and_then(|after| after.strip_prefix('+')).map(|after| (after, *keystroke)))
    {
        parts.push(keystroke);
        rest = modifier;
    }
    let key = key_keystroke(rest)?;
    let mut keystroke = parts.join("-");
    if !keystroke.is_empty() {
        keystroke.push('-');
    }
    keystroke.push_str(&key);
    Some(keystroke)
}

/// Returns the keystroke name of the key `key`: a named key, a function key, or one printable character.
fn key_keystroke(key: &str) -> Option<String> {
    if let Some((_, name)) = KEY_NAMES.iter().find(|(text, _)| *text == key) {
        return Some((*name).to_owned());
    }
    let is_function_key =
        key.len() >= 2 && key.starts_with('F') && key.get(1..).is_some_and(|number| number.parse::<u8>().is_ok_and(|value| (1..=24).contains(&value)));
    if is_function_key {
        return Some(key.to_lowercase());
    }
    let mut characters = key.chars();
    match (characters.next(), characters.next()) {
        (Some(character), None) if !character.is_whitespace() => Some(character.to_lowercase().collect()),
        _ => None,
    }
}

#[cfg(test)]
#[path = "../tests/unit/shortcut_keystrokes.rs"]
mod tests;
