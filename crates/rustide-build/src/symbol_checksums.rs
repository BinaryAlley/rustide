//! Reading the checksum of a source file from a symbol file (OPTDEBUG-025), by the public description of the Portable PDB format and of the metadata of
//! ECMA-335.

use std::path::Path;

/// The first bytes of every symbol file of this format.
const SIGNATURE: u32 = 0x424A_5342;

/// The number of the table that lists the source files. A symbol file on its own has no table with a lower number, so this one stands first.
const DOCUMENT_TABLE: u32 = 0x30;

/// The identifier of SHA-256 among the algorithms for checksums.
const SHA_256: [u8; 16] = [0x0F, 0xD0, 0x29, 0x88, 0xB8, 0x11, 0x13, 0x42, 0x87, 0x8B, 0x77, 0x0E, 0x85, 0x97, 0xAC, 0x16];

/// The longest name of a source file that is read, in bytes. No system has a longer path.
const LONGEST_NAME: usize = 3 * 32_767;

/// The checksum of a source file, by SHA-256.
pub(crate) type Checksum = [u8; 32];

/// Returns the checksum of the first source file listed in `symbols`, the bytes of a symbol file, whose path `is_wanted`. It is `None` when there is no such
/// file, when its checksum is of another kind than SHA-256, and when the bytes are no symbol file or a broken one: whatever they are, this ends and takes no
/// more time than reading each listed name once.
pub(crate) fn checksum_of(symbols: &[u8], is_wanted: impl Fn(&Path) -> bool) -> Option<Checksum> {
    let documents = Documents::find(Bytes(symbols))?;
    (0..documents.count)
        .map_while(|number| documents.row(number))
        .find(|row| documents.name(row.name).is_some_and(|name| is_wanted(Path::new(&name))))
        .and_then(|row| {
            let algorithm = documents.identifiers.part(row.algorithm.checked_sub(1)?.checked_mul(SHA_256.len())?, SHA_256.len())?;
            let checksum = documents.blobs.blob(row.checksum)?;
            if algorithm.0 == SHA_256 { checksum.0.try_into().ok() } else { None }
        })
}

/// Some bytes of a symbol file. Every place in it comes from the file itself, so everything asked for may be missing.
#[derive(Debug, Clone, Copy)]
struct Bytes<'file>(&'file [u8]);

impl<'file> Bytes<'file> {
    /// Returns the `length` bytes from `start` on.
    fn part(self, start: usize, length: usize) -> Option<Self> {
        self.0.get(start..start.checked_add(length)?).map(Self)
    }

    /// Returns the bytes from `start` to the end.
    fn after(self, start: usize) -> Option<Self> {
        self.0.get(start..).map(Self)
    }

    /// Returns the number that is written at `start` with `width` bytes, of which there are at most four.
    fn number(self, start: usize, width: usize) -> Option<usize> {
        let written = self.part(start, width)?;
        let value = written.0.iter().rev().fold(0_u32, |value, byte| value << 8 | u32::from(*byte));
        usize::try_from(value).ok()
    }

    /// Returns the number that begins here in the form that takes one, two or four bytes, and how many it took.
    fn compressed_number(self) -> Option<(usize, usize)> {
        let first = *self.0.first()?;
        let (width, mask) = match first {
            0..0x80 => (1, 0x7F),
            0x80..0xC0 => (2, 0x3FFF),
            0xC0..0xE0 => (4, 0x1FFF_FFFF),
            0xE0.. => return None,
        };
        let value = self.part(0, width)?.0.iter().fold(0_u32, |value, byte| value << 8 | u32::from(*byte));
        Some((usize::try_from(value & mask).ok()?, width))
    }

    /// Returns the entry of this heap at `place`: a length, and that many bytes.
    fn blob(self, place: usize) -> Option<Self> {
        let entry = self.after(place)?;
        let (length, width) = entry.compressed_number()?;
        entry.part(width, length)
    }

    /// Returns the bytes before the first zero, and the length of that text with the zeros that fill it up to a multiple of four.
    fn padded_name(self) -> Option<(&'file [u8], usize)> {
        let length = self.0.iter().take(32).position(|byte| *byte == 0)?;
        Some((self.0.get(..length)?, length.checked_add(1)?.checked_next_multiple_of(4)?))
    }
}

