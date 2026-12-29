//! The [`ReadDumpResponse`] type.

use crate::RequestId;

/// Ends a [`crate::ReadDumpRequest`] (MEMPROF-113). The host has closed the dump and its three files.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReadDumpResponse {
    /// The request this response ends.
    pub request_id: RequestId,
    /// How the request ended.
    pub outcome: ReadDumpOutcome,
}

/// How a [`crate::ReadDumpRequest`] ended. None of it has a text of the program.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum ReadDumpOutcome {
    /// The three files are complete.
    Read(DumpFigures),
    /// The dump cannot be read. The three files are of no use, and need not exist.
    Refused {
        /// Why.
        reason: DumpRefusal,
    },
    /// The frontend cancelled the request before everything was read.
    #[expect(clippy::empty_enum_variants_with_brackets, reason = "without the brackets serde would take fields that the protocol does not define")]
    Cancelled {},
}

/// How much a host has read from a dump. The frontend compares it with the files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DumpFigures {
    /// How many bytes an address has in the program: 4 or 8.
    pub address_length: u32,
    /// How many objects there are.
    pub object_count: u64,
    /// How many references they have.
    pub reference_count: u64,
    /// How many bytes the file for the heap has.
    pub heap_length: u64,
    /// How many bytes the file for the bytes of the objects has.
    pub contents_length: u64,
    /// How many bytes the file for the fields of the types has.
    pub layouts_length: u64,
    /// How many bytes of objects the dump does not have. They are zeros in the file.
    pub missing_byte_count: u64,
}

/// Why a host cannot read a dump (MEMPROF-104, MEMPROF-114, MEMPROF-124).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum DumpRefusal {
    /// The file is no dump, cannot be opened, or contradicts itself.
    #[expect(clippy::empty_enum_variants_with_brackets, reason = "without the brackets serde would take fields that the protocol does not define")]
    Unreadable {},
    /// The program had no .NET runtime, or one that was compiled into it ahead of time.
    #[expect(clippy::empty_enum_variants_with_brackets, reason = "without the brackets serde would take fields that the protocol does not define")]
    NoRuntime {},
    /// The dump does not have the heap.
    #[expect(clippy::empty_enum_variants_with_brackets, reason = "without the brackets serde would take fields that the protocol does not define")]
    NoHeap {},
    /// The part of the runtime that explains its memory is not installed on this computer.
    MissingRuntimePart {
        /// The version of the runtime, such as `10.0.4`.
        runtime_version: String,
    },
    /// The dump is from a computer with another operating system or processor architecture.
    OtherComputer {
        /// What it is from, such as `linux arm64`.
        system: String,
    },
    /// There is more in the dump than a snapshot can have.
    TooLarge {
        /// The limit that was passed.
        limit: DumpLimit,
    },
    /// The drive of the three files has too little space.
    #[expect(clippy::empty_enum_variants_with_brackets, reason = "without the brackets serde would take fields that the protocol does not define")]
    TooLittleSpace {},
    /// One of the three files cannot be made or written.
    #[expect(clippy::empty_enum_variants_with_brackets, reason = "without the brackets serde would take fields that the protocol does not define")]
    NotWritable {},
}

/// Something of which a dump can only have so much (MEMPROF-124).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DumpLimit {
    /// The objects.
    Objects,
    /// The references between them.
    References,
    /// The types.
    Types,
    /// The fields of all types together.
    Fields,
    /// The bytes of all objects together, which cannot be many more than the dump has.
    Contents,
}

#[cfg(test)]
#[path = "../tests/unit/read_dump_response.rs"]
mod tests;
