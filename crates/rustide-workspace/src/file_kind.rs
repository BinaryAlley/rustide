//! The [`FileKind`] type.

use std::path::Path;

/// The kind of a file, as far as the tree's icon is concerned, decided by its extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FileKind {
    /// C# source, `.cs`.
    CSharp,
    /// JSON, `.json`.
    Json,
    /// XML and MSBuild files: `.xml`, `.config`, `.props`, `.targets`, `.resx`, `.xaml`, `.manifest`.
    Xml,
    /// YAML, `.yml` and `.yaml`.
    Yaml,
    /// Images: `.ico`, `.png`, `.jpg`, `.jpeg`, `.gif`, `.bmp`, `.svg`.
    Image,
    /// Razor views and components: `.cshtml`, `.razor`.
    Razor,
    /// Web files: `.html`, `.htm`, `.css`, `.js`, `.ts`.
    Web,
    /// Markdown, `.md`.
    Markdown,
    /// HTTP request files, `.http`.
    Http,
    /// Any other file.
    Other,
}

impl FileKind {
    /// Returns the kind of the file at `path`, from its extension, ignoring case.
    pub fn of_path(path: &Path) -> Self {
        let extension = path.extension().and_then(|extension| extension.to_str()).map_or_default(str::to_ascii_lowercase);
        match extension.as_str() {
            "cs" => Self::CSharp,
            "json" => Self::Json,
            "xml" | "config" | "props" | "targets" | "resx" | "xaml" | "manifest" => Self::Xml,
            "yml" | "yaml" => Self::Yaml,
            "ico" | "png" | "jpg" | "jpeg" | "gif" | "bmp" | "svg" => Self::Image,
            "cshtml" | "razor" => Self::Razor,
            "html" | "htm" | "css" | "js" | "ts" => Self::Web,
            "md" => Self::Markdown,
            "http" => Self::Http,
            _ => Self::Other,
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/file_kind.rs"]
mod tests;