/// The table of source files of a symbol file, with the heaps that it refers to.
struct Documents<'file> {
    /// The rows of the table, one behind the other.
    rows: Bytes<'file>,
    /// How many rows the file says there are.
    count: usize,
    /// How many bytes a place in the heap of blobs takes.
    blob_width: usize,
    /// How many bytes the number of an identifier takes.
    identifier_width: usize,
    /// The heap of blobs, which has the names and the checksums.
    blobs: Bytes<'file>,
    /// The identifiers, 16 bytes each.
    identifiers: Bytes<'file>,
}

/// A row of the table of source files.
struct DocumentRow {
    /// The place of the name among the blobs.
    name: usize,
    /// The number of the algorithm of the checksum among the identifiers, from one on; zero for none.
    algorithm: usize,
    /// The place of the checksum among the blobs.
    checksum: usize,
}

impl<'file> Documents<'file> {
    /// Finds the table in `file`; `None` when this is no symbol file or has no such table.
    fn find(file: Bytes<'file>) -> Option<Self> {
        if file.number(0, 4)? != usize::try_from(SIGNATURE).ok()? {
            return None;
        }
        let version_length = file.number(12, 4)?;
        let mut place = version_length.checked_add(18)?;
        let stream_count = file.number(place, 2)?;
        place = place.checked_add(2)?;
        let (mut tables, mut blobs, mut identifiers) = (None, None, Bytes(&[]));
        for _ in 0..stream_count {
            let content = file.part(file.number(place, 4)?, file.number(place.checked_add(4)?, 4)?);
            place = place.checked_add(8)?;
            let (name, length) = file.after(place)?.padded_name()?;
            match name {
                b"#~" => tables = content,
                b"#Blob" => blobs = content,
                b"#GUID" => identifiers = content?,
                _ => {}
            }
            place = place.checked_add(length)?;
        }
        Self::in_tables(tables?, blobs?, identifiers)
    }

    /// Finds the table in the stream `tables`, which refers to `blobs` and `identifiers`.
    fn in_tables(tables: Bytes<'file>, blobs: Bytes<'file>, identifiers: Bytes<'file>) -> Option<Self> {
        let heap_sizes = tables.number(6, 1)?;
        let width_of = |bit: usize| if heap_sizes & bit == 0 { 2 } else { 4 };
        let present = u64::from_le_bytes(tables.part(8, 8)?.0.try_into().ok()?);
        if present.trailing_zeros() != DOCUMENT_TABLE {
            return None;
        }
        let table_count = usize::try_from(present.count_ones()).ok()?;
        let rows = tables.after(table_count.checked_mul(4)?.checked_add(24)?)?;
        Some(Self { rows, count: tables.number(24, 4)?, blob_width: width_of(4), identifier_width: width_of(2), blobs, identifiers })
    }

    /// Returns the row `number`, counted from zero; `None` when the file ends before it.
    fn row(&self, number: usize) -> Option<DocumentRow> {
        let length = self.blob_width.checked_add(self.identifier_width)?.checked_mul(2)?;
        let row = self.rows.part(number.checked_mul(length)?, length)?;
        let checksum_start = self.blob_width.checked_add(self.identifier_width)?;
        Some(DocumentRow {
            name: row.number(0, self.blob_width)?,
            algorithm: row.number(self.blob_width, self.identifier_width)?,
            checksum: row.number(checksum_start, self.blob_width)?,
        })
    }

    /// Returns the name at `place`: a separator, and the places of the parts that it stands between. It is `None` for a name that is broken or longer than any.
    fn name(&self, place: usize) -> Option<String> {
        let written = self.blobs.blob(place)?;
        let separator = char::from(*written.0.first()?);
        let mut rest = written.after(1)?;
        let mut name = String::new();
        let mut is_first = true;
        while !rest.0.is_empty() {
            let (part_place, width) = rest.compressed_number()?;
            rest = rest.after(width)?;
            // The first blob is the empty one, for a part without text, such as the one before the first separator of `/shop`.
            let part = self.blobs.blob(part_place)?;
            if !is_first && separator != '\0' {
                name.push(separator);
            }
            is_first = false;
            name.push_str(str::from_utf8(part.0).ok()?);
            if name.len() > LONGEST_NAME {
                return None;
            }
        }
        Some(name)
    }
}

#[cfg(test)]
#[path = "../tests/unit/symbol_checksums.rs"]
pub(crate) mod tests;
