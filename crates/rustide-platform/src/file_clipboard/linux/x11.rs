//! The clipboard of an X11 desktop, which also Wayland desktops keep the same as their own.

use std::{
    io, thread,
    time::{Duration, Instant},
};

use x11rb::{
    COPY_DEPTH_FROM_PARENT, COPY_FROM_PARENT, CURRENT_TIME, NONE,
    connection::{Connection as _, RequestConnection as _},
    protocol::{
        Event,
        xproto::{
            Atom, AtomEnum, ConnectionExt as _, CreateWindowAux, EventMask, PropMode, Property, SELECTION_NOTIFY_EVENT, SelectionNotifyEvent,
            SelectionRequestEvent, Window, WindowClass,
        },
    },
    rust_connection::RustConnection,
    wrapper::ConnectionExt as _,
};

use crate::{
    CopiedFiles,
    file_clipboard::linux::{FormReader, Forms, OnReplaced, PATIENCE},
};

/// How long to wait before asking again whether an answer has come.
const PAUSE: Duration = Duration::from_millis(2);

/// How many bytes of a request are not the data that it carries, or more.
const REQUEST_HEAD: usize = 64;

/// A connection to the desktop, with a window that nobody sees, which the clipboard needs to know who takes part.
#[derive(Debug)]
struct Participant {
    /// The connection.
    connection: RustConnection,
    /// The window.
    window: Window,
    /// The name of the clipboard.
    clipboard: Atom,
}

impl Participant {
    /// Connects to the desktop.
    ///
    /// # Errors
    ///
    /// Returns why that is not possible.
    fn new() -> io::Result<Self> {
        let (connection, screen_number) = RustConnection::connect(None).map_err(io::Error::other)?;
        let root = connection.setup().roots.get(screen_number).map(|screen| screen.root).ok_or_else(|| io::Error::other("the desktop has no screen"))?;
        let window = connection.generate_id().map_err(io::Error::other)?;
        let events = CreateWindowAux::new().event_mask(EventMask::PROPERTY_CHANGE);
        connection
            .create_window(COPY_DEPTH_FROM_PARENT, window, root, 0, 0, 1, 1, 0, WindowClass::INPUT_OUTPUT, COPY_FROM_PARENT, &events)
            .map_err(io::Error::other)?;
        let clipboard = atom(&connection, "CLIPBOARD")?;
        Ok(Self { connection, window, clipboard })
    }

    /// Answers `request`, with which another program asks for one of `forms`. `names` are their names in the same order, and `list` is the name of the list of
    /// them.
    ///
    /// # Errors
    ///
    /// Returns why the answer could not be sent.
    fn answer(&self, request: &SelectionRequestEvent, forms: &Forms, names: &[Atom], list: Atom) -> io::Result<()> {
        // Old programs name no place for the answer and expect it under the name of the form.
        let property = if request.property == NONE { request.target } else { request.property };
        let bytes = names.iter().position(|name| *name == request.target).and_then(|index| forms.get(index)).map(|(_, bytes)| bytes.as_slice());
        let largest = self.connection.maximum_request_bytes().saturating_sub(REQUEST_HEAD);
        let is_answered = if request.target == list {
            let all: Vec<Atom> = names.iter().copied().chain([list]).collect();
            self.connection.change_property32(PropMode::REPLACE, request.requestor, property, AtomEnum::ATOM, &all).map_err(io::Error::other)?;
            true
        } else if let Some(bytes) = bytes.filter(|bytes| bytes.len() <= largest) {
            self.connection.change_property8(PropMode::REPLACE, request.requestor, property, request.target, bytes).map_err(io::Error::other)?;
            true
        } else {
            false
        };
        let told = SelectionNotifyEvent {
            response_type: SELECTION_NOTIFY_EVENT,
            sequence: 0,
            time: request.time,
            requestor: request.requestor,
            selection: request.selection,
            target: request.target,
            property: if is_answered { property } else { NONE },
        };
        self.connection.send_event(false, request.requestor, EventMask::NO_EVENT, told).map_err(io::Error::other)?;
        self.connection.flush().map_err(io::Error::other)
    }

