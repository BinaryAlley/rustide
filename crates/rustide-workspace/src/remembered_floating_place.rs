//! The [`RememberedFloatingPlace`] type.

use serde_json::{Value, json};

/// The field with the left edge.
const LEFT: &str = "x";
/// The field with the top edge.
const TOP: &str = "y";
/// The field with the width.
const WIDTH: &str = "width";
/// The field with the height.
const HEIGHT: &str = "height";
/// The field with the name of the monitor.
const MONITOR: &str = "monitor";

/// Where a document floated and how large it was, in logical pixels of its monitor (SOLSTATE-036).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RememberedFloatingPlace {
    /// The left edge.
    pub x: i16,
    /// The top edge.
    pub y: i16,
    /// The width, which is above zero.
    pub width: i16,
    /// The height, which is above zero.
    pub height: i16,
    /// The name of the monitor, if it was known.
    pub monitor: Option<String>,
}

impl RememberedFloatingPlace {
    /// Returns the place as it is remembered.
    pub(crate) fn to_json(&self) -> Value {
        json!({ LEFT: self.x, TOP: self.y, WIDTH: self.width, HEIGHT: self.height, MONITOR: self.monitor })
    }

    /// Returns the place that `value` holds, or `None` when it makes no sense: a number is missing or too large, or a size is not above zero.
    pub(crate) fn from_json(value: &Value) -> Option<Self> {
        let number = |field: &str| value.get(field).and_then(Value::as_i64).and_then(|number| i16::try_from(number).ok());
        let (width, height) = (number(WIDTH)?, number(HEIGHT)?);
        let monitor = value.get(MONITOR).and_then(Value::as_str).map(str::to_owned);
        (width > 0 && height > 0).then_some(Self { x: number(LEFT)?, y: number(TOP)?, width, height, monitor })
    }
}
