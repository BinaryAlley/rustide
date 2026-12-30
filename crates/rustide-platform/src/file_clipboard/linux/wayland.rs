//! The clipboard of a Wayland desktop, through the protocol for programs that work with it without a window of their own: the one that all desktops agreed on,
//! or the older one that it was made from.

use std::{
    io::{self, Read as _},
    sync::mpsc,
    thread,
};

use parking_lot::Mutex;
use wayland_client::{
    Connection, Dispatch, QueueHandle,
    globals::{GlobalList, GlobalListContents, registry_queue_init},
    protocol::wl_registry::{Event as RegistryEvent, WlRegistry},
};

use crate::{
    CopiedFiles,
    file_clipboard::linux::{FormReader, Forms, OnReplaced, PATIENCE},
};

/// What reads files with the reader that it gets.
type FilesReader<'reader> = &'reader mut dyn FnMut(FormReader<'_>) -> io::Result<Option<CopiedFiles>>;

/// The names of the forms that a program offers, which the desktop tells one by one.
type OfferedNames = Mutex<Vec<String>>;

/// Offers `forms` until another program puts something on the clipboard, and calls `on_replaced` then. Returns whether this desktop can do that.
///
/// # Errors
///
/// Returns why the desktop did not take the offer.
pub(super) fn put(forms: &Forms, on_replaced: OnReplaced) -> io::Result<bool> {
    let Some((connection, globals)) = connect() else { return Ok(false) };
    if agreed::is_offered(&globals) {
        agreed::put(connection, &globals, forms, on_replaced).map(|()| true)
    } else if older::is_offered(&globals) {
        older::put(connection, &globals, forms, on_replaced).map(|()| true)
    } else {
        Ok(false)
    }
}

/// Has `reader` read the clipboard, and returns what it returns, or `None` when this desktop does not let this program read it.
///
/// # Errors
///
/// Returns why the clipboard could not be read.
pub(super) fn read(reader: FilesReader<'_>) -> io::Result<Option<Option<CopiedFiles>>> {
    let Some((connection, globals)) = connect() else { return Ok(None) };
    if agreed::is_offered(&globals) {
        agreed::read(&connection, &globals, reader).map(Some)
    } else if older::is_offered(&globals) {
        older::read(&connection, &globals, reader).map(Some)
    } else {
        Ok(None)
    }
}

/// Empties the clipboard. Returns whether this desktop can do that.
///
/// # Errors
///
/// Returns why the desktop did not do it.
pub(super) fn empty() -> io::Result<bool> {
    let Some((connection, globals)) = connect() else { return Ok(false) };
    if agreed::is_offered(&globals) {
        agreed::empty(&connection, &globals).map(|()| true)
    } else if older::is_offered(&globals) {
        older::empty(&connection, &globals).map(|()| true)
    } else {
        Ok(false)
    }
}

/// Returns a connection to the desktop, and what it offers, if this is a Wayland desktop.
fn connect() -> Option<(Connection, GlobalList)> {
    let connection = Connection::connect_to_env().ok()?;
    let (globals, _) = registry_queue_init::<Nothing>(&connection).ok()?;
    Some((connection, globals))
}

/// Waits for `form`, which `ask` has the other program write into the pipe that it gets.
///
/// # Errors
///
/// Returns why it did not come, such as that the other program does not answer.
fn receive(ask: impl FnOnce(&io::PipeWriter) -> io::Result<()>) -> io::Result<Vec<u8>> {
    let (mut reader, writer) = io::pipe()?;
    ask(&writer)?;
    // The end comes only once nobody has the other side of the pipe open any more.
    drop(writer);
    let (sender, receiver) = mpsc::channel();
    thread::Builder::new().name("clipboard reader".to_owned()).spawn(move || {
        let mut bytes = Vec::new();
        let outcome = reader.read_to_end(&mut bytes).map(|_| bytes);
        if sender.send(outcome).is_err() {
            tracing::debug!("the clipboard was handed over too late");
        }
    })?;
    receiver.recv_timeout(PATIENCE).unwrap_or_else(|_| Err(io::Error::new(io::ErrorKind::TimedOut, "the program that offers the files does not answer")))
}

/// Takes the events of a connection that is only asked for what the desktop offers.
#[derive(Debug)]
struct Nothing;

impl Dispatch<WlRegistry, GlobalListContents> for Nothing {
    fn event(_: &mut Self, _: &WlRegistry, _: RegistryEvent, _: &GlobalListContents, _: &Connection, _: &QueueHandle<Self>) {}
}

/// Makes the module `$module`, which works with the clipboard through the protocol in the module `$protocol`. The two protocols differ only in the names of
/// their types.
macro_rules! data_control {
    (
        $(#[$documentation:meta])*
        $module:ident,
        $($protocol:ident)::+,
        $manager:ident $Manager:ident,
        $device:ident $Device:ident,
        $offer:ident $Offer:ident,
        $source:ident $Source:ident
    ) => {
        $(#[$documentation])*
        mod $module {
            use std::{
                fs::File,
                io::{self, Write as _},
                os::fd::AsFd as _,
                sync::Arc,
                thread,
            };

            use $($protocol)::+::{
                $device::{EVT_DATA_OFFER_OPCODE, Event as DeviceEvent, $Device},
                $manager::{Event as ManagerEvent, $Manager},
                $offer::{Event as OfferEvent, $Offer},
                $source::{Event as SourceEvent, $Source},
            };

            use wayland_client::{
                Connection, Dispatch, EventQueue, Proxy as _, QueueHandle, event_created_child,
                globals::GlobalList,
                protocol::wl_seat::{Event as SeatEvent, WlSeat},
            };

            use crate::{
                CopiedFiles,
                file_clipboard::linux::{
                    Forms, OnReplaced,
                    wayland::{FilesReader, OfferedNames, receive},
                },
            };
            /// What the desktop told about the clipboard.
            #[derive(Debug, Default)]
            struct Told {
                /// What this program offers.
                forms: Forms,
                /// Whether another program has replaced that.
                is_replaced: bool,
                /// What another program offers, or `None` when the clipboard is empty.
                offer: Option<$Offer>,
            }

            /// The clipboard of the seat that the user sits at.
            #[derive(Debug)]
            struct Seat {
                /// What the desktop says about it.
                queue: EventQueue<Told>,
                /// Makes offers.
                manager: $Manager,
                /// Takes and gives them.
                device: $Device,
            }

            impl Seat {
                /// Returns the clipboard of `connection`, whose desktop offers `globals`.
                ///
                /// # Errors
                ///
                /// Returns why the desktop did not give it.
                fn new(connection: &Connection, globals: &GlobalList) -> io::Result<Self> {
                    let queue = connection.new_event_queue::<Told>();
                    let handle = queue.handle();
                    let manager: $Manager = globals.bind(&handle, 1..=1, ()).map_err(io::Error::other)?;
                    let seat: WlSeat = globals.bind(&handle, 1..=1, ()).map_err(io::Error::other)?;
                    let device = manager.get_data_device(&seat, &handle, ());
                    Ok(Self { queue, manager, device })
                }
            }

            /// Returns whether the desktop whose offers are `globals` has this protocol.
            pub(super) fn is_offered(globals: &GlobalList) -> bool {
                globals.contents().with_list(|all| all.iter().any(|global| global.interface == $Manager::interface().name))
            }

            /// Offers `forms` until another program puts something on the clipboard, and calls `on_replaced` then.
            ///
            /// # Errors
            ///
            /// Returns why the desktop did not take the offer.
            pub(super) fn put(connection: Connection, globals: &GlobalList, forms: &Forms, on_replaced: OnReplaced) -> io::Result<()> {
                let Seat { mut queue, manager, device } = Seat::new(&connection, globals)?;
                let source = manager.create_data_source(&queue.handle(), ());
                for (name, _) in forms.iter() {
                    source.offer((*name).to_owned());
                }
                device.set_selection(Some(&source));
                let mut told = Told { forms: Arc::clone(forms), ..Told::default() };
                queue.roundtrip(&mut told).map_err(io::Error::other)?;
                thread::Builder::new().name("clipboard".to_owned()).spawn(move || {
                    while !told.is_replaced && queue.blocking_dispatch(&mut told).is_ok() {}
                    on_replaced();
                    // The offer ends with the connection.
                    drop(connection);
                })?;
                Ok(())
            }

            /// Has `reader` read the clipboard, and returns what it returns.
            ///
            /// # Errors
            ///
            /// Returns why the clipboard could not be read.
            pub(super) fn read(connection: &Connection, globals: &GlobalList, reader: FilesReader<'_>) -> io::Result<Option<CopiedFiles>> {
                let mut seat = Seat::new(connection, globals)?;
                let mut told = Told::default();
                seat.queue.roundtrip(&mut told).map_err(io::Error::other)?;
                let Some(offer) = told.offer else { return Ok(None) };
                let names = offer.data::<OfferedNames>().map(|names| names.lock().clone()).unwrap_or_default();
                reader(&mut |form| {
                    if !names.iter().any(|name| name == form) {
                        return Ok(None);
                    }
                    let ask = |writer: &io::PipeWriter| {
                        offer.receive(form.to_owned(), writer.as_fd());
                        connection.flush().map_err(io::Error::other)
                    };
                    receive(ask).map(Some)
                })
            }

            /// Empties the clipboard.
            ///
            /// # Errors
            ///
            /// Returns why the desktop did not do it.
            pub(super) fn empty(connection: &Connection, globals: &GlobalList) -> io::Result<()> {
                let mut seat = Seat::new(connection, globals)?;
                seat.device.set_selection(None);
                seat.queue.roundtrip(&mut Told::default()).map(|_| ()).map_err(io::Error::other)
            }

            impl Dispatch<$Manager, ()> for Told {
                fn event(_: &mut Self, _: &$Manager, _: ManagerEvent, (): &(), _: &Connection, _: &QueueHandle<Self>) {}
            }

            impl Dispatch<WlSeat, ()> for Told {
                fn event(_: &mut Self, _: &WlSeat, _: SeatEvent, (): &(), _: &Connection, _: &QueueHandle<Self>) {}
            }

            impl Dispatch<$Device, ()> for Told {
                fn event(told: &mut Self, _: &$Device, event: DeviceEvent, (): &(), _: &Connection, _: &QueueHandle<Self>) {
                    if let DeviceEvent::Selection { id } = event {
                        told.offer = id;
                    }
                }

                event_created_child!(Told, $Device, [EVT_DATA_OFFER_OPCODE => ($Offer, OfferedNames::default())]);
            }

            impl Dispatch<$Offer, OfferedNames> for Told {
                fn event(_: &mut Self, _: &$Offer, event: OfferEvent, names: &OfferedNames, _: &Connection, _: &QueueHandle<Self>) {
                    if let OfferEvent::Offer { mime_type } = event {
                        names.lock().push(mime_type);
                    }
                }
            }

            impl Dispatch<$Source, ()> for Told {
                fn event(told: &mut Self, _: &$Source, event: SourceEvent, (): &(), _: &Connection, _: &QueueHandle<Self>) {
                    let SourceEvent::Send { mime_type, fd } = event else {
                        told.is_replaced |= matches!(event, SourceEvent::Cancelled);
                        return;
                    };
                    let forms = Arc::clone(&told.forms);
                    // Whoever pastes can take its time to read.
                    let writing = thread::Builder::new().name("clipboard writer".to_owned()).spawn(move || {
                        let bytes = forms.iter().find(|(name, _)| *name == mime_type).map(|(_, bytes)| bytes.as_slice());
                        if let Err(error) = File::from(fd).write_all(bytes.unwrap_or_default()) {
                            tracing::debug!(%error, "a program did not read the clipboard to its end");
                        }
                    });
                    if let Err(error) = writing {
                        tracing::warn!(%error, "the clipboard cannot be handed over");
                    }
                }
            }
        }
    };
}

data_control!(
    /// The protocol that all desktops agreed on.
    agreed,
    wayland_protocols::ext::data_control::v1::client,
    ext_data_control_manager_v1 ExtDataControlManagerV1,
    ext_data_control_device_v1 ExtDataControlDeviceV1,
    ext_data_control_offer_v1 ExtDataControlOfferV1,
    ext_data_control_source_v1 ExtDataControlSourceV1
);

data_control!(
    /// The older protocol, which some desktops have alone.
    older,
    wayland_protocols_wlr::data_control::v1::client,
    zwlr_data_control_manager_v1 ZwlrDataControlManagerV1,
    zwlr_data_control_device_v1 ZwlrDataControlDeviceV1,
    zwlr_data_control_offer_v1 ZwlrDataControlOfferV1,
    zwlr_data_control_source_v1 ZwlrDataControlSourceV1
);
