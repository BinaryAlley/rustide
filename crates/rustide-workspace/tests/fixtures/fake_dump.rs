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
/// The type of the delegates, which have a reference `_target`.
const HANDLER_TYPE: u64 = 0x22;
/// The type of the windows, which have a reference `Title`.
const WINDOW_TYPE: u64 = 0x23;
/// The type of the arrays of numbers.
const NUMBERS_TYPE: u64 = 0x24;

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
    /// How many characters the last string of [`Self::with_long_text`] has.
    pub const LONG_LENGTH: usize = 1_500;
    /// The text of the strings.
    pub const SECRET: &'static str = "geheim";

    /// Creates the dump.
    pub fn new() -> Self {
        Self::with_last_text(Self::SECRET)
    }

    /// Creates the same dump, but the string that nothing holds has [`Self::LONG_LENGTH`] times the letter x (MEMPROF-084).
    pub fn with_long_text() -> Self {
        Self::with_last_text(&"x".repeat(Self::LONG_LENGTH))
    }

    /// Creates the dump in which the string that nothing holds has the text `last`.
    fn with_last_text(last: &str) -> Self {
        let (text, last) = (secret_text(), text_of(last));
        let order = [&0x2000_u64.to_le_bytes()[..], &Self::COUNT.to_le_bytes(), &[0; 4]].concat();
        let objects = vec![
            object_at(0x2000, &text, TEXT_TYPE, 0),
            object_at(0x2100, &text, TEXT_TYPE, 0),
            object_at(0x3000, &order, ORDER_TYPE, 1),
            object_at(0x4000, &last, TEXT_TYPE, 0),
        ];
        let field =
            ToldStaticField { object: ObjectAddress::new(0x3000), type_id: RuntimeTypeId::new(ORDER_TYPE), name: "s_order".to_owned(), is_of_thread: false };
        let steps = [
            FakeHeapStep::Types(vec![type_called(TEXT_TYPE, "System.String"), type_called(ORDER_TYPE, "Shop.Order")]),
            FakeHeapStep::Objects(0, objects),
            FakeHeapStep::References(0, vec![ObjectAddress::new(0x2000)]),
            FakeHeapStep::StaticFields(vec![field]),
            FakeHeapStep::Roots(0, vec![handle_of(0x2100)]),
            FakeHeapStep::Generation(ToldGeneration { part: HeapPart::Generation2, start: ObjectAddress::new(0x2000), length: 0x3000 }),
        ];
        Self {
            heap: FakeHeapStep::file_of(&steps),
            contents: [&text[..], &text, &order, &last].concat(),
            layouts: [layout_of(TEXT_TYPE, 1, &[]), layout_of(ORDER_TYPE, 0, &[(0, 1, "Next"), (8, 8, "Count")])].concat(),
            counts: (4, 1),
            refusal: None,
        }
    }

    /// Creates the dump of a program in which something stands out (MEMPROF-067): the text [`Self::SECRET`] twice; a delegate in a static field that alone
    /// holds a window, whose title is one of the texts; and an array of 1,000 numbers, all zero, that a handle holds.
    pub fn with_findings() -> Self {
        let text = secret_text();
        let (handler, window) = (0x4000_u64.to_le_bytes(), 0x2000_u64.to_le_bytes());
        let numbers = [&1_000_u64.to_le_bytes()[..], &[0; 4_000]].concat();
        let objects = vec![
            object_at(0x2000, &text, TEXT_TYPE, 0),
            object_at(0x2100, &text, TEXT_TYPE, 0),
            object_at(0x3000, &handler, HANDLER_TYPE, 1),
            object_at(0x4000, &window, WINDOW_TYPE, 1),
            object_at(0x5000, &numbers, NUMBERS_TYPE, 0),
        ];
        let types = vec![
            type_called(TEXT_TYPE, "System.String"),
            ToldType { is_delegate: true, ..type_called(HANDLER_TYPE, "Shop.Handler") },
            type_called(WINDOW_TYPE, "Shop.Window"),
            ToldType { is_array: true, ..type_called(NUMBERS_TYPE, "System.Int32[]") },
        ];
        let type_id = RuntimeTypeId::new(HANDLER_TYPE);
        let field = ToldStaticField { object: ObjectAddress::new(0x3000), type_id, name: "s_changed".to_owned(), is_of_thread: false };
        let steps = [
            FakeHeapStep::Types(types),
            FakeHeapStep::Objects(0, objects),
            FakeHeapStep::References(0, vec![ObjectAddress::new(0x4000), ObjectAddress::new(0x2000)]),
            FakeHeapStep::StaticFields(vec![field]),
            FakeHeapStep::Roots(0, vec![handle_of(0x2100), handle_of(0x5000)]),
            FakeHeapStep::Generation(ToldGeneration { part: HeapPart::Generation2, start: ObjectAddress::new(0x2000), length: 0x5000 }),
        ];
        let layouts = [
            layout_of(TEXT_TYPE, 1, &[]),
            layout_of(HANDLER_TYPE, 0, &[(0, 1, "_target")]),
            layout_of(WINDOW_TYPE, 0, &[(0, 1, "Title")]),
            layout_of(NUMBERS_TYPE, 2, &[(0, 8, "")]),
        ];
        Self {
            heap: FakeHeapStep::file_of(&steps),
            contents: [&text[..], &text, &handler, &window, &numbers].concat(),
            layouts: layouts.concat(),
            counts: (5, 2),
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

/// Returns the bytes of a string with the text [`FakeDump::SECRET`].
fn secret_text() -> Vec<u8> {
    text_of(FakeDump::SECRET)
}

/// Returns the bytes of a string with the text `words`.
fn text_of(words: &str) -> Vec<u8> {
    let text: Vec<u16> = words.encode_utf16().chain([0]).collect();
    let length = u32::try_from(text.len()).unwrap_or(1).saturating_sub(1);
    length.to_le_bytes().into_iter().chain(text.into_iter().flat_map(u16::to_le_bytes)).collect()
}

/// Returns the object at `address` with `bytes`, which is of the type `type_id` and has `reference_count` references.
fn object_at(address: u64, bytes: &[u8], type_id: u64, reference_count: u64) -> ToldObject {
    let size = u64::try_from(bytes.len()).unwrap_or(u64::MAX).saturating_add(16);
    ToldObject { address: ObjectAddress::new(address), size, type_id: RuntimeTypeId::new(type_id), reference_count }
}

/// Returns the type `id` called `name`.
fn type_called(id: u64, name: &str) -> ToldType {
    ToldType {
        id: RuntimeTypeId::new(id),
        module_id: RuntimeModuleId::new(0x90),
        name: name.to_owned(),
        is_array: false,
        is_delegate: false,
        has_finalizer: false,
    }
}

/// Returns a handle that holds the object at `address`.
const fn handle_of(address: u64) -> ToldRoot {
    ToldRoot {
        object: ObjectAddress::new(address),
        kind: ToldRootKind::Handle,
        is_pinning: false,
        is_weak: false,
        is_interior: false,
        is_counted: false,
        method: None,
    }
}

/// Returns what a host writes for the type `id` with the number `shape` of its shape and `fields`, each with its place, the number of its kind and its name.
fn layout_of(id: u64, shape: u8, fields: &[(u32, u8, &str)]) -> Vec<u8> {
    let (first, element_length) = match shape {
        1 => (4_u32, 2_u32),
        2 => (8, 4),
        _ => (0, 0),
    };
    let count = u32::try_from(fields.len()).unwrap_or(u32::MAX);
    let mut bytes = [&id.to_le_bytes()[..], &[shape], &first.to_le_bytes(), &element_length.to_le_bytes(), &count.to_le_bytes()].concat();
    for (place, kind, name) in fields {
        let length = u16::try_from(name.len()).unwrap_or(u16::MAX);
        bytes.extend([&place.to_le_bytes()[..], &[*kind], &length.to_le_bytes(), name.as_bytes()].concat());
    }
    bytes
}
