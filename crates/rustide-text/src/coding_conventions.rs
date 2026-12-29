//! The [`CodingConventions`] type.

use crate::{FinalLineBreak, LineEnding, TextEncoding, TextTidying};

/// The number of the code page that stands for the charset `latin1`, which has all its letters (CONVENTION-051).
const LATIN1_CODE_PAGE: u32 = 1252;

/// The most columns that a level of indentation or a tab can have (CONVENTION-031).
const MOST_COLUMNS: usize = 64;

/// What the convention files of a project say about one document, as far as the editor has a behavior for it (specs/editor/coding-conventions.md).
///
/// The default says nothing. [`crate::ConventionFile::apply_to`] adds what one file says, from the one farthest away to the nearest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CodingConventions {
    /// `indent_style`.
    indent_style: Option<IndentStyle>,
    /// `indent_size`.
    indent_size: Option<IndentSize>,
    /// `tab_width`.
    tab_width: Option<usize>,
    /// `end_of_line`.
    line_ending: Option<LineEnding>,
    /// `charset`.
    encoding: Option<TextEncoding>,
    /// `trim_trailing_whitespace`.
    trims_trailing_white_space: Option<bool>,
    /// `insert_final_newline`.
    has_final_line_break: Option<bool>,
}

/// What a document is indented with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IndentStyle {
    /// With spaces.
    Space,
    /// With tab characters.
    Tab,
}

/// How wide a level of indentation is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum IndentSize {
    /// This many columns.
    Columns(usize),
    /// As many as a tab spans.
    TabWidth,
}

impl CodingConventions {
    /// Returns whether the pair called `name`, in small letters, is one of those that the editor has a behavior for.
    pub(crate) fn is_known(name: &str) -> bool {
        matches!(name, "indent_style" | "indent_size" | "tab_width" | "end_of_line" | "charset" | "trim_trailing_whitespace" | "insert_final_newline")
    }

    /// Takes over the pair `name = value`, whose name is in small letters, in place of what was said before for that name. `unset` and every value that is not
    /// known take that back (CONVENTION-013).
    pub(crate) fn set(&mut self, name: &str, value: &str) {
        let known = value.to_ascii_lowercase();
        match name {
            "indent_style" => self.indent_style = indent_style_of(&known),
            "indent_size" if known == "tab" => self.indent_size = Some(IndentSize::TabWidth),
            "indent_size" => self.indent_size = columns_of(&known).map(IndentSize::Columns),
            "tab_width" => self.tab_width = columns_of(&known),
            "end_of_line" => self.line_ending = line_ending_of(&known),
            "charset" => self.encoding = encoding_of(&known),
            "trim_trailing_whitespace" => self.trims_trailing_white_space = known.parse().ok(),
            "insert_final_newline" => self.has_final_line_break = known.parse().ok(),
            _ => {}
        }
    }

    /// Returns what the document is indented with (CONVENTION-030).
    pub const fn indent_style(&self) -> Option<IndentStyle> {
        self.indent_style
    }

    /// Returns how many columns a level of indentation is (CONVENTION-031).
    pub fn indent_size(&self) -> Option<usize> {
        match self.indent_size {
            Some(IndentSize::Columns(columns)) => Some(columns),
            Some(IndentSize::TabWidth) => self.tab_width,
            None => self.tab_width.filter(|_| self.indent_style == Some(IndentStyle::Tab)),
        }
    }

    /// Returns how many columns a tab spans (CONVENTION-031).
    pub fn tab_size(&self) -> Option<usize> {
        self.tab_width.or_else(|| self.indent_size())
    }

    /// Returns the kind of line breaks that are typed (CONVENTION-032).
    pub const fn line_ending(&self) -> Option<LineEnding> {
        self.line_ending
    }

    /// Returns the encoding of a file that had none so far (CONVENTION-050).
    pub const fn encoding(&self) -> Option<TextEncoding> {
        self.encoding
    }

    /// Returns what saving the document does to its text, whose new line breaks are `line_ending`, or `None` when it does nothing (CONVENTION-040,
    /// CONVENTION-041).
    pub fn tidying(&self, line_ending: LineEnding) -> Option<TextTidying> {
        let trims_trailing_white_space = self.trims_trailing_white_space == Some(true);
        let final_line_break = self.has_final_line_break.map(|is_wanted| if is_wanted { FinalLineBreak::Present(line_ending) } else { FinalLineBreak::Absent });
        (trims_trailing_white_space || final_line_break.is_some()).then_some(TextTidying { trims_trailing_white_space, final_line_break })
    }

    /// Returns the conventions there are, by their names in the files and with their values as a file has them (CONVENTION-080).
    pub fn pairs(&self) -> Vec<(&'static str, String)> {
        let indent_style = self.indent_style.map(|style| match style {
            IndentStyle::Space => "space".to_owned(),
            IndentStyle::Tab => "tab".to_owned(),
        });
        let indent_size = self.indent_size.map(|size| match size {
            IndentSize::Columns(columns) => columns.to_string(),
            IndentSize::TabWidth => "tab".to_owned(),
        });
        let charset = self.encoding.map(|encoding| match encoding {
            TextEncoding::Utf8 => "utf-8".to_owned(),
            TextEncoding::Utf8WithByteOrderMark => "utf-8-bom".to_owned(),
            TextEncoding::Utf16LittleEndian => "utf-16le".to_owned(),
            TextEncoding::Utf16BigEndian => "utf-16be".to_owned(),
            TextEncoding::CodePage(_) => "latin1".to_owned(),
        });
        let pairs = [
            ("indent_style", indent_style),
            ("indent_size", indent_size),
            ("tab_width", self.tab_width.map(|columns| columns.to_string())),
            ("end_of_line", self.line_ending.map(|line_ending| line_ending.name().to_lowercase())),
            ("charset", charset),
            ("trim_trailing_whitespace", self.trims_trailing_white_space.map(|trims| trims.to_string())),
            ("insert_final_newline", self.has_final_line_break.map(|is_wanted| is_wanted.to_string())),
        ];
        pairs.into_iter().filter_map(|(name, value)| Some((name, value?))).collect()
    }
}

/// Returns the style that `value` names.
fn indent_style_of(value: &str) -> Option<IndentStyle> {
    match value {
        "space" => Some(IndentStyle::Space),
        "tab" => Some(IndentStyle::Tab),
        _ => None,
    }
}

/// Returns the number of columns that `value` is.
fn columns_of(value: &str) -> Option<usize> {
    value.parse().ok().filter(|columns| (1..=MOST_COLUMNS).contains(columns))
}

/// Returns the line ending that `value` names.
fn line_ending_of(value: &str) -> Option<LineEnding> {
    match value {
        "lf" => Some(LineEnding::LineFeed),
        "crlf" => Some(LineEnding::CarriageReturnLineFeed),
        "cr" => Some(LineEnding::CarriageReturn),
        _ => None,
    }
}

/// Returns the encoding that `value` names.
fn encoding_of(value: &str) -> Option<TextEncoding> {
    match value {
        "utf-8" => Some(TextEncoding::Utf8),
        "utf-8-bom" => Some(TextEncoding::Utf8WithByteOrderMark),
        "utf-16le" => Some(TextEncoding::Utf16LittleEndian),
        "utf-16be" => Some(TextEncoding::Utf16BigEndian),
        "latin1" => Some(TextEncoding::of_code_page(LATIN1_CODE_PAGE)),
        _ => None,
    }
}

#[cfg(test)]
#[path = "../tests/unit/coding_conventions.rs"]
mod tests;
