//! The [`LineSpacing`] type.

/// How much higher the rows of the editor are than the text needs (LINESPACE-001).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, serde::Serialize, serde::Deserialize)]
pub enum LineSpacing {
    /// As high as the text needs.
    #[default]
    #[serde(rename = "1.0")]
    Single,
    /// 1.15 times that.
    #[serde(rename = "1.15")]
    OneFifteen,
    /// One and a half times that.
    #[serde(rename = "1.5")]
    OneAndAHalf,
    /// Twice that.
    #[serde(rename = "2.0")]
    Double,
    /// Two and a half times that.
    #[serde(rename = "2.5")]
    TwoAndAHalf,
    /// Three times that.
    #[serde(rename = "3.0")]
    Triple,
}

impl LineSpacing {
    /// Returns the height of a row in hundredths of the height that the text needs.
    pub const fn percent(self) -> u16 {
        match self {
            Self::Single => 100,
            Self::OneFifteen => 115,
            Self::OneAndAHalf => 150,
            Self::Double => 200,
            Self::TwoAndAHalf => 250,
            Self::Triple => 300,
        }
    }

    /// Returns by what the height that the text needs is multiplied.
    pub fn factor(self) -> f32 {
        f32::from(self.percent()) / 100.0
    }
}

#[cfg(test)]
#[path = "../tests/unit/line_spacing.rs"]
mod tests;
