//! The [`LongMessageReader`] type.

use crate::{DebugAdapterError, long_message::LongMessage};

/// The longest name or value of a field that is looked at, in bytes. The names and values that count are far shorter, also when each of their letters is
/// written as an escape.
const LONGEST_WORD: usize = 128;

/// Finds out what a message of the debugger is while it passes in pieces, for one that is too long to be kept (DEBUGRUN-026).
///
/// Only the fields at the top level of the message count, wherever they stand there: what looks like one inside of a text or of a nested value does not. No
/// more than [`LONGEST_WORD`] of the message is kept at a time. Beyond the fields that count, the message is not checked for being valid.
#[derive(Debug)]
pub(crate) struct LongMessageReader {
    /// Where in the message the next byte is.
    place: Place,
    /// The field whose value comes next or is being passed.
    field: Field,
    /// The beginning of the name or value that is being passed, without its quotation marks, if it can count.
    word: Vec<u8>,
    /// Whether the byte before was a backslash that belongs to the next one.
    is_escaped: bool,
    /// Whether the next byte of a nested value is inside of a text.
    is_in_nested_text: bool,
    /// How many brackets of a nested value are open.
    depth: u64,
    /// The kind of the message, once it was told.
    kind: Option<Kind>,
    /// The sequence number of the request that the message answers, once it was told.
    request_sequence: Option<u64>,
    /// What was told of the name of the event that the message is.
    event_name: EventName,
}

impl LongMessageReader {
    /// Creates the reader of a message of which nothing has passed.
    pub(crate) const fn new() -> Self {
        Self {
            place: Place::BeforeMessage,
            field: Field::Other,
            word: Vec::new(),
            is_escaped: false,
            is_in_nested_text: false,
            depth: 0,
            kind: None,
            request_sequence: None,
            event_name: EventName::Missing,
        }
    }

    /// Takes the next `piece` of the message, which can end anywhere, also inside of a character.
    ///
    /// # Errors
    ///
    /// Returns [`DebugAdapterError::MalformedMessage`] when the message has turned out not to tell plainly what it is.
    pub(crate) fn take(&mut self, piece: &[u8]) -> Result<(), DebugAdapterError> {
        let mut rest = piece;
        while let [byte, behind @ ..] = rest {
            rest = behind;
            self.take_byte(*byte)?;
            if self.is_passing_text() {
                let letter_count = rest.iter().position(|letter| matches!(letter, b'"' | b'\\')).unwrap_or(rest.len());
                rest = rest.get(letter_count..).unwrap_or_default();
            }
        }
        Ok(())
    }

    /// Returns what the message was, once all of it has passed.
    ///
    /// # Errors
    ///
    /// Returns [`DebugAdapterError::MalformedMessage`] when the message did not tell what it is, or whose answer.
    pub(crate) fn finish(self) -> Result<LongMessage, DebugAdapterError> {
        self.told_message()
    }

    /// Returns what the message has told so far.
    fn told_message(&self) -> Result<LongMessage, DebugAdapterError> {
        match (self.kind, self.request_sequence) {
            (Some(Kind::Event), _) => match &self.event_name {
                EventName::Missing => Ok(LongMessage::Event { name: None }),
                EventName::Told(name) => Ok(LongMessage::Event { name: name.clone() }),
                EventName::Twice => Err(unclear("gives the name of its event twice")),
            },
            (Some(Kind::Answer), Some(request_sequence)) => Ok(LongMessage::Answer { request_sequence }),
            (Some(Kind::Answer), None) => Err(unclear("does not say which request it answers")),
            (None, _) => Err(unclear("does not say of which kind it is")),
        }
    }

    /// Returns whether the next bytes are letters of a text that does not count, so that nothing happens before the next quotation mark or backslash.
    fn is_passing_text(&self) -> bool {
        let is_in_text = match self.place {
            Place::InText => self.field == Field::Other,
            Place::InNested => self.is_in_nested_text,
            Place::BeforeMessage
            | Place::BeforeName
            | Place::InName
            | Place::BehindName
            | Place::BeforeValue
            | Place::InWord
            | Place::BehindValue
            | Place::BehindMessage => false,
        };
        is_in_text && !self.is_escaped
    }

