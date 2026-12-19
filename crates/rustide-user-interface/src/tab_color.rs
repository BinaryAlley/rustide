//! The [`TabColor`] type.

use std::path::Path;

use rustide_theme::{ThemeColor, ThemeColors};

/// The color of a document's tab (DOCWELL-013), one of those a theme has for it (THEMEDARK-290).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum TabColor {
    /// The color of solutions and project files.
    Lavender,
    /// The color of JavaScript.
    Gold,
    /// The color of Razor.
    Cyan,
    /// The color of configuration files such as YAML.
    Burgundy,
    /// The color of XAML.
    Green,
    /// The color of XML.
    Brown,
    /// The color of TypeScript.
    RoyalBlue,
    /// The color of HTML.
    Pumpkin,
    /// The color of plain text, and of files without an extension.
    Gray,
    /// The color of JSON.
    Volt,
    /// The color of C#.
    Teal,
    /// The color of style sheets.
    Magenta,
    /// The color of SQL.
    Pink,
}

impl TabColor {
    /// Every color, in the order in which projects take them (THEMEDARK-290).
    pub(crate) const ALL: [Self; 13] = [
        Self::Lavender,
        Self::Gold,
        Self::Cyan,
        Self::Burgundy,
        Self::Green,
        Self::Brown,
        Self::RoyalBlue,
        Self::Pumpkin,
        Self::Gray,
        Self::Volt,
        Self::Teal,
        Self::Magenta,
        Self::Pink,
    ];

    /// Returns the color of the project at `position`, counted from 0 among the projects in the order of their names. After the last color they start again.
    pub(crate) fn of_project(position: usize) -> Self {
        Self::ALL.get(position % Self::ALL.len()).copied().unwrap_or(Self::Gray)
    }

    /// Returns the color of the kind of the file at `path` (DOCWELL-039): the kind is the last extension, whatever its case.
    pub(crate) fn of_file(path: &Path) -> Self {
        let name = path.file_name().map_or_default(|name| name.to_string_lossy().to_lowercase());
        let extension = name.rsplit_once('.').map_or("", |(_, extension)| extension);
        match extension {
            "cs" | "csx" => Self::Teal,
            "sln" | "slnx" | "slnf" | "csproj" | "fsproj" | "vbproj" | "props" | "targets" | "nuspec" => Self::Lavender,
            "ts" | "tsx" | "mts" | "cts" => Self::RoyalBlue,
            "js" | "jsx" | "mjs" | "cjs" => Self::Gold,
            "json" | "jsonc" => Self::Volt,
            "razor" | "cshtml" => Self::Cyan,
            "html" | "htm" | "svg" => Self::Pumpkin,
            "css" | "scss" | "less" => Self::Magenta,
            "xaml" | "axaml" => Self::Green,
            "xml" | "config" | "resx" | "xsd" | "xslt" => Self::Brown,
            "yml" | "yaml" | "toml" | "ini" | "editorconfig" => Self::Burgundy,
            "sql" => Self::Pink,
            "" | "txt" | "md" | "log" => Self::Gray,
            other => Self::of_letters(other),
        }
    }

    /// Returns the color's name, as automation writes it (DOCWELL-041).
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Lavender => "lavender",
            Self::Gold => "gold",
            Self::Cyan => "cyan",
            Self::Burgundy => "burgundy",
            Self::Green => "green",
            Self::Brown => "brown",
            Self::RoyalBlue => "royal-blue",
            Self::Pumpkin => "pumpkin",
            Self::Gray => "gray",
            Self::Volt => "volt",
            Self::Teal => "teal",
            Self::Magenta => "magenta",
            Self::Pink => "pink",
        }
    }

    /// Returns the color's value in a theme with `colors`.
    pub(crate) const fn value(self, colors: &ThemeColors) -> ThemeColor {
        match self {
            Self::Lavender => colors.document_tab_lavender,
            Self::Gold => colors.document_tab_gold,
            Self::Cyan => colors.document_tab_cyan,
            Self::Burgundy => colors.document_tab_burgundy,
            Self::Green => colors.document_tab_green,
            Self::Brown => colors.document_tab_brown,
            Self::RoyalBlue => colors.document_tab_royal_blue,
            Self::Pumpkin => colors.document_tab_pumpkin,
            Self::Gray => colors.document_tab_gray,
            Self::Volt => colors.document_tab_volt,
            Self::Teal => colors.document_tab_teal,
            Self::Magenta => colors.document_tab_magenta,
            Self::Pink => colors.document_tab_pink,
        }
    }

    /// Returns the color that the letters of `extension` give. It must stay the same on every computer and in every version, so it uses the 32-bit FNV-1a
    /// hash, which is fixed, and not the standard library's, which may change.
    fn of_letters(extension: &str) -> Self {
        let hash = extension.bytes().fold(0x811C_9DC5_u32, |hash, byte| (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193));
        Self::of_project(usize::try_from(hash).unwrap_or_default())
    }
}

#[cfg(test)]
#[path = "../tests/unit/tab_color.rs"]
mod tests;
