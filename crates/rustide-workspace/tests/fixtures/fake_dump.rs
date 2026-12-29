//! The [`FakeDump`] type.

use std::{fs, io, path::Path, thread};

use rustide_host_protocol::{
    DumpFigures, DumpReadProgressNotification, DumpRefusal, MessageFromHost, MessageToHost, ReadDumpOutcome, ReadDumpRequest, ReadDumpResponse,
};
use rustide_process_diagnostics::{
    HeapPart, ObjectAddress, RuntimeModuleId, RuntimeTypeId, ToldGeneration, ToldObject, ToldRoot, ToldRootKind, ToldStaticField, ToldType,
    fixtures::FakeHeapStep,
};

use crate::{HostConnection, WorkspaceError, fixtures::FakeLanguageHost};

/// The type of the strings.
const TEXT_TYPE: u64 = 0x20;
/// The type of the orders, which have a reference `Next` and a number `Count`.
const ORDER_TYPE: u64 = 0x21;

/// What a host reads from the dump of a made-up program of 64 bits, and a host that does that (MEMPROF-104, MEMPROF-113).
///
/// The program has the text [`Self::SECRET`] three times: an order that a static field holds refers to the first, a handle holds the second, and nothing holds
/// the third.
#[derive(Debug, Clone)]
pub struct FakeDump {
    /// The file with the heap.
    heap: Vec<u8>,
    /// The file with the bytes of the objects.
    contents: Vec<u8>,
    /// The file with the places of the fields.
    layouts: Vec<u8>,
    /// How many objects and references the host says that there are.
    counts: (u64, u64),
    /// Why the host refuses the dump, if it does.
    refusal: Option<DumpRefusal>,
}

impl FakeDump {
    /// The number of the order.
    pub const COUNT: i32 = 42;
    /// What the file of the dump has.
    pub const DUMP_BYTES: &'static [u8] = b"a dump with a secret";
    /// The text of the strings.
    pub const SECRET: &'static str = "geheim";

    /// Creates the dump.
    pub fn new() -> Self {
        let text: Vec<u16> = Self::SECRET.encode_utf16().chain([0]).collect();
        let length = u32::try_from(text.len()).unwrap_or(1).saturating_sub(1);
        let text: Vec<u8> = length.to_le_bytes().into_iter().chain(text.into_iter().flat_map(u16::to_le_bytes)).collect();
        let order = [&0x2000_u64.to_le_bytes()[..], &Self::COUNT.to_le_bytes(), &[0; 4]].concat();
        let object = |address, bytes: &[u8], type_id, reference_count| ToldObject {
            address: ObjectAddress::new(address),
            size: u64::try_from(bytes.len()).unwrap_or(u64::MAX).saturating_add(16),
            type_id: RuntimeTypeId::new(type_id),
            reference_count,
        };
        let objects = vec![
            object(0x2000, &text, TEXT_TYPE, 0),
            object(0x2100, &text, TEXT_TYPE, 0),
            object(0x3000, &order, ORDER_TYPE, 1),
            object(0x4000, &text, TEXT_TYPE, 0),
        ];
        let kind = |id, name: &str| ToldType {
            id: RuntimeTypeId::new(id),
            module_id: RuntimeModuleId::new(0x90),
            name: name.to_owned(),
            is_array: false,
            is_delegate: false,
            has_finalizer: false,
        };
        let field =
            ToldStaticField { object: ObjectAddress::new(0x3000), type_id: RuntimeTypeId::new(ORDER_TYPE), name: "s_order".to_owned(), is_of_thread: false };
        let root = ToldRoot {
            object: ObjectAddress::new(0x2100),
            kind: ToldRootKind::Handle,
            is_pinning: false,
            is_weak: false,
            is_interior: false,
            is_counted: false,
            method: None,
        };
        let steps = [
            FakeHeapStep::Types(vec![kind(TEXT_TYPE, "System.String"), kind(ORDER_TYPE, "Shop.Order")]),
            FakeHeapStep::Objects(0, objects),
            FakeHeapStep::References(0, vec![ObjectAddress::new(0x2000)]),
            FakeHeapStep::StaticFields(vec![field]),
            FakeHeapStep::Roots(0, vec![root]),
            FakeHeapStep::Generation(ToldGeneration { part: HeapPart::Generation2, start: ObjectAddress::new(0x2000), length: 0x3000 }),
        ];
        Self {
            heap: FakeHeapStep::file_of(&steps),
            contents: [&text[..], &text, &order, &text].concat(),
            layouts: [layout_of(TEXT_TYPE, 1, &[]), layout_of(ORDER_TYPE, 0, &[(0, 1, "Next"), (8, 8, "Count")])].concat(),
            counts: (4, 1),
            refusal: None,
        }
    }

