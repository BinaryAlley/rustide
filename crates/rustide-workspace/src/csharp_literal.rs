//! Values as the debugger shows them, turned into literals of C#, and the other way round (EXPREAD-013).

use std::{iter::Peekable, str::Chars};

/// The longest text of the debugger, in bytes, that becomes a literal. The debugger is given no text that is longer than 65,536 characters.
const LONGEST_TEXT: usize = 4 * 65_536;

/// The most digits of a `decimal`, with the sign and the point.
const LONGEST_DECIMAL: usize = 31;

/// Returns the literal of C# that has exactly the value that the debugger shows as `text` and the type that it calls `type_name`; `None` when there is none.
///
/// The debugger shows a `double` with 16 digits and a `float` with 8, so several numbers can look the same. Such a one becomes no literal, because C# would go
/// on with another number than the literal has (EXPREAD-003).
pub(crate) fn literal_of(text: &str, type_name: Option<&str>) -> Option<String> {
    if text == "null" {
        return Some(text.to_owned());
    }
    if text.len() > LONGEST_TEXT {
        return None;
    }
    match type_name? {
        "bool" => matches!(text, "true" | "false").then(|| text.to_owned()),
        // The debugger takes the digits of the lowest number for a `uint`, and so the whole for a `long`.
        "int" => {
            text.parse().ok().map(|number: i32| if number == i32::MIN { format!("({}-1)", number.saturating_add(1)) } else { signed(&number.to_string()) })
        }
        "uint" => text.parse::<u32>().ok().map(|number| format!("{number}U")),
        // The debugger takes the digits of the lowest number for a `ulong`, to which it applies no sign.
        "long" => {
            text.parse().ok().map(|number: i64| if number == i64::MIN { format!("({}L-1L)", number.saturating_add(1)) } else { signed(&format!("{number}L")) })
        }
        "ulong" => text.parse::<u64>().ok().map(|number| format!("{number}UL")),
        "float" => {
            let number = text.parse::<f32>().ok().filter(|number| number.is_finite())?;
            let shown = |other: f32| format!("{other:.7e}");
            let is_alone = ![number.next_up(), number.next_down()].into_iter().any(|other| shown(other) == shown(number));
            is_alone.then(|| signed(&format!("{number:E}F")))
        }
        "double" => {
            let number = text.parse::<f64>().ok().filter(|number| number.is_finite())?;
            let shown = |other: f64| format!("{other:.15e}");
            let is_alone = ![number.next_up(), number.next_down()].into_iter().any(|other| shown(other) == shown(number));
            is_alone.then(|| signed(&format!("{number:E}D")))
        }
        "decimal" => is_decimal(text).then(|| signed(&format!("{text}M"))),
        "char" => {
            let code = text.split_once(' ')?.0.parse::<u16>().ok()?;
            char::from_u32(u32::from(code)).map(|character| format!("'{}'", escape_of(u32::from(character))))
        }
        "string" => text_of(text).map(|content| quoted(&content)),
        _ => None,
    }
}

/// Returns how many elements the array has that the debugger shows as `text`, such as `{int[4]}` or `{int[2, 3]}`; `None` when it shows no array.
pub(crate) fn array_length(text: &str) -> Option<u64> {
    let shown = text.strip_prefix('{')?.strip_suffix('}')?;
    // The brackets in type arguments are those of other arrays.
    let mut depth = 0_u32;
    for (offset, character) in shown.char_indices() {
        match character {
            '<' => depth = depth.checked_add(1)?,
            '>' => depth = depth.checked_sub(1)?,
            '[' if depth == 0 => {
                let (_, behind) = shown.split_at_checked(offset)?;
                let (lengths, _) = behind.strip_prefix('[')?.split_once(']')?;
                return lengths.split(',').try_fold(1_u64, |product, length| product.checked_mul(length.trim().parse().ok()?));
            }
            _ => {}
        }
    }
    None
}