    /// Returns what the clipboard holds in the form called `form`, or `None` when it does not have it.
    ///
    /// # Errors
    ///
    /// Returns why it did not come, such as that the program that offers it does not answer.
    fn read(&self, form: &str) -> io::Result<Option<Vec<u8>>> {
        let target = atom(&self.connection, form)?;
        let place = atom(&self.connection, "RUSTIDE_CLIPBOARD")?;
        self.connection.convert_selection(self.window, self.clipboard, target, place, CURRENT_TIME).map_err(io::Error::other)?;
        let property = self.wait_for(|event| if let Event::SelectionNotify(told) = event { Some(told.property) } else { None })?;
        if property == NONE {
            return Ok(None);
        }
        // What was told about the place until now is about this first answer, so that it is not taken for a part.
        let (kind, first) = self.take(place)?;
        if kind != atom(&self.connection, "INCR")? {
            return Ok(Some(first));
        }
        let mut bytes = Vec::new();
        loop {
            self.wait_for(|event| {
                let Event::PropertyNotify(told) = event else { return None };
                (told.atom == place && told.state == Property::NEW_VALUE).then_some(())
            })?;
            let (part_kind, part) = self.take(place)?;
            // The news about the first answer finds nothing there. An empty part is there, and it is the end.
            if part_kind == NONE {
                continue;
            }
            if part.is_empty() {
                return Ok(Some(bytes));
            }
            bytes.extend(part);
        }
    }

    /// Returns the kind and the bytes of what is at `place` of the window, and takes it away, which asks for the next part.
    ///
    /// # Errors
    ///
    /// Returns why it could not be read.
    fn take(&self, place: Atom) -> io::Result<(Atom, Vec<u8>)> {
        let asked = self.connection.get_property(true, self.window, place, AtomEnum::ANY, 0, u32::MAX).map_err(io::Error::other)?;
        let answer = asked.reply().map_err(io::Error::other)?;
        Ok((answer.type_, answer.value))
    }

    /// Waits for the event for which `wanted` returns something, and returns that.
    ///
    /// # Errors
    ///
    /// Returns that the connection has ended, or that the event has not come in time.
    fn wait_for<Wanted>(&self, wanted: impl Fn(&Event) -> Option<Wanted>) -> io::Result<Wanted> {
        self.connection.flush().map_err(io::Error::other)?;
        let start = Instant::now();
        while start.elapsed() < PATIENCE {
            match self.connection.poll_for_event().map_err(io::Error::other)? {
                Some(event) => {
                    if let Some(found) = wanted(&event) {
                        return Ok(found);
                    }
                }
                None => thread::sleep(PAUSE),
            }
        }
        Err(io::Error::new(io::ErrorKind::TimedOut, "the program that offers the files does not answer"))
    }
}

/// Returns the number that the desktop has for `name`.
///
/// # Errors
///
/// Returns why it has none.
fn atom(connection: &RustConnection, name: &str) -> io::Result<Atom> {
    let asked = connection.intern_atom(false, name.as_bytes()).map_err(io::Error::other)?;
    asked.reply().map(|answer| answer.atom).map_err(io::Error::other)
}

/// Offers `forms` until another program puts something on the clipboard, and calls `on_replaced` then.
///
/// # Errors
///
/// Returns why the desktop did not take the offer.
pub(super) fn put(forms: Forms, on_replaced: OnReplaced) -> io::Result<()> {
    let participant = Participant::new()?;
    let connection = &participant.connection;
    let list = atom(connection, "TARGETS")?;
    let names = forms.iter().map(|(name, _)| atom(connection, name)).collect::<io::Result<Vec<Atom>>>()?;
    connection.set_selection_owner(participant.window, participant.clipboard, CURRENT_TIME).map_err(io::Error::other)?;
    let owner = connection.get_selection_owner(participant.clipboard).map_err(io::Error::other)?.reply().map_err(io::Error::other)?.owner;
    if owner != participant.window {
        return Err(io::Error::other("the desktop did not take the files"));
    }
    thread::Builder::new().name("clipboard".to_owned()).spawn(move || {
        while let Ok(event) = participant.connection.wait_for_event() {
            if let Event::SelectionRequest(request) = &event
                && let Err(error) = participant.answer(request, &forms, &names, list)
            {
                tracing::debug!(%error, "a program did not get the clipboard");
            }
            if matches!(event, Event::SelectionClear(_)) {
                break;
            }
        }
        on_replaced();
    })?;
    Ok(())
}

/// Has `reader` read the clipboard, and returns what it returns.
///
/// # Errors
///
/// Returns why the clipboard could not be read.
pub(super) fn read(reader: &mut dyn FnMut(FormReader<'_>) -> io::Result<Option<CopiedFiles>>) -> io::Result<Option<CopiedFiles>> {
    let participant = Participant::new()?;
    reader(&mut |form| participant.read(form))
}

/// Empties the clipboard.
///
/// # Errors
///
/// Returns why the desktop did not do it.
pub(super) fn empty() -> io::Result<()> {
    let participant = Participant::new()?;
    participant.connection.set_selection_owner(NONE, participant.clipboard, CURRENT_TIME).map_err(io::Error::other)?;
    participant.connection.sync().map_err(io::Error::other)
}