    /// Lets the host refuse the dump for the reason `refusal`.
    #[must_use]
    pub fn refused_for(self, refusal: DumpRefusal) -> Self {
        Self { refusal: Some(refusal), ..self }
    }

    /// Lets the host say that there are `objects` objects and `references` references, whatever is in its file.
    #[must_use]
    pub fn with_counts(self, objects: u64, references: u64) -> Self {
        Self { counts: (objects, references), ..self }
    }

    /// Lets the host write `heap`, `contents` or `layouts` in the place of a file, where there is something.
    #[must_use]
    pub fn with_files(self, heap: Option<Vec<u8>>, contents: Option<Vec<u8>>, layouts: Option<Vec<u8>>) -> Self {
        Self { heap: heap.unwrap_or(self.heap), contents: contents.unwrap_or(self.contents), layouts: layouts.unwrap_or(self.layouts), ..self }
    }

    /// Starts a host that reads this from any dump that is there.
    ///
    /// # Errors
    ///
    /// Returns [`WorkspaceError::HostStartFailed`] when the operating system gives no pipes.
    pub(crate) fn start_host(self) -> Result<HostConnection, WorkspaceError> {
        let fake = FakeLanguageHost::default();
        let connection = fake.connector()()?;
        let mut host = fake.next_start().ok_or_else(|| WorkspaceError::HostStartFailed { reason: "the fake host is not there".to_owned() })?;
        thread::spawn(move || {
            // A client that is gone ends the host, which has nothing else to tell.
            let _is_ready = host.send_ready();
            if let Some(MessageToHost::ReadDumpRequest(request)) = host.receive() {
                let progress = DumpReadProgressNotification { request_id: request.request_id, object_count: 1 };
                let _is_told = host.send(&MessageFromHost::DumpReadProgressNotification(progress));
                let outcome = self.read(&request).unwrap_or(ReadDumpOutcome::Refused { reason: DumpRefusal::NotWritable {} });
                let _is_answered = host.send(&MessageFromHost::ReadDumpResponse(ReadDumpResponse { request_id: request.request_id, outcome }));
            }
        });
        Ok(connection)
    }

    /// Does what `request` asks for.
    fn read(&self, request: &ReadDumpRequest) -> io::Result<ReadDumpOutcome> {
        if let Some(reason) = self.refusal.clone() {
            return Ok(ReadDumpOutcome::Refused { reason });
        }
        if !Path::new(&request.dump_path).is_file() {
            return Ok(ReadDumpOutcome::Refused { reason: DumpRefusal::Unreadable {} });
        }
        let length = |bytes: &[u8]| u64::try_from(bytes.len()).unwrap_or(u64::MAX);
        for (path, bytes) in [(&request.heap_path, &self.heap), (&request.contents_path, &self.contents), (&request.layouts_path, &self.layouts)] {
            fs::write(path, bytes)?;
        }
        Ok(ReadDumpOutcome::Read(DumpFigures {
            address_length: 8,
            object_count: self.counts.0,
            reference_count: self.counts.1,
            heap_length: length(&self.heap),
            contents_length: length(&self.contents),
            layouts_length: length(&self.layouts),
            missing_byte_count: 0,
        }))
    }
}

impl Default for FakeDump {
    fn default() -> Self {
        Self::new()
    }
}

/// Returns what a host writes for the type `id` with the number `shape` of its shape and `fields`, each with its place, the number of its kind and its name.
fn layout_of(id: u64, shape: u8, fields: &[(u32, u8, &str)]) -> Vec<u8> {
    let (first, element_length) = if shape == 1 { (4_u32, 2_u32) } else { (0, 0) };
    let count = u32::try_from(fields.len()).unwrap_or(u32::MAX);
    let mut bytes = [&id.to_le_bytes()[..], &[shape], &first.to_le_bytes(), &element_length.to_le_bytes(), &count.to_le_bytes()].concat();
    for (place, kind, name) in fields {
        let length = u16::try_from(name.len()).unwrap_or(u16::MAX);
        bytes.extend([&place.to_le_bytes()[..], &[*kind], &length.to_le_bytes(), name.as_bytes()].concat());
    }
    bytes
}