    /// Takes the next byte of the message.
    fn take_byte(&mut self, byte: u8) -> Result<(), DebugAdapterError> {
        let is_space = matches!(byte, b' ' | b'\t' | b'\r' | b'\n');
        match self.place {
            Place::InName | Place::InText => return self.take_letter(byte),
            Place::InNested => self.take_nested(byte),
            Place::InWord => return self.take_word_byte(byte, is_space),
            Place::BehindMessage => {}
            Place::BeforeMessage | Place::BeforeName | Place::BehindName | Place::BeforeValue | Place::BehindValue if is_space => {}
            Place::BeforeMessage if byte == b'{' => self.place = Place::BeforeName,
            Place::BeforeName if byte == b'"' => {
                self.word.clear();
                self.place = Place::InName;
            }
            Place::BehindName if byte == b':' => self.place = Place::BeforeValue,
            Place::BeforeValue => return self.begin_value(byte),
            Place::BehindValue if byte == b',' => self.place = Place::BeforeName,
            // The message ends here, or is not valid from here on.
            Place::BeforeMessage | Place::BeforeName | Place::BehindName | Place::BehindValue => return self.end_message(),
        }
        Ok(())
    }

    /// Takes that nothing more of the message can count. It must have told by now what it is.
    fn end_message(&mut self) -> Result<(), DebugAdapterError> {
        self.place = Place::BehindMessage;
        self.told_message().map(|_| ())
    }

    /// Takes the first byte of the value of the field.
    fn begin_value(&mut self, byte: u8) -> Result<(), DebugAdapterError> {
        self.word.clear();
        match byte {
            b'"' => self.place = Place::InText,
            b'{' | b'[' => {
                self.check_can_be_other()?;
                self.depth = 1;
                self.is_in_nested_text = false;
                self.place = Place::InNested;
            }
            b'}' | b']' | b',' | b':' => {
                self.check_can_be_other()?;
                return self.end_message();
            }
            _ => {
                self.keep(byte);
                self.place = Place::InWord;
            }
        }
        Ok(())
    }

    /// Checks that the value of the field may be something else than a text or a number, because the field does not count.
    fn check_can_be_other(&self) -> Result<(), DebugAdapterError> {
        match self.field {
            Field::Kind => Err(unclear("does not give its kind as a text")),
            Field::RequestSequence => Err(unclear("does not give the number of its request as a number")),
            Field::EventName | Field::Other => Ok(()),
        }
    }

    /// Takes a byte of a name or of a text at the top level.
    fn take_letter(&mut self, byte: u8) -> Result<(), DebugAdapterError> {
        if self.is_escaped {
            self.is_escaped = false;
        } else if byte == b'"' {
            return if self.place == Place::InName { self.end_name() } else { self.end_text() };
        } else {
            self.is_escaped = byte == b'\\';
        }
        self.keep(byte);
        Ok(())
    }

    /// Takes a byte of a nested value, of which only the end counts.
    const fn take_nested(&mut self, byte: u8) {
        if self.is_escaped {
            self.is_escaped = false;
        } else if self.is_in_nested_text {
            self.is_escaped = byte == b'\\';
            self.is_in_nested_text = byte != b'"';
        } else {
            match byte {
                b'"' => self.is_in_nested_text = true,
                b'{' | b'[' => self.depth = self.depth.saturating_add(1),
                b'}' | b']' => {
                    self.depth = self.depth.saturating_sub(1);
                    if self.depth == 0 {
                        self.place = Place::BehindValue;
                    }
                }
                _ => {}
            }
        }
    }

    /// Takes a byte of a value that is neither a text nor nested, or, as `is_space` tells among others, the one behind it.
    fn take_word_byte(&mut self, byte: u8, is_space: bool) -> Result<(), DebugAdapterError> {
        if !is_space && !matches!(byte, b',' | b'}') {
            self.keep(byte);
            return Ok(());
        }
        match self.field {
            Field::Kind => return Err(unclear("does not give its kind as a text")),
            Field::RequestSequence => {
                let number = serde_json::from_slice(&self.word).map_err(|_| unclear("does not give the number of its request as a number"))?;
                self.request_sequence = Some(number);
            }
            Field::EventName | Field::Other => {}
        }
        self.place = Place::BehindValue;
        self.take_byte(byte)
    }

