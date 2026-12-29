//! What describes a row of the page: [`PropertyRow`] and its parts (PROJPROP-020). Nothing in the crate knows a single row; all that differs is said here.

use rustide_workspace::BuildEvent;

use crate::{package_license::LicenseKind, packed_file::PackedKind};

/// A category of the page, which has a large heading (PROJPROP-003).
#[derive(Debug)]
pub(crate) struct PropertyCategory {
    /// Its name.
    pub(crate) name: &'static str,
    /// Its sections, in order.
    pub(crate) sections: &'static [PropertySection],
}

/// A section of a category, whose name stands left of its rows.
#[derive(Debug)]
pub(crate) struct PropertySection {
    /// Its name.
    pub(crate) name: &'static str,
    /// Its rows, in order.
    pub(crate) rows: &'static [PropertyRow],
}

/// One row: a setting of the project file.
#[derive(Debug)]
pub(crate) struct PropertyRow {
    /// What the commands and the state call it, which never changes.
    pub(crate) id: &'static str,
    /// Its name.
    pub(crate) name: &'static str,
    /// What it does, in Rustide's own words.
    pub(crate) description: &'static str,
    /// Which part of the project file it is.
    pub(crate) source: RowSource,
    /// How it is changed.
    pub(crate) control: RowControl,
    /// Whether its value can differ between configurations.
    pub(crate) variation: RowVariation,
    /// When it shows (PROJPROP-025).
    pub(crate) shown_when: RowCondition,
    /// The value that holds when the project has none, if MSBuild or the compiler takes one that is known.
    pub(crate) when_empty: Option<&'static str>,
    /// The page of the public documentation behind its question mark, if it has one.
    pub(crate) documentation: Option<&'static str>,
}

impl PropertyRow {
    /// Returns a row for the property `name`, whose value can vary and which always shows.
    pub(crate) const fn of_property(id: &'static str, label: &'static str, name: &'static str, control: RowControl, description: &'static str) -> Self {
        Self {
            id,
            name: label,
            description,
            source: RowSource::Property(name),
            control,
            variation: RowVariation::Possible,
            shown_when: RowCondition::Always,
            when_empty: None,
            documentation: None,
        }
    }

    /// Returns the row with `source`.
    pub(crate) const fn with_source(mut self, source: RowSource) -> Self {
        self.source = source;
        self
    }

    /// Returns the row with `variation`.
    pub(crate) const fn varying(mut self, variation: RowVariation) -> Self {
        self.variation = variation;
        self
    }

    /// Returns the row, which shows only when `condition` holds.
    pub(crate) const fn shown_when(mut self, condition: RowCondition) -> Self {
        self.shown_when = condition;
        self
    }

    /// Returns the row, for which `value` holds when the project has none.
    pub(crate) const fn when_empty(mut self, value: &'static str) -> Self {
        self.when_empty = Some(value);
        self
    }

    /// Returns the row with a question mark that opens `address`.
    pub(crate) const fn documented_at(mut self, address: &'static str) -> Self {
        self.documentation = Some(address);
        self
    }

    /// Returns the name of the MSBuild property behind the row, if it is one alone.
    pub(crate) const fn property(&self) -> Option<&'static str> {
        match self.source {
            RowSource::Property(name) => Some(name),
            RowSource::Framework(_) => Some("TargetFramework"),
            RowSource::Event(_) | RowSource::License | RowSource::Usings => None,
        }
    }
}

/// Which part of the project file a row is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RowSource {
    /// The MSBuild property with this name.
    Property(&'static str),
    /// A part of the target framework.
    Framework(FrameworkPart),
    /// The commands that run at an event of the build.
    Event(BuildEvent),
    /// How the package names its license, which decides which property has it.
    License,
    /// The global usings, which are items.
    Usings,
}

/// A part of the value of `TargetFramework`, as in `net9.0-windows10.0.19041.0`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FrameworkPart {
    /// The version of .NET, as in `net9.0`.
    Version,
    /// The operating system, as in `windows`.
    System,
    /// The version of the operating system, as in `10.0.19041.0`.
    SystemVersion,
}

/// One entry of a list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RowChoice {
    /// What is written. Nothing takes the entry out of the project file.
    pub(crate) value: &'static str,
    /// What the list shows.
    pub(crate) label: &'static str,
}

/// How a row is changed (PROJPROP-020).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RowControl {
    /// A drop-down list of these entries.
    List(&'static [RowChoice]),
    /// A drop-down list of the types with a start of a program, which the language host finds.
    StartupObjects,
    /// A text box.
    Text,
    /// A larger text box for several lines.
    SeveralLines,
    /// A check box, with what it writes when it is on and when it is off.
    Check {
        /// The value when it is on.
        on: &'static str,
        /// The value when it is off.
        off: &'static str,
    },
    /// A text box with "Browse...".
    Browse(BrowsedKind),
    /// The symbols that the project adds to those that it has anyway, separated by semicolons.
    Symbols,
    /// The table of the global usings, with a line for a new one.
    Usings,
}

/// What "Browse..." asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BrowsedKind {
    /// A file.
    File,
    /// A folder.
    Folder,
    /// A file in the folder of the project that goes into its package.
    Packed(PackedKind),
}

/// Whether the value of a row can differ between configurations (PROJPROP-024).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RowVariation {
    /// It has one value for all.
    Never,
    /// It has one until the user lets it vary.
    Possible,
    /// It has one for each configuration until the user wants one for all.
    ByConfiguration,
}

/// When a row shows (PROJPROP-025).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RowCondition {
    /// Always.
    Always,
    /// When the project makes a program.
    Program,
    /// When Windows is chosen as the operating system.
    WindowsChosen,
    /// When the property with this name is `true`.
    Checked(&'static str),
    /// When the package names its license in this way.
    License(LicenseKind),
}
