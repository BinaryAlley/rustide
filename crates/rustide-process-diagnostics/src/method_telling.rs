//! The [`MethodTelling`] type.

use std::{collections::BTreeMap, mem};

use crate::{
    RuntimeMethodId, RuntimeModuleId, ToldMethod, ToldMethods, ToldModule,
    byte_cursor::ByteCursor,
    described_event::DescribedEvent,
    event_block::{TraceEvent, for_each_event},
    told_type::cut_name,
    trace_end::TraceEnd,
    trace_object::TraceObject,
};

/// How many kinds of event can be described. A runtime describes each once.
const MAXIMUM_KINDS: usize = 64;

/// The number of the event about a method that was compiled, and of the one about a method that is there when a stream begins.
const METHOD_LOADED: u32 = 143;
/// The number of the event about a method that is there when a stream is stopped.
const METHOD_THERE: u32 = 144;
/// The number of the event about a module that was loaded.
const MODULE_LOADED: u32 = 152;
/// The numbers of the events about a module that is there when a stream begins and when it is stopped.
const MODULE_THERE: [u32; 2] = [153, 154];

/// What an event tells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ToldKind {
    /// A method.
    Method,
    /// A module.
    Module,
}

/// Takes in what a .NET runtime tells of its compiled methods (MEMPROF-098).
#[derive(Debug, Default)]
pub(crate) struct MethodTelling {
    /// The events that count, by the numbers of their kinds.
    kinds: BTreeMap<u32, ToldKind>,
    /// What was not taken yet.
    told: ToldMethods,
}

impl MethodTelling {
    /// Takes in the next object of the stream.
    ///
    /// # Errors
    ///
    /// Returns [`TraceEnd::Unreadable`] when it is not as the format describes it.
    pub(crate) fn take(&mut self, object: &TraceObject) -> Result<(), TraceEnd> {
        match object {
            TraceObject::Events(block) => for_each_event(block, |event| self.take_event(&event)),
            TraceObject::Descriptions(block) => for_each_event(block, |description| self.take_description(&description)),
            TraceObject::Beginning { .. } | TraceObject::Stacks(_) | TraceObject::SequencePoint(_) => Ok(()),
        }
    }

    /// Returns what was told since this was asked last.
    pub(crate) fn take_told(&mut self) -> ToldMethods {
        mem::take(&mut self.told)
    }

    /// Takes in what the description of a kind of event says.
    fn take_description(&mut self, description: &TraceEvent<'_>) -> Result<(), TraceEnd> {
        let described = DescribedEvent::read(description)?;
        let kind = match (described.event, described.rundown_event) {
            (Some(METHOD_LOADED), _) | (_, Some(METHOD_LOADED | METHOD_THERE)) => Some(ToldKind::Method),
            (Some(MODULE_LOADED), _) => Some(ToldKind::Module),
            (_, Some(event)) if MODULE_THERE.contains(&event) => Some(ToldKind::Module),
            (Some(_) | None, Some(_) | None) => None,
        };
        if let Some(kind) = kind {
            self.kinds.insert(described.kind, kind);
        } else {
            self.kinds.remove(&described.kind);
        }
        if self.kinds.len() > MAXIMUM_KINDS { Err(TraceEnd::Unreadable("it describes the same event too often")) } else { Ok(()) }
    }

    /// Takes in `event`, which can also be one about something else.
    fn take_event(&mut self, event: &TraceEvent<'_>) -> Result<(), TraceEnd> {
        match self.kinds.get(&event.kind) {
            Some(ToldKind::Method) => self.told.methods.push(read_method(event.payload)?),
            Some(ToldKind::Module) => self.told.modules.push(read_module(event.payload)?),
            None => {}
        }
        Ok(())
    }
}

/// Reads the fields `payload` of an event about a method.
fn read_method(payload: &[u8]) -> Result<ToldMethod, TraceEnd> {
    let mut fields = ByteCursor::new(payload);
    let (id, module_id) = (RuntimeMethodId::new(fields.long()?), RuntimeModuleId::new(fields.long()?));
    let (start, length) = (fields.long()?, fields.number()?);
    // The number of the method in its module, and its flags.
    fields.long()?;
    let (type_name, name, signature) = (cut_name(fields.text()?), cut_name(fields.text()?), cut_name(fields.text()?));
    Ok(ToldMethod { id, module_id, start, length, type_name, name, signature })
}

/// Reads the fields `payload` of an event about a module. Of the path of its file only the name is kept, because folders can name the user.
fn read_module(payload: &[u8]) -> Result<ToldModule, TraceEnd> {
    let mut fields = ByteCursor::new(payload);
    let id = RuntimeModuleId::new(fields.long()?);
    // The assembly, the flags and a number for later.
    fields.bytes(16)?;
    let path = fields.text()?;
    let file = path.rsplit(['/', '\\']).next().unwrap_or_default();
    let name = file.rsplit_once('.').map_or(file, |(name, _)| name);
    Ok(ToldModule { id, name: cut_name(name.to_owned()) })
}

#[cfg(test)]
#[path = "../tests/unit/method_telling.rs"]
mod tests;
