//! The [`TextLines`] type, and what the lines of an XML file are read and written with.

/// A text split into lines without their endings, with how it ends its lines and whether it ends with one. This is for changing the lines of a solution or
/// project file and writing them back the way the file was written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextLines<'text> {
    /// The lines, without `\r` or `\n`.
    lines: Vec<&'text str>,
    /// Whether the text writes `\r\n`.
    is_crlf: bool,
    /// Whether the text ends with a line ending.
    has_trailing_newline: bool,
}

impl<'text> TextLines<'text> {
    /// Splits `text`.
    pub fn of(text: &'text str) -> Self {
        let is_crlf = text.contains("\r\n");
        let has_trailing_newline = text.ends_with('\n');
        let mut lines: Vec<&str> = text.split('\n').map(|line| line.strip_suffix('\r').unwrap_or(line)).collect();
        if has_trailing_newline {
            lines.pop();
        }
        Self { lines, is_crlf, has_trailing_newline }
    }

    /// Returns the lines, without `\r` or `\n`.
    pub fn lines(&self) -> &[&'text str] {
        &self.lines
    }

    /// Returns copies of the lines, to change them.
    pub fn to_owned_lines(&self) -> Vec<String> {
        self.lines.iter().map(|line| (*line).to_owned()).collect()
    }

    /// Joins `lines` the way the original text was written.
    pub fn join(&self, lines: &[String]) -> String {
        let ending = if self.is_crlf { "\r\n" } else { "\n" };
        let mut joined = lines.join(ending);
        if self.has_trailing_newline {
            joined.push_str(ending);
        }
        joined
    }
}

/// Returns the indentation of `line`.
pub fn indent_of(line: &str) -> String {
    line.chars().take_while(|character| character.is_whitespace()).collect()
}

/// Returns the value of the attribute `name` in `line`, as it is written there, when the line holds one.
pub fn attribute_of(line: &str, name: &str) -> Option<String> {
    let marker = format!("{name}=\"");
    let start = line.find(&marker)?.saturating_add(marker.len());
    let rest = line.get(start..)?;
    let end = rest.find('"')?;
    rest.get(..end).map(str::to_owned)
}

/// Returns `text` for the text of an XML element, or for an attribute value when it has no quote.
pub fn escape_xml(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

#[cfg(test)]
#[path = "../tests/unit/text_lines.rs"]
mod tests;
