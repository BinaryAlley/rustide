//! [`LogLines`]: the warnings and errors that Rustide logs on the thread of a test.

use std::{
    fmt::{Debug, Write as _},
    sync::mpsc::{Receiver, Sender, channel},
};

use tracing::{
    Event, Level, Metadata, Subscriber,
    field::{Field, Visit},
    span::{Attributes, Id, Record},
    subscriber::{DefaultGuard, set_default},
};

/// Collects what is logged as a warning or an error on this thread for as long as it lives.
///
/// It needs a process for each test, which is how nextest runs them: when another thread logs a line first, `tracing` remembers for the whole process that
/// nobody wants it.
pub(crate) struct LogLines {
    /// Receives the lines.
    lines: Receiver<String>,
    /// Puts the former log back.
    _guard: DefaultGuard,
}

impl LogLines {
    /// Starts to collect.
    pub(crate) fn collect() -> Self {
        let (sender, lines) = channel();
        let guard = set_default(Recorder { lines: sender });
        Self { lines, _guard: guard }
    }

    /// Returns the lines since the last call, each with its message and its fields.
    pub(crate) fn take(&self) -> Vec<String> {
        self.lines.try_iter().collect()
    }
}

/// Writes each event down as a line.
struct Recorder {
    /// Sends each line.
    lines: Sender<String>,
}

impl Subscriber for Recorder {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        *metadata.level() <= Level::WARN
    }

    fn new_span(&self, _span: &Attributes<'_>) -> Id {
        Id::from_u64(1)
    }

    fn record(&self, _span: &Id, _values: &Record<'_>) {}

    fn record_follows_from(&self, _span: &Id, _follows: &Id) {}

    fn event(&self, event: &Event<'_>) {
        let mut line = Line::default();
        event.record(&mut line);
        // Nobody listens any more once the test is over.
        let _sent = self.lines.send(line.0);
    }

    fn enter(&self, _span: &Id) {}

    fn exit(&self, _span: &Id) {}
}

/// The message and the fields of an event, one after the other.
#[derive(Default)]
struct Line(String);

impl Visit for Line {
    fn record_debug(&mut self, field: &Field, value: &dyn Debug) {
        // Writing to a text cannot fail.
        let _written = write!(self.0, "{field}={value:?} ");
    }
}
