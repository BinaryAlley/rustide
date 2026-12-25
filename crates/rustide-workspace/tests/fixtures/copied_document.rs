//! The [`CopiedDocumentFixture`] type.

use std::path::{Path, PathBuf};

use rustide_testkit::{DeterministicRandom, Override};
use rustide_text::{LineEnding, TextEncoding};

use crate::{CopiedDocument, FileFingerprint};

/// The line ends that a document can have.
const LINE_ENDINGS: [Option<LineEnding>; 4] = [None, Some(LineEnding::LineFeed), Some(LineEnding::CarriageReturnLineFeed), Some(LineEnding::CarriageReturn)];

/// Creates [`CopiedDocument`] values for tests. No file they name exists.
#[derive(Debug, Default)]
pub struct CopiedDocumentFixture {
    /// The random source for generated values.
    random: DeterministicRandom,
}

impl CopiedDocumentFixture {
    /// Creates a document with every field random. One without a path was never saved.
    pub fn create(&mut self) -> CopiedDocument {
        self.create_with(CopiedDocumentOverrides::default())
    }

    /// Creates a document from the values pinned in `overrides`, and random values for the rest.
    pub fn create_with(&mut self, overrides: CopiedDocumentOverrides) -> CopiedDocument {
        // No path that begins without a drive is a full one on Windows.
        let folder = Path::new(if cfg!(windows) { "C:\\shop" } else { "/shop" });
        let name = overrides.name.resolve(|| format!("{}.cs", self.random.identifier(1..=12)));
        let path = overrides.path.resolve(|| self.optional(|_| folder.join(&name)));
        let encoding = overrides.encoding.resolve(|| {
            let code_page = TextEncoding::of_code_page(1252);
            let encodings = [TextEncoding::Utf8, TextEncoding::Utf8WithByteOrderMark, TextEncoding::Utf16LittleEndian, TextEncoding::Utf16BigEndian, code_page];
            encodings.get(self.random.usize_in(0..=4)).copied().unwrap_or(TextEncoding::Utf8)
        });
        let line_ending = overrides.line_ending.resolve(|| LINE_ENDINGS.get(self.random.usize_in(0..=3)).copied().flatten());
        let base = overrides.base.resolve(|| path.is_some().then(|| FileFingerprint::of(self.random.text(0..=64).as_bytes())));
        let solution = overrides.solution.resolve(|| self.optional(|random| folder.join(format!("{}.slnx", random.identifier(1..=12)))));
        CopiedDocument { path, name, encoding, line_ending, base, solution }
    }

    /// Creates `count` documents with random values.
    pub fn create_many(&mut self, count: usize) -> Vec<CopiedDocument> {
        (0..count).map(|_| self.create()).collect()
    }

    /// Returns what `create` returns, or nothing.
    fn optional<T>(&mut self, create: impl FnOnce(&mut DeterministicRandom) -> T) -> Option<T> {
        let is_present = self.random.usize_in(0..=1) == 1;
        is_present.then(|| create(&mut self.random))
    }
}

/// The values to pin when [`CopiedDocumentFixture::create_with`] creates a [`CopiedDocument`]. Every field left at [`Override::Random`] gets a random valid
/// value.
#[derive(Debug, Default)]
pub struct CopiedDocumentOverrides {
    /// The file.
    pub path: Override<Option<PathBuf>>,
    /// The name of the tab.
    pub name: Override<String>,
    /// The encoding.
    pub encoding: Override<TextEncoding>,
    /// The kind of line ends.
    pub line_ending: Override<Option<LineEnding>>,
    /// What the file held.
    pub base: Override<Option<FileFingerprint>>,
    /// The solution that was open.
    pub solution: Override<Option<PathBuf>>,
}
