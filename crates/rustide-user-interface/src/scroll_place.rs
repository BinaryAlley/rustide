//! The [`ScrollPlace`] type.

/// How far a [`crate::TextSurface`] is scrolled. Only the surface it came from can use it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrollPlace {
    /// How many rows it is scrolled down.
    rows: f32,
    /// How many columns it is scrolled to the right.
    columns: f32,
}

impl ScrollPlace {
    /// Creates the place `rows` rows down and `columns` columns to the right.
    pub const fn new(rows: f32, columns: f32) -> Self {
        Self { rows, columns }
    }

    /// Returns how many rows the surface is scrolled down.
    pub const fn rows(self) -> f32 {
        self.rows
    }

    /// Returns how many columns the surface is scrolled to the right.
    pub const fn columns(self) -> f32 {
        self.columns
    }
}
