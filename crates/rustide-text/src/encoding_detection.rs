//! The [`EncodingDetection`] type.

use std::path::Path;

use crate::{CodePage, DecodedText, TextEncoding, TextError};

/// The extensions of files in formats that are always UTF-8 (ENCODING-021): JSON, and the solutions that are not XML.
const UTF8_EXTENSIONS: [&str; 5] = ["json", "jsonc", "jsonl", "sln", "slnf"];

/// The extensions of XML files, whose declaration says the encoding, and which are UTF-8 without one (ENCODING-021). Those of projects end with
/// [`PROJECT_EXTENSION_END`].
const XML_EXTENSIONS: [&str; 20] = [
    "axaml",
    "config",
    "manifest",
    "nuspec",
    "props",
    "pubxml",
    "resx",
    "ruleset",
    "runsettings",
    "slnx",
    "svg",
    "targets",
    "user",
    "vsixmanifest",
    "xaml",
    "xml",
    "xsd",
    "xsl",
    "xslt",
    "wsdl",
];

/// What the extension of every kind of project ends with.
const PROJECT_EXTENSION_END: &str = "proj";

/// What an XML declaration begins with.
const XML_DECLARATION_START: &[u8] = b"<?xml";

/// How many bytes of a file are looked at for the end of its XML declaration.
const LONGEST_XML_DECLARATION: usize = 1024;

/// How the encoding of a file is found that does not say it with a signature (ENCODING-001 to ENCODING-005).
///
/// The default takes every file as UTF-8 and refuses the others.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct EncodingDetection {
    /// The encoding that the operating system is set up for: UTF-8 or a code page.
    system: TextEncoding,
    /// Whether a file whose bytes are valid UTF-8 is taken as UTF-8, whatever the system has.
    detects_utf8: bool,
}

impl Default for EncodingDetection {
    fn default() -> Self {
        Self::new(TextEncoding::Utf8, true)
    }
}

impl EncodingDetection {
    /// Creates the detection for an operating system with the encoding `system`, from [`TextEncoding::of_code_page`]. With `detects_utf8` a file is looked at
    /// to find out whether it is UTF-8.
    pub const fn new(system: TextEncoding, detects_utf8: bool) -> Self {
        Self { system, detects_utf8 }
    }

    /// Returns the detection with the other choice about UTF-8.
    #[must_use]
    pub const fn switched(self) -> Self {
        Self { detects_utf8: !self.detects_utf8, ..self }
    }

    /// Returns the detection for the file at `path`, which holds `bytes`. When its format says what its encoding is, that counts and not the encoding of the
    /// system: JSON is UTF-8, and XML is what its declaration says, or UTF-8 (ENCODING-021).
    #[must_use]
    pub fn for_file(self, path: &Path, bytes: &[u8]) -> Self {
        let extension = path.extension().unwrap_or_default().to_string_lossy().to_ascii_lowercase();
        let is_xml = XML_EXTENSIONS.contains(&extension.as_str()) || extension.ends_with(PROJECT_EXTENSION_END) || bytes.starts_with(XML_DECLARATION_START);
        if is_xml {
            declared_code_page(bytes).map_or_else(Self::default, |code_page| Self::new(TextEncoding::CodePage(code_page), false))
        } else if UTF8_EXTENSIONS.contains(&extension.as_str()) {
            Self::default()
        } else {
            self
        }
    }

    /// Reads `bytes`, which are the whole file at `path`, as text, in the encoding that its format says, if it says one. A file that is not in it is read like
    /// any other, so that an old one with characters of a code page still opens (ENCODING-021).
    ///
    /// # Errors
    ///
    /// Returns what [`Self::decode`] returns for the encoding of the format, when the file cannot be read like any other either.
    pub fn decode_file(self, path: &Path, bytes: &[u8]) -> Result<DecodedText, TextError> {
        self.for_file(path, bytes).decode(bytes).or_else(|by_format| self.decode(bytes).map_err(|_| by_format))
    }

    /// Returns the encoding that a new file with `text` gets: UTF-8, with a signature when UTF-8 is not detected and the text has a character outside of ASCII
    /// (ENCODING-023).
    pub const fn encoding_of_new_file(self, text: &str) -> TextEncoding {
        if self.detects_utf8 || text.is_ascii() { TextEncoding::Utf8 } else { TextEncoding::Utf8WithByteOrderMark }
    }

    /// Returns whether a file that is written in `encoding` is found to have it when it is read again, whatever text it holds, so that writing it so does no
    /// harm (CONVENTION-051).
    pub fn finds(self, encoding: TextEncoding) -> bool {
        match encoding {
            TextEncoding::Utf8WithByteOrderMark | TextEncoding::Utf16LittleEndian | TextEncoding::Utf16BigEndian => true,
            TextEncoding::Utf8 => self.detects_utf8 || !matches!(self.system, TextEncoding::CodePage(_)),
            TextEncoding::CodePage(_) => encoding == self.system,
        }
    }

    /// Reads `bytes`, which are a whole file, as text. For a file with a name, [`Self::decode_file`] does it.
    ///
    /// # Errors
    ///
    /// Returns [`TextError::InvalidUtf8`], [`TextError::InvalidUtf16`] or [`TextError::NotInCodePage`] when they are not text in the encoding that was found.
    pub fn decode(self, bytes: &[u8]) -> Result<DecodedText, TextError> {
        if let Some(decoded) = TextEncoding::decode_signed(bytes) {
            return decoded;
        }
        let as_utf8 = || TextEncoding::decode_utf8(bytes);
        match self.system {
            // A file with a zero byte is most likely no text, and every byte would be a character in most code pages (ENCODING-005).
            TextEncoding::CodePage(code_page) if !bytes.contains(&0) => {
                let detected = if self.detects_utf8 { as_utf8().ok() } else { None };
                detected.map_or_else(|| Ok(DecodedText { text: code_page.decode(bytes)?, encoding: self.system }), Ok)
            }
            TextEncoding::CodePage(_)
            | TextEncoding::Utf8
            | TextEncoding::Utf8WithByteOrderMark
            | TextEncoding::Utf16LittleEndian
            | TextEncoding::Utf16BigEndian => as_utf8(),
        }
    }
}

/// Returns the encoding from before Unicode that the XML declaration at the start of `bytes` names, or `None` when it names UTF-8 or none that is known.
fn declared_code_page(bytes: &[u8]) -> Option<CodePage> {
    let start = bytes.get(..LONGEST_XML_DECLARATION.min(bytes.len()))?.strip_prefix(XML_DECLARATION_START)?;
    let text = String::from_utf8_lossy(start);
    let (declaration, _) = text.split_once("?>")?;
    let (_, after_name) = declaration.split_once("encoding")?;
    let value = after_name.trim_start().strip_prefix('=')?.trim_start();
    let quote = value.chars().next().filter(|character| matches!(character, '"' | '\''))?;
    CodePage::of_label(value.split(quote).nth(1)?)
}

#[cfg(test)]
#[path = "../tests/unit/encoding_detection.rs"]
mod tests;
