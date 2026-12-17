//! The [`LogicalPixels`] type.

/// A length on screen in logical pixels: physical pixels at 100% display scaling.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd, Default)]
pub struct LogicalPixels(f32);

impl LogicalPixels {
    /// Creates a length of `pixels` logical pixels.
    pub const fn new(pixels: f32) -> Self {
        Self(pixels)
    }

    /// Returns the length in logical pixels.
    pub const fn get(self) -> f32 {
        self.0
    }
}

#[cfg(test)]
#[path = "../tests/unit/logical_pixels.rs"]
mod tests;
