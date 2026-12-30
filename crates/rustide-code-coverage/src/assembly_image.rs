//! The [`AssemblyImage`] type: what a built file says of itself, as ECMA-335 describes the format of assemblies.

/// The number of tables that come before the one of the assembly, which is the number of that one too.
const ASSEMBLY_TABLE: usize = 32;

/// The most bytes of a name that is read.
const MAXIMUM_NAME_LENGTH: usize = 1024;

/// The columns of each table that can come before the one of the assembly, in the order of the tables.
const TABLES: [&[Column]; ASSEMBLY_TABLE] = [
    &[Column::Fixed(2), Column::Text, Column::Identifier, Column::Identifier, Column::Identifier],
    &[RESOLUTION_SCOPE, Column::Text, Column::Text],
    &[Column::Fixed(4), Column::Text, Column::Text, TYPE_OR_REFERENCE, Column::Row(4), Column::Row(6)],
    &[Column::Row(4)],
    &[Column::Fixed(2), Column::Text, Column::Blob],
    &[Column::Row(6)],
    &[Column::Fixed(8), Column::Text, Column::Blob, Column::Row(8)],
    &[Column::Row(8)],
    &[Column::Fixed(4), Column::Text],
    &[Column::Row(2), TYPE_OR_REFERENCE],
    &[Column::Coded(3, &[2, 1, 26, 6, 27]), Column::Text, Column::Blob],
    &[Column::Fixed(2), Column::Coded(2, &[4, 8, 23]), Column::Blob],
    &[HAS_ATTRIBUTE, Column::Coded(3, &[6, 10]), Column::Blob],
    &[Column::Coded(1, &[4, 8]), Column::Blob],
    &[Column::Fixed(2), Column::Coded(2, &[2, 6, 32]), Column::Blob],
    &[Column::Fixed(6), Column::Row(2)],
    &[Column::Fixed(4), Column::Row(4)],
    &[Column::Blob],
    &[Column::Row(2), Column::Row(20)],
    &[Column::Row(20)],
    &[Column::Fixed(2), Column::Text, TYPE_OR_REFERENCE],
    &[Column::Row(2), Column::Row(23)],
    &[Column::Row(23)],
    &[Column::Fixed(2), Column::Text, Column::Blob],
    &[Column::Fixed(2), Column::Row(6), Column::Coded(1, &[20, 23])],
    &[Column::Row(2), METHOD_OR_REFERENCE, METHOD_OR_REFERENCE],
    &[Column::Text],
    &[Column::Blob],
    &[Column::Fixed(2), Column::Coded(1, &[4, 6]), Column::Text, Column::Row(26)],
    &[Column::Fixed(4), Column::Row(4)],
    &[Column::Fixed(8)],
    &[Column::Fixed(4)],
];

/// Where a type that is only named comes from.
const RESOLUTION_SCOPE: Column = Column::Coded(2, &[0, 26, 35, 1]);

/// A type, whether it is defined, only named or put together.
const TYPE_OR_REFERENCE: Column = Column::Coded(2, &[2, 1, 27]);

/// A method, defined or only named.
const METHOD_OR_REFERENCE: Column = Column::Coded(1, &[6, 10]);

/// Whatever can have an attribute.
const HAS_ATTRIBUTE: Column = Column::Coded(5, &[6, 4, 1, 2, 8, 9, 10, 0, 14, 23, 20, 17, 26, 27, 32, 35, 38, 39, 40, 42, 44, 43]);

/// What the bytes of a built file are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum AssemblyImage {
    /// A whole assembly with this name.
    Whole(String),
    /// A whole program or library that has no name of an assembly in it.
    Nameless,
    /// Nothing, or the beginning of a program or library of which the rest was never written.
    Partial,
    /// Something that never was a program or library.
    Other,
}

/// A part of the file, and where it is once the program is loaded.
#[derive(Debug, Clone, Copy)]
struct Section {
    /// Its address in the loaded program.
    address: usize,
    /// Its length in the file.
    length: usize,
    /// Where it begins in the file.
    start: usize,
}

/// A column of a table, by what it holds, which says how wide it is.
#[derive(Debug, Clone, Copy)]
enum Column {
    /// So many bytes.
    Fixed(usize),
    /// A place among the texts.
    Text,
    /// A place among the unique numbers.
    Identifier,
    /// A place among the other data.
    Blob,
    /// A row of the table with this number.
    Row(usize),
    /// A row of one of these tables, which so many bits tell apart.
    Coded(u32, &'static [usize]),
}

/// What says how wide the columns are.
#[derive(Debug)]
struct Widths {
    /// Which of the three heaps are so large that a place in them takes four bytes.
    heaps: usize,
    /// How many rows each table has.
    row_counts: Vec<usize>,
}

/// The bytes of the file.
#[derive(Debug, Clone, Copy)]
struct Bytes<'file>(&'file [u8]);

impl AssemblyImage {
    /// Returns what `bytes` are. Whatever they hold, nothing outside of them is read.
    pub(crate) fn read(bytes: &[u8]) -> Self {
        if !bytes.is_empty() && !bytes.starts_with(b"MZ") {
            return Self::Other;
        }
        let file = Bytes(bytes);
        let Some(header) = file.program_header() else { return Self::Partial };
        let Some(sections) = file.sections(header) else { return Self::Partial };
        file.assembly_name(header, &sections).map_or(Self::Nameless, Self::Whole)
    }
}

