//! The [`AnySetting`] trait.

use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;

use crate::{Setting, allowed_values::AllowedValues};

/// A registered setting whatever the type of its value is: what can be said about it and about a value that the settings file or the options window has for it.
pub(crate) trait AnySetting {
    /// Returns the name in the settings file.
    fn name(&self) -> &'static str;

    /// Returns what the setting decides, in a sentence.
    fn description(&self) -> &'static str;

    /// Returns the default, or null when it cannot be written as JSON.
    fn default_value(&self) -> Value;

    /// Returns whether `value` is another value than the default.
    ///
    /// # Errors
    ///
    /// Returns why `value` is not a value of the setting.
    fn differs_from_default(&self, value: &Value) -> Result<bool, String>;

    /// Returns what the setting allows.
    fn allowed(&self) -> AllowedValues;
}

impl<T: PartialEq + Serialize + DeserializeOwned> AnySetting for Setting<T> {
    fn name(&self) -> &'static str {
        self.name
    }

    fn description(&self) -> &'static str {
        self.description
    }

    fn default_value(&self) -> Value {
        serde_json::to_value(&self.default).unwrap_or_default()
    }

    fn differs_from_default(&self, value: &Value) -> Result<bool, String> {
        T::deserialize(value).map(|chosen| chosen != self.default).map_err(|error| error.to_string())
    }

    fn allowed(&self) -> AllowedValues {
        AllowedValues::of::<T>(&self.default_value(), &|value| T::deserialize(value).is_ok())
    }
}
