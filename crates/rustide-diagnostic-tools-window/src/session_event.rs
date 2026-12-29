//! The [`SessionEvent`] type: an event of the session, as the tab Events lists it (DIAGTOOLS-070 to DIAGTOOLS-073).

use rustide_user_interface::SessionTime;

use crate::{
    event_column::EventColumn,
    pause::{EventPlace, PauseKind},
    time_text::{list_duration, list_time},
};

/// What happened.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum EventKind {
    /// The program paused.
    Pause(PauseKind),
    /// The program threw an exception and went on.
    Exception,
    /// The program wrote something.
    Output,
}

/// The kinds of events that can be filtered out (DIAGTOOLS-074).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum FilterKind {
    /// Exceptions that the program went on after.
    Exception,
    /// What the program wrote.
    Output,
}

/// An event that comes into the list.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct NewEvent {
    /// What happened.
    pub(crate) kind: EventKind,
    /// When it happened.
    pub(crate) time: SessionTime,
    /// How many milliseconds the program ran before it paused, for a pause.
    pub(crate) duration: Option<f64>,
    /// Where it happened, when that is known.
    pub(crate) place: Option<EventPlace>,
    /// The number of its thread, when that is known.
    pub(crate) thread: Option<u64>,
    /// What the program wrote, or the exception.
    pub(crate) text: String,
}

/// An event in the list.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SessionEvent {
    /// Its number. Each event of a session has a greater one than those before it.
    number: u64,
    /// What it is.
    event: NewEvent,
}

impl EventKind {
    /// Returns what the window calls it.
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Pause(pause) => pause.label(),
            Self::Exception => FilterKind::Exception.label(),
            Self::Output => FilterKind::Output.label(),
        }
    }

    /// Returns what the states call it.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Pause(pause) => pause.name(),
            Self::Exception => FilterKind::Exception.name(),
            Self::Output => FilterKind::Output.name(),
        }
    }

    /// Returns the kind that switches it off in the filter, which a pause does not have.
    pub(crate) const fn filter_kind(self) -> Option<FilterKind> {
        match self {
            Self::Pause(_) => None,
            Self::Exception => Some(FilterKind::Exception),
            Self::Output => Some(FilterKind::Output),
        }
    }
}

impl FilterKind {
    /// Every kind, in the order of the menu.
    pub(crate) const ALL: [Self; 2] = [Self::Exception, Self::Output];

    /// Returns what the menu calls it.
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Exception => "Exception",
            Self::Output => "Output",
        }
    }

    /// Returns what commands and states call it.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Exception => "exception",
            Self::Output => "output",
        }
    }
}

impl SessionEvent {
    /// Gives `event` its `number`.
    pub(crate) const fn new(number: u64, event: NewEvent) -> Self {
        Self { number, event }
    }

    /// Returns this event with `place` as where it happened.
    pub(crate) fn placed(&self, place: &EventPlace) -> Self {
        Self { number: self.number, event: NewEvent { place: Some(place.clone()), ..self.event.clone() } }
    }

    /// Returns this event as if nobody had told where it happened.
    pub(crate) fn without_place(&self) -> Self {
        Self { number: self.number, event: NewEvent { place: None, ..self.event.clone() } }
    }

    /// Returns its number.
    pub(crate) const fn number(&self) -> u64 {
        self.number
    }

    /// Returns what happened.
    pub(crate) const fn kind(&self) -> EventKind {
        self.event.kind
    }

    /// Returns when it happened.
    pub(crate) const fn time(&self) -> SessionTime {
        self.event.time
    }

    /// Returns where it happened, when that is known.
    pub(crate) const fn place(&self) -> Option<&EventPlace> {
        self.event.place.as_ref()
    }

    /// Returns what stands behind its kind: the place of a pause, or the text of the others.
    pub(crate) fn details(&self) -> String {
        self.place().map_or_else(|| self.event.text.clone(), EventPlace::text)
    }

    /// Returns its kind and what it is about.
    pub(crate) fn title(&self) -> String {
        let (label, details) = (self.kind().label(), self.details());
        if details.is_empty() { label.to_owned() } else { format!("{label}: {details}") }
    }

    /// Returns what it says in `column`.
    pub(crate) fn text(&self, column: EventColumn) -> String {
        match column {
            EventColumn::Mark => String::new(),
            EventColumn::Event => self.title(),
            EventColumn::Time => list_time(self.time()),
            EventColumn::Duration => self.event.duration.map_or_else(String::new, list_duration),
            EventColumn::Thread => self.event.thread.map_or_else(String::new, |thread| format!("[{thread}]")),
        }
    }

    /// Returns whether one of the columns has `lowercase` in it, whatever the capitals.
    pub(crate) fn has_text(&self, lowercase: &str) -> bool {
        lowercase.is_empty() || EventColumn::ALL.into_iter().any(|column| self.text(column).to_lowercase().contains(lowercase))
    }
}