impl Widths {
    /// Returns how many bytes `column` takes.
    fn of(&self, column: Column) -> usize {
        let count_of = |table: usize| self.row_counts.get(table).copied().unwrap_or(0);
        let place = |is_wide: bool| if is_wide { 4 } else { 2 };
        match column {
            Column::Fixed(length) => length,
            Column::Text => place(self.heaps & 1 != 0),
            Column::Identifier => place(self.heaps & 2 != 0),
            Column::Blob => place(self.heaps & 4 != 0),
            Column::Row(table) => place(count_of(table) >= 1 << 16),
            Column::Coded(bits, tables) => place(tables.iter().any(|table| count_of(*table) >= 1 << (16_u32.saturating_sub(bits)))),
        }
    }
}

impl Bytes<'_> {
    /// Returns the number that the `length` bytes at `start` make, the smallest part first.
    fn number(self, start: usize, length: usize) -> Option<usize> {
        let part = self.0.get(start..start.checked_add(length)?)?;
        part.iter().rev().try_fold(0_usize, |value, byte| value.checked_mul(256)?.checked_add(usize::from(*byte)))
    }

    /// Returns the text at `start`, which ends before a zero.
    fn text(self, start: usize) -> Option<String> {
        let rest = self.0.get(start..)?;
        let end = rest.iter().take(MAXIMUM_NAME_LENGTH).position(|byte| *byte == 0)?;
        String::from_utf8(rest.get(..end)?.to_vec()).ok()
    }

    /// Returns where the header of the program begins, which the file says at byte 60.
    fn program_header(self) -> Option<usize> {
        let header = self.number(60, 4)?;
        (self.0.get(header..header.checked_add(4)?)? == b"PE\0\0").then_some(header)
    }

    /// Returns the parts of the file, or `None` when one of them is not there to its end.
    fn sections(self, header: usize) -> Option<Vec<Section>> {
        let count = self.number(header.checked_add(6)?, 2)?;
        let table = header.checked_add(24)?.checked_add(self.number(header.checked_add(20)?, 2)?)?;
        let section = |position: usize| {
            let row = table.checked_add(position.checked_mul(40)?)?;
            let [address, length, start] = [12, 16, 20].map(|column| self.number(row.checked_add(column)?, 4));
            let section = Section { address: address?, length: length?, start: start? };
            (section.start.checked_add(section.length)? <= self.0.len()).then_some(section)
        };
        let sections = (0..count).map(section).collect::<Option<Vec<Section>>>()?;
        (!sections.is_empty()).then_some(sections)
    }

    /// Returns the name that the assembly gives itself.
    fn assembly_name(self, header: usize, sections: &[Section]) -> Option<String> {
        let place_of = |address: usize| {
            let holds = |section: &&Section| address.checked_sub(section.address).is_some_and(|inside| inside < section.length);
            let section = sections.iter().find(holds)?;
            section.start.checked_add(address.checked_sub(section.address)?)
        };
        let optional = header.checked_add(24)?;
        // The directory of what .NET needs is the fifteenth. The ones before it begin later in programs of 64 bits.
        let directory = optional.checked_add(if self.number(optional, 2)? == 0x20B { 112 } else { 96 })?.checked_add(14 * 8)?;
        let optional_end = optional.checked_add(self.number(header.checked_add(20)?, 2)?)?;
        if directory.checked_add(8)? > optional_end {
            return None;
        }
        let runtime_header = place_of(self.number(directory, 4)?)?;
        let root = place_of(self.number(runtime_header.checked_add(8)?, 4)?)?;
        let (tables, texts) = (self.stream(root, "#~")?, self.stream(root, "#Strings")?);
        let name = self.name_place(tables)?;
        self.text(texts.checked_add(name)?).filter(|text| !text.is_empty())
    }

    /// Returns where the stream `name` of the description at `root` begins.
    fn stream(self, root: usize, name: &str) -> Option<usize> {
        if self.0.get(root..root.checked_add(4)?)? != b"BSJB" {
            return None;
        }
        let counts = root.checked_add(16)?.checked_add(self.number(root.checked_add(12)?, 4)?)?;
        let mut entry = counts.checked_add(4)?;
        for _ in 0..self.number(counts.checked_add(2)?, 2)? {
            let found = self.text(entry.checked_add(8)?)?;
            if found == name {
                return root.checked_add(self.number(entry, 4)?);
            }
            // The name ends with a zero, and what follows begins at a multiple of four.
            entry = entry.checked_add(8)?.checked_add((found.len() / 4 + 1) * 4)?;
        }
        None
    }

    /// Returns where the name of the assembly is among the texts, as the tables at `tables` say.
    fn name_place(self, tables: usize) -> Option<usize> {
        let heaps = self.number(tables.checked_add(6)?, 1)?;
        let mut place = tables.checked_add(24)?;
        let mut row_counts = Vec::new();
        for table in 0..64_usize {
            let flags = self.number(tables.checked_add(8 + table / 8)?, 1)?;
            let is_there = (flags >> (table % 8)) & 1 != 0;
            row_counts.push(if is_there { self.number(place, 4)? } else { 0 });
            place = place.checked_add(if is_there { 4 } else { 0 })?;
        }
        if heaps & 0x40 != 0 {
            place = place.checked_add(4)?;
        }
        if *row_counts.get(ASSEMBLY_TABLE)? == 0 {
            return None;
        }
        let widths = Widths { heaps, row_counts };
        for (columns, row_count) in TABLES.iter().zip(&widths.row_counts) {
            let row_length: usize = columns.iter().map(|column| widths.of(*column)).sum();
            place = place.checked_add(row_length.checked_mul(*row_count)?)?;
        }
        // Before the name are the kind of checksum, four numbers of the version, the flags and the public key.
        let name = place.checked_add(16)?.checked_add(widths.of(Column::Blob))?;
        self.number(name, widths.of(Column::Text))
    }
}

#[cfg(test)]
#[path = "../tests/unit/assembly_image.rs"]
mod tests;
