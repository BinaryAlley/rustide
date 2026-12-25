//! The [`SystemEncoding`] type and the setting [`DETECT_UTF8`].

use gpui::{App, Global};
use rustide_text::{EncodingDetection, TextEncoding};

use crate::{Setting, SettingsRegistry};

/// Whether a file without a signature is looked at to find out whether it is UTF-8 (ENCODING-002, ENCODING-003). The text editor registers it.
pub const DETECT_UTF8: Setting<bool> = Setting {
    name: "editor.auto-detect-utf8-encoding",
    default: true,
    description: "Whether a file that does not say its encoding is read as UTF-8 when all of it is valid UTF-8. Otherwise it is read in the encoding of the system. It counts for files that are opened from then on.",
};

/// The encoding that the operating system is set up for, in which files are that are neither marked nor UTF-8 (specs/editor/file-encodings.md).
///
/// Whoever reads a file of the user takes [`SystemEncoding::detection`] on the user interface thread and lets it go along to the background thread that reads
/// ([`rustide_workspace::TextFile::read_as`]), so that everything finds the text in it that its document would have (ENCODING-020).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SystemEncoding(TextEncoding);

impl Global for SystemEncoding {}

impl SystemEncoding {
    /// Takes `encoding` as the one of the system. The application does it once when it starts; until then it is UTF-8, as it is in tests on every computer.
    pub fn set(app: &mut App, encoding: TextEncoding) {
        app.set_global(Self(encoding));
    }

    /// Returns how the encoding of a file is found now: with the encoding of the system and the user's choice.
    pub fn detection(app: &App) -> EncodingDetection {
        let system = app.try_global::<Self>().map_or(TextEncoding::Utf8, |encoding| encoding.0);
        EncodingDetection::new(system, SettingsRegistry::get(app, &DETECT_UTF8))
    }
}

#[cfg(test)]
#[path = "../tests/unit/system_encoding.rs"]
mod tests;
