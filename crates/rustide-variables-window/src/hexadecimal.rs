//! Showing whole numbers in hexadecimal (VARIABLES-066).

/// Returns `value`, as the debugger writes a value of the type `type_name`, in hexadecimal with as many digits as the type has. It is `None` for what is no
/// whole number and no character, and for a text that is none of its type.
pub(crate) fn in_hexadecimal(value: &str, type_name: &str) -> Option<String> {
    let converted = match type_name {
        "sbyte" => format!("{:#04x}", value.parse::<i8>().ok()?),
        "byte" => format!("{:#04x}", value.parse::<u8>().ok()?),
        "short" => format!("{:#06x}", value.parse::<i16>().ok()?),
        "ushort" => format!("{:#06x}", value.parse::<u16>().ok()?),
        "int" => format!("{:#010x}", value.parse::<i32>().ok()?),
        "uint" => format!("{:#010x}", value.parse::<u32>().ok()?),
        "long" => format!("{:#018x}", value.parse::<i64>().ok()?),
        "ulong" => format!("{:#018x}", value.parse::<u64>().ok()?),
        // The debugger writes the number of the character and then the character.
        "char" => {
            let (number, character) = value.split_once(' ')?;
            format!("{:#06x} {character}", number.parse::<u16>().ok()?)
        }
        _ => return None,
    };
    Some(converted)
}

#[cfg(test)]
#[path = "../tests/unit/hexadecimal.rs"]
mod tests;
