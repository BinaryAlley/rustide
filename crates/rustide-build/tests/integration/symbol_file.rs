//! [`SymbolFile`]: a small symbol file with a list of source files, written as the public description of the format says, so that the tests need no compiler.

/// The identifier that symbol files have for SHA-256.
pub(crate) const SHA_256: [u8; 16] = [0x0F, 0xD0, 0x29, 0x88, 0xB8, 0x11, 0x13, 0x42, 0x87, 0x8B, 0x77, 0x0E, 0x85, 0x97, 0xAC, 0x16];

/// The bit of the table of source files in the list of the tables that a symbol file has.
const DOCUMENT_TABLE: u64 = 1 << 0x30;

/// A source file as a symbol file lists it.
struct ListedSource {
    /// Its path.
    path: String,
    /// The identifier of the algorithm of its checksum.
    algorithm: [u8; 16],
    /// Its checksum.
    checksum: Vec<u8>,
}

/// A symbol file that is made for a test.
#[derive(Default)]
pub(crate) struct SymbolFile {
    /// The source files that it lists.
    sources: Vec<ListedSource>,
    /// Whether the places in its heaps are written with four bytes, as in a large file, instead of two.
    has_wide_places: bool,
}

impl SymbolFile {
    /// Creates a file that lists no source file and writes places with four bytes when `has_wide_places` says so.
    pub(crate) fn new(has_wide_places: bool) -> Self {
        Self { sources: Vec::new(), has_wide_places }
    }

    /// Returns it with the source file at `path`, whose checksum by the algorithm with the identifier `algorithm` is `checksum`.
    pub(crate) fn with_source(mut self, path: &str, algorithm: [u8; 16], checksum: &[u8]) -> Self {
        self.sources.push(ListedSource { path: path.to_owned(), algorithm, checksum: checksum.to_vec() });
        self
    }

    /// Returns the bytes of the file.
    pub(crate) fn to_bytes(&self) -> Vec<u8> {
        let mut blobs = vec![0_u8];
        let mut identifiers = Vec::new();
        let mut rows = Vec::new();
        for (number, source) in (1_u32..).zip(&self.sources) {
            let separator = if source.path.contains('\\') { '\\' } else { '/' };
            let mut name = separator.to_string().into_bytes();
            for part in source.path.split(separator) {
                let place = add_blob(&mut blobs, part.as_bytes());
                name.extend(compressed(place));
            }
            let name_place = add_blob(&mut blobs, &name);
            let checksum_place = add_blob(&mut blobs, &source.checksum);
            identifiers.extend(source.algorithm);
            for place in [name_place, number, checksum_place, 0] {
                self.write_place(&mut rows, place);
            }
        }
        let mut tables = vec![0, 0, 0, 0, 2, 0, if self.has_wide_places { 0b111 } else { 0 }, 1];
        tables.extend(DOCUMENT_TABLE.to_le_bytes());
        tables.extend(0_u64.to_le_bytes());
        tables.extend(u32::try_from(self.sources.len()).unwrap_or(u32::MAX).to_le_bytes());
        tables.extend(rows);
        assemble(&[("#~", tables), ("#Blob", blobs), ("#GUID", identifiers)])
    }

    /// Adds `place` in a heap to `rows`.
    fn write_place(&self, rows: &mut Vec<u8>, place: u32) {
        let count = if self.has_wide_places { 4 } else { 2 };
        rows.extend(place.to_le_bytes().into_iter().take(count));
    }
}

/// Adds `content` to the heap `blobs` and returns its place there.
fn add_blob(blobs: &mut Vec<u8>, content: &[u8]) -> u32 {
    let place = u32::try_from(blobs.len()).unwrap_or(u32::MAX);
    blobs.extend(compressed(u32::try_from(content.len()).unwrap_or(u32::MAX)));
    blobs.extend(content);
    place
}

/// Returns `number` as the format writes numbers in its heaps: with one, two or four bytes.
fn compressed(number: u32) -> Vec<u8> {
    let [first, second, third, fourth] = number.to_be_bytes();
    match number {
        0..0x80 => vec![fourth],
        0x80..0x4000 => vec![third | 0x80, fourth],
        _ => vec![first | 0xC0, second, third, fourth],
    }
}

/// Returns a file that has `parts`, each under its name.
fn assemble(parts: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let version = b"PDB v1.0\0\0\0\0";
    let to_number = |length: usize| u32::try_from(length).unwrap_or(u32::MAX).to_le_bytes();
    let padded = |name: &str| {
        let mut bytes = name.as_bytes().to_vec();
        bytes.push(0);
        bytes.resize(bytes.len().next_multiple_of(4), 0);
        bytes
    };
    let mut file = b"BSJB\x01\0\x01\0\0\0\0\0".to_vec();
    file.extend(to_number(version.len()));
    file.extend(version);
    file.extend([0, 0]);
    file.extend(u16::try_from(parts.len()).unwrap_or(u16::MAX).to_le_bytes());
    let mut start = file.len() + parts.iter().map(|(name, _)| 8 + padded(name).len()).sum::<usize>();
    for (name, content) in parts {
        file.extend(to_number(start));
        file.extend(to_number(content.len()));
        file.extend(padded(name));
        start += content.len();
    }
    file.extend(parts.iter().flat_map(|(_, content)| content));
    file
}