/// Returns the constant `value`, a literal of C# whose type is `type_name`, as the debugger shows such a value.
pub(crate) fn shown_constant(value: &str, type_name: Option<&str>) -> String {
    match type_name {
        Some("char") => match unescaped(value, '\'').as_deref().map(|content| content.encode_utf16().collect::<Vec<u16>>()).as_deref() {
            Some([code]) => format!("{code} {value}"),
            _ => value.to_owned(),
        },
        Some("uint" | "long" | "ulong" | "decimal") => without_suffix(value).to_owned(),
        Some("float" | "double") => {
            let number = without_suffix(value);
            number.strip_suffix(".0").unwrap_or(number).replace('E', "e")
        }
        _ => value.to_owned(),
    }
}

/// Returns the text that the debugger shows as `shown`, in quotation marks and with escapes; `None` when it is not shown so, such as `null`.
pub(crate) fn text_of(shown: &str) -> Option<String> {
    unescaped(shown, '"')
}

/// Returns what is between the quotation marks `quote` around `literal`, without escapes; `None` when that is no whole literal.
fn unescaped(literal: &str, quote: char) -> Option<String> {
    let mut rest = literal.strip_prefix(quote)?.strip_suffix(quote)?.chars().peekable();
    let mut content = String::new();
    while let Some(character) = rest.next() {
        if character == quote {
            return None;
        }
        content.push(if character == '\\' { escaped(&mut rest)? } else { character });
    }
    Some(content)
}

/// Returns the character that the escape stands for whose backslash was just taken from `rest`, and takes the rest of it.
fn escaped(rest: &mut Peekable<Chars<'_>>) -> Option<char> {
    Some(match rest.next()? {
        '\\' => '\\',
        '"' => '"',
        '\'' => '\'',
        '0' => '\0',
        'a' => '\u{7}',
        'b' => '\u{8}',
        'f' => '\u{c}',
        'n' => '\n',
        'r' => '\r',
        't' => '\t',
        'v' => '\u{b}',
        'u' => {
            let mut code = 0_u32;
            for _ in 0..4 {
                code = (code << 4) | rest.next()?.to_digit(16)?;
            }
            char::from_u32(code)?
        }
        _ => return None,
    })
}

/// Returns `content` as a text literal, in which nothing can end the text or its line.
fn quoted(content: &str) -> String {
    let mut literal = String::with_capacity(content.len().saturating_add(2));
    literal.push('"');
    for character in content.chars() {
        match character {
            '"' | '\\' => literal.extend(['\\', character]),
            _ if character.is_control() || matches!(character, '\u{2028}' | '\u{2029}') => literal.push_str(&escape_of(u32::from(character))),
            _ => literal.push(character),
        }
    }
    literal.push('"');
    literal
}

/// Returns the escape of C# for the character `code`, which is below 65,536.
fn escape_of(code: u32) -> String {
    format!("\\u{code:04x}")
}

/// Returns `number` in brackets when it has a sign, which could go together with what stands in front of it otherwise.
pub(crate) fn signed(number: &str) -> String {
    if number.starts_with('-') { format!("({number})") } else { number.to_owned() }
}

/// Returns `literal`, a number, without the letters that tell its type.
fn without_suffix(literal: &str) -> &str {
    literal.trim_end_matches(['U', 'L', 'M', 'F', 'D'])
}

/// Returns whether `text` is a `decimal` as the debugger shows it: digits, with a point between them and a sign in front at most.
fn is_decimal(text: &str) -> bool {
    let digits = text.strip_prefix('-').unwrap_or(text);
    let (whole, fraction) = digits.split_once('.').unwrap_or((digits, "0"));
    text.len() <= LONGEST_DECIMAL && [whole, fraction].into_iter().all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()))
}

#[cfg(test)]
#[path = "../tests/unit/csharp_literal.rs"]
mod tests;
