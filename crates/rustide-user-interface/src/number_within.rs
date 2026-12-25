//! The [`NumberWithin`] type.

/// A whole number from `MINIMUM` to `MAXIMUM`, as a setting takes one ([`crate::Setting`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(try_from = "u16", into = "u16")]
pub(crate) struct NumberWithin<const MINIMUM: u16, const MAXIMUM: u16>(u16);

impl<const MINIMUM: u16, const MAXIMUM: u16> NumberWithin<MINIMUM, MAXIMUM> {
    /// Returns `number`, or the limit that is closest to it.
    pub(crate) const fn nearest(number: u16) -> Self {
        if number < MINIMUM {
            Self(MINIMUM)
        } else if number > MAXIMUM {
            Self(MAXIMUM)
        } else {
            Self(number)
        }
    }

    /// Returns the number.
    pub(crate) const fn get(self) -> u16 {
        self.0
    }
}

impl<const MINIMUM: u16, const MAXIMUM: u16> From<NumberWithin<MINIMUM, MAXIMUM>> for u16 {
    fn from(number: NumberWithin<MINIMUM, MAXIMUM>) -> Self {
        number.0
    }
}

impl<const MINIMUM: u16, const MAXIMUM: u16> TryFrom<u16> for NumberWithin<MINIMUM, MAXIMUM> {
    type Error = String;

    fn try_from(number: u16) -> Result<Self, Self::Error> {
        if (MINIMUM..=MAXIMUM).contains(&number) { Ok(Self(number)) } else { Err(format!("{number} is not from {MINIMUM} to {MAXIMUM}")) }
    }
}

#[cfg(test)]
#[path = "../tests/unit/number_within.rs"]
mod tests;