    /// Takes that the name of a field has ended.
    fn end_name(&mut self) -> Result<(), DebugAdapterError> {
        self.place = Place::BehindName;
        let is_plain = !self.word.contains(&b'\\');
        self.field = if is_plain { Field::named(&self.word) } else { text_of(&self.word).map_or(Field::Other, |name| Field::named(name.as_bytes())) };
        let (counts, is_told) = match self.field {
            Field::Kind => (true, self.kind.is_some()),
            Field::RequestSequence => (true, self.request_sequence.is_some()),
            Field::EventName => {
                // Whether a second name matters is known only with the kind of the message, which can come later.
                self.event_name = if self.event_name == EventName::Missing { EventName::Told(None) } else { EventName::Twice };
                (false, false)
            }
            Field::Other => (false, false),
        };
        if is_told {
            return Err(unclear("gives its kind or the number of its request twice"));
        }
        if counts && !is_plain {
            return Err(unclear("does not name its kind or the number of its request plainly"));
        }
        Ok(())
    }

    /// Takes that the text which is the value of the field has ended.
    fn end_text(&mut self) -> Result<(), DebugAdapterError> {
        self.place = Place::BehindValue;
        match self.field {
            Field::Kind => {
                self.kind = Some(match self.word.as_slice() {
                    b"response" => Kind::Answer,
                    b"event" => Kind::Event,
                    b"request" => return Err(unclear("is a request")),
                    _ => return Err(unclear("is of a kind that is not known")),
                });
            }
            Field::RequestSequence => return self.check_can_be_other(),
            Field::EventName => {
                if let EventName::Told(name) = &mut self.event_name {
                    *name = text_of(&self.word);
                }
            }
            Field::Other => {}
        }
        Ok(())
    }

    /// Keeps `byte` of the name or value that is being passed, if that can count and is not too long for it.
    fn keep(&mut self, byte: u8) {
        if (self.place == Place::InName || self.field != Field::Other) && self.word.len() <= LONGEST_WORD {
            self.word.push(byte);
        }
    }
}

/// Where in a message a byte is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    /// Before the bracket that opens the message.
    BeforeMessage,
    /// Where the name of a field begins.
    BeforeName,
    /// Inside of the name of a field.
    InName,
    /// Between the name of a field and the colon.
    BehindName,
    /// Between the colon and the value.
    BeforeValue,
    /// Inside of a text that is the value of a field.
    InText,
    /// Inside of a value that is neither a text nor nested, such as a number.
    InWord,
    /// Inside of a list or an object that is the value of a field.
    InNested,
    /// Behind the value of a field.
    BehindValue,
    /// Where nothing counts any more.
    BehindMessage,
}

/// A field at the top level of a message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Field {
    /// The kind of the message.
    Kind,
    /// The sequence number of the request that the message answers.
    RequestSequence,
    /// The name of the event that the message is.
    EventName,
    /// Any other field, which does not count.
    Other,
}

impl Field {
    /// Returns the field with the name `name`.
    const fn named(name: &[u8]) -> Self {
        match name {
            b"type" => Self::Kind,
            b"request_seq" => Self::RequestSequence,
            b"event" => Self::EventName,
            _ => Self::Other,
        }
    }
}

/// A kind of message that can be read past.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// The answer to a request.
    Answer,
    /// An event.
    Event,
}

/// What a message told of the name of the event that it is.
#[derive(Debug, Clone, PartialEq, Eq)]
enum EventName {
    /// Nothing.
    Missing,
    /// The name, once; `None` when it is no valid text or too long to be one that is known.
    Told(Option<String>),
    /// More than one name.
    Twice,
}

/// Returns the text that stands as `word` between quotation marks; `None` when it is no valid text or was cut off.
fn text_of(word: &[u8]) -> Option<String> {
    let quoted = [b"\"", word, b"\""].concat();
    if word.len() > LONGEST_WORD { None } else { serde_json::from_slice(&quoted).ok() }
}

/// Returns the error for a very long message with `reason` wrong with it.
fn unclear(reason: &str) -> DebugAdapterError {
    DebugAdapterError::MalformedMessage { reason: format!("a very long one that {reason}") }
}

#[cfg(test)]
#[path = "../tests/unit/long_message_reader.rs"]
mod tests;
