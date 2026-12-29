//! The [`LabelRow`] type: a label in the list of the dialog Edit breakpoint labels (BREAKPOINT-069).

use std::collections::HashSet;

use serde_json::{Value, json};

/// How many of the breakpoints that the dialog is about have a label.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LabelCheck {
    /// All of them have it.
    On,
    /// Some have it, and the others do not.
    Some,
    /// None has it.
    Off,
}

impl LabelCheck {
    /// Returns the check of a label that `count` of `all` breakpoints have.
    pub(crate) const fn of(count: usize, all: usize) -> Self {
        if count == 0 {
            Self::Off
        } else if count < all {
            Self::Some
        } else {
            Self::On
        }
    }

    /// Returns what the state calls it.
    const fn name(self) -> &'static str {
        match self {
            Self::On => "on",
            Self::Some => "some",
            Self::Off => "off",
        }
    }
}

/// A label in the list, with its check box.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LabelRow {
    /// The label.
    label: String,
    /// How its check box was when the dialog opened.
    before: LabelCheck,
    /// How its check box is.
    check: LabelCheck,
    /// Whether it was added in the dialog, so that everybody who is given the dialog knows it.
    is_added: bool,
}

impl LabelRow {
    /// Creates the row of `label`, which a breakpoint has, with `check` in its check box.
    pub(crate) const fn new(label: String, check: LabelCheck) -> Self {
        Self { label, before: check, check, is_added: false }
    }

    /// Creates the row of `label`, which no breakpoint has yet and which was added in the dialog.
    pub(crate) const fn added(label: String) -> Self {
        Self { label, before: LabelCheck::Off, check: LabelCheck::On, is_added: true }
    }

    /// Returns the label.
    pub(crate) fn label(&self) -> &str {
        &self.label
    }

    /// Returns how its check box is.
    pub(crate) const fn check(&self) -> LabelCheck {
        self.check
    }

    /// Returns whether this is the label `label`, whatever its capitals.
    pub(crate) fn is_called(&self, label: &str) -> bool {
        self.label.to_lowercase() == label.trim().to_lowercase()
    }

    /// Returns whether whoever is given only the labels `given`, which are in small letters, may know of this one. With `None` everything is given.
    pub(crate) fn is_given(&self, given: Option<&HashSet<String>>) -> bool {
        self.is_added || given.is_none_or(|labels| labels.contains(&self.label.to_lowercase()))
    }

    /// Returns whether the label is to be taken from the breakpoints that have it.
    pub(crate) fn is_taken_away(&self) -> bool {
        self.check == LabelCheck::Off && self.before != LabelCheck::Off
    }

    /// Checks the label, because it was added in the dialog although it is in the list.
    pub(crate) const fn add(&mut self) {
        self.check = LabelCheck::On;
        self.is_added = true;
    }

    /// Unchecks the label when it is checked, and checks it otherwise.
    pub(crate) const fn toggle(&mut self) {
        self.check = match self.check {
            LabelCheck::On => LabelCheck::Off,
            LabelCheck::Some | LabelCheck::Off => LabelCheck::On,
        };
    }

    /// Returns the row as state.
    pub(crate) fn state(&self) -> Value {
        json!({ "label": self.label, "check": self.check.name() })
    }
}

#[cfg(test)]
#[path = "../tests/unit/label_row.rs"]
mod tests;
