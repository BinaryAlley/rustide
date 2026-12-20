//! The [`LineEnding`] type.

/// The characters that end a line in a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LineEnding {
    /// A line feed, as Linux and macOS write.
    LineFeed,
    /// A carriage return and a line feed, as Windows writes.
    CarriageReturnLineFeed,
    /// A carriage return alone, as old Mac files have.
    CarriageReturn,
}

impl LineEnding {
    /// Returns the line ending that the operating system's own programs write, for new files.
    pub const fn of_system() -> Self {
        if cfg!(windows) { Self::CarriageReturnLineFeed } else { Self::LineFeed }
    }

    /// Returns the characters of this line ending.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::LineFeed => "\n",
            Self::CarriageReturnLineFeed => "\r\n",
            Self::CarriageReturn => "\r",
        }
    }

    /// Returns the short name editors show for it: `LF`, `CRLF` or `CR`.
    pub const fn name(self) -> &'static str {
        match self {
            Self::LineFeed => "LF",
            Self::CarriageReturnLineFeed => "CRLF",
            Self::CarriageReturn => "CR",
        }
    }

    /// Returns `text` with all its line breaks, of every kind, made this one.
    pub fn apply_to(self, text: &str) -> String {
        if !text.contains('\r') && self == Self::LineFeed {
            return text.to_owned();
        }
        text.replace("\r\n", "\n").replace('\r', "\n").replace('\n', self.as_str())
    }

    /// Returns the line ending of the first line of `text`, or `None` when it has a single line.
    pub fn detect(text: &str) -> Option<Self> {
        let position = text.find(['\n', '\r'])?;
        let rest = text.get(position..)?;
        Some(if rest.starts_with("\r\n") {
            Self::CarriageReturnLineFeed
        } else if rest.starts_with('\r') {
            Self::CarriageReturn
        } else {
            Self::LineFeed
        })
    }
}

#[cfg(test)]
#[path = "../tests/unit/line_ending.rs"]
mod tests;
