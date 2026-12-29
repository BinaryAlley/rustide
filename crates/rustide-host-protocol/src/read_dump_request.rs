//! The [`ReadDumpRequest`] type.

use crate::RequestId;

/// Asks a host that was started for dumps to read the dump of a .NET program (MEMPROF-113).
///
/// The host writes what is on the heap into three new files that only the user can read, tells now and then how far it is with a
/// [`crate::DumpReadProgressNotification`], and answers with one [`crate::ReadDumpResponse`]. The files are so large that they do not go through messages, and
/// they can hold every secret of the program.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReadDumpRequest {
    /// Identifies this request.
    pub request_id: RequestId,
    /// The absolute path of the dump.
    pub dump_path: String,
    /// The absolute path of the file for the types, objects, references and roots, in blocks like those of the events of a runtime. It must not exist.
    pub heap_path: String,
    /// The absolute path of the file for the bytes of the objects, one object after the other. It must not exist.
    pub contents_path: String,
    /// The absolute path of the file for the places of the fields in these bytes, type by type. It must not exist.
    pub layouts_path: String,
    /// How many bytes have to stay free on the drive of these files.
    pub minimum_free_bytes: u64,
}

#[cfg(test)]
#[path = "../tests/unit/read_dump_request.rs"]
mod tests;
