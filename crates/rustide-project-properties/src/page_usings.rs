//! What the table of global usings shows and what is typed in it: [`ShownUsing`] and [`PageUsings`] (PROJPROP-043).

use std::collections::BTreeMap;

use rustide_workspace::GlobalUsing;
use serde_json::{Value, json};

/// A line of the table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ShownUsing {
    /// The using.
    pub(crate) using: GlobalUsing,
    /// Who names it.
    pub(crate) origin: UsingOrigin,
}

/// Who names a using of the table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum UsingOrigin {
    /// The project file, in an entry that the table can change.
    Own,
    /// The project file, in an entry that says more than the table can.
    OwnByHand,
    /// Another file: one of the solution, with a sentence that names it, or .NET.
    Imported(Option<String>),
}

impl ShownUsing {
    /// Returns whether the project file names it.
    pub(crate) fn is_own(&self) -> bool {
        !matches!(self.origin, UsingOrigin::Imported(_))
    }

    /// Returns whether the table can change it.
    pub(crate) fn can_change(&self) -> bool {
        self.origin == UsingOrigin::Own
    }

    /// Returns where it comes from or how it is changed, if that has to be said.
    pub(crate) fn note(&self) -> Option<String> {
        match &self.origin {
            UsingOrigin::Own => None,
            UsingOrigin::OwnByHand => Some("Changed in the project file".to_owned()),
            UsingOrigin::Imported(place) => place.clone(),
        }
    }
}

/// A part of the table that takes the focus. An own using is named by its place among the own ones, which it keeps while it is changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum UsingControl {
    /// The box for the name of a new one.
    NewName,
    /// The box for its alias.
    NewAlias,
    /// The check box that makes it static.
    NewStatic,
    /// The check box that shows the imported ones.
    ShowImported,
    /// The box for the name of an own one.
    Name(usize),
    /// The box for its alias.
    Alias(usize),
    /// Its check box.
    Static(usize),
}

impl UsingControl {
    /// Returns whether a text is typed in it.
    pub(crate) const fn is_box(self) -> bool {
        match self {
            Self::NewName | Self::NewAlias | Self::Name(_) | Self::Alias(_) => true,
            Self::NewStatic | Self::ShowImported | Self::Static(_) => false,
        }
    }

    /// Returns the place of the own using that it is about, or `None` for one of a new using.
    pub(crate) const fn place(self) -> Option<usize> {
        match self {
            Self::Name(place) | Self::Alias(place) | Self::Static(place) => Some(place),
            Self::NewName | Self::NewAlias | Self::NewStatic | Self::ShowImported => None,
        }
    }

    /// Returns what tests find it as.
    pub(crate) fn selector(self) -> String {
        match self {
            Self::NewName => "project-using-new-name".to_owned(),
            Self::NewAlias => "project-using-new-alias".to_owned(),
            Self::NewStatic => "project-using-new-static".to_owned(),
            Self::ShowImported => "project-using-show-imported".to_owned(),
            Self::Name(place) => format!("project-using-name-{place}"),
            Self::Alias(place) => format!("project-using-alias-{place}"),
            Self::Static(place) => format!("project-using-static-{place}"),
        }
    }
}

/// What a page has of its table beside what the files say.
#[derive(Debug)]
pub(crate) struct PageUsings {
    /// Whether the imported ones show.
    pub(crate) shows_imported: bool,
    /// Whether the new one is to be static.
    pub(crate) is_new_static: bool,
    /// The texts that are typed and not accepted yet (PROJPROP-030).
    typed: BTreeMap<UsingControl, String>,
}

impl Default for PageUsings {
    fn default() -> Self {
        Self { shows_imported: true, is_new_static: false, typed: BTreeMap::new() }
    }
}

impl PageUsings {
    /// Returns what is typed in `control`.
    pub(crate) fn typed(&self, control: UsingControl) -> Option<&str> {
        self.typed.get(&control).map(String::as_str)
    }

    /// Notes that `text` is typed in `control`, or nothing when that is what it shows anyway.
    pub(crate) fn note(&mut self, control: UsingControl, text: String, shown: &str) {
        if text == shown {
            self.typed.remove(&control);
        } else {
            self.typed.insert(control, text);
        }
    }

    /// Forgets what is typed in `control`.
    pub(crate) fn forget(&mut self, control: UsingControl) {
        self.typed.remove(&control);
    }

    /// Forgets what is typed for the new one, which is in the file now.
    pub(crate) fn forget_new(&mut self) {
        self.is_new_static = false;
        self.typed.retain(|control, _| control.place().is_some());
    }

    /// Forgets what is typed for own ones, whose places have changed.
    pub(crate) fn forget_own(&mut self) {
        self.typed.retain(|control, _| control.place().is_none());
    }

    /// Returns the places of the own ones for which something is typed.
    pub(crate) fn typed_places(&self) -> Vec<usize> {
        let mut places: Vec<usize> = self.typed.keys().filter_map(|control| control.place()).collect();
        places.sort_unstable();
        places.dedup();
        places
    }

    /// Returns the table with `shown` for the state.
    pub(crate) fn state(&self, shown: &[ShownUsing]) -> Value {
        let line = |(place, entry): (usize, &ShownUsing)| {
            json!({
                "using": entry.using.name,
                "alias": entry.using.alias,
                "isStatic": entry.using.is_static,
                "isSetInProject": entry.is_own(),
                "canChange": entry.can_change(),
                "note": entry.note(),
                "typedUsing": if entry.is_own() { self.typed(UsingControl::Name(place)) } else { None },
                "typedAlias": if entry.is_own() { self.typed(UsingControl::Alias(place)) } else { None },
            })
        };
        json!({
            "showsImported": self.shows_imported,
            "new": {
                "using": self.typed(UsingControl::NewName),
                "alias": self.typed(UsingControl::NewAlias),
                "isStatic": self.is_new_static,
            },
            "usings": shown.iter().enumerate().filter(|(_, entry)| self.shows_imported || entry.is_own()).map(line).collect::<Vec<Value>>(),
        })
    }
}

#[cfg(test)]
#[path = "../tests/unit/page_usings.rs"]
mod tests;
