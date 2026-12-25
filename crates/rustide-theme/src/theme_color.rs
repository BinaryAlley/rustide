//! The [`ThemeColor`] type.

/// A color, as red, green, blue and alpha, eight bits each.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ThemeColor(u32);

impl ThemeColor {
    /// No color at all: what is painted in it cannot be seen.
    pub const TRANSPARENT: Self = Self::rgba(0, 0, 0, 0);

    /// Creates an opaque color from its red, green and blue channels.
    pub const fn rgb(red: u8, green: u8, blue: u8) -> Self {
        Self(u32::from_be_bytes([red, green, blue, 0xFF]))
    }

    /// Creates a color from its red, green, blue and alpha channels.
    pub const fn rgba(red: u8, green: u8, blue: u8, alpha: u8) -> Self {
        Self(u32::from_be_bytes([red, green, blue, alpha]))
    }

    /// Returns the color as `0xRRGGBBAA`.
    pub const fn to_rgba(self) -> u32 {
        self.0
    }

    /// Returns the color seen through as much more as `opacity` says, from 0 for nothing left of it to 255 for the color as it is.
    #[must_use]
    pub const fn faded(self, opacity: u8) -> Self {
        let [red, green, blue, alpha] = self.0.to_be_bytes();
        // Rounded to the nearest; the product of two bytes over 255 is a byte again.
        let [_, _, _, faded] = ((u32::from_be_bytes([0, 0, 0, alpha]) * u32::from_be_bytes([0, 0, 0, opacity]) + 127) / 255).to_be_bytes();
        Self::rgba(red, green, blue, faded)
    }

    /// Returns the color's brightness: the mean of its red, green and blue channels, from 0 to 255.
    pub const fn brightness(self) -> u32 {
        (((self.0 >> 24) & 0xFF) + ((self.0 >> 16) & 0xFF) + ((self.0 >> 8) & 0xFF)) / 3
    }
}

#[cfg(test)]
#[path = "../tests/unit/theme_color.rs"]
mod tests;
