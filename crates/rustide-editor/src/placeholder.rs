//! The [`Placeholder`] type.

/// What is drawn in place of a character that cannot be seen: its code, such as `U+202E` (INVISCHAR-011).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placeholder {
    /// The character.
    character: char,
}

impl Placeholder {
    /// Creates the placeholder of `character`.
    pub(crate) const fn new(character: char) -> Self {
        Self { character }
    }

    /// Returns how many columns it takes, one for each letter of the code.
    pub const fn columns(self) -> usize {
        self.digits().saturating_add(2)
    }

    /// Returns the code.
    pub fn code(self) -> String {
        self.glyphs().collect()
    }

    /// Returns the letters of the code, one for each column.
    pub(crate) fn glyphs(self) -> impl Iterator<Item = char> {
        let code = u32::from(self.character);
        let digits = (0..self.digits()).rev().filter_map(move |place| {
            let shift = u32::try_from(place).ok()?.checked_mul(4)?;
            char::from_digit(code.checked_shr(shift)? & 0xF, 16)
        });
        ['U', '+'].into_iter().chain(digits.map(|digit| digit.to_ascii_uppercase()))
    }

    /// Returns how many digits the code has: at least four.
    const fn digits(self) -> usize {
        match self.character {
            '\0'..='\u{ffff}' => 4,
            '\u{10000}'..='\u{fffff}' => 5,
            '\u{100000}'..=char::MAX => 6,
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/placeholder.rs"]
mod tests;
