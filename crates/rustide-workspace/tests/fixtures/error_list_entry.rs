//! The [`ErrorListEntryFixture`] type.

use std::path::PathBuf;

use rustide_testkit::{DeterministicRandom, Override};

use crate::{EntryPlace, EntryProject, ErrorListEntry, Severity, SourcePosition};

/// The severities an entry can have.
const SEVERITIES: [Severity; 3] = [Severity::Error, Severity::Warning, Severity::Message];

/// Creates [`ErrorListEntry`] values for tests, as a build reports them. No file they name exists.
#[derive(Debug, Default)]
pub struct ErrorListEntryFixture {
    /// The random source for generated values.
    random: DeterministicRandom,
}

impl ErrorListEntryFixture {
    /// Creates an entry with every field random.
    pub fn create(&mut self) -> ErrorListEntry {
        self.create_with(ErrorListEntryOverrides::default())
    }

    /// Creates an entry from the values pinned in `overrides`, and random values for the rest.
    pub fn create_with(&mut self, overrides: ErrorListEntryOverrides) -> ErrorListEntry {
        let severity = overrides.severity.resolve(|| SEVERITIES.get(self.random.usize_in(0..=2)).copied().unwrap_or(Severity::Error));
        let code = overrides.code.resolve(|| self.optional(|random| format!("CS{:04}", random.usize_in(1..=9_999))));
        let description = overrides.description.resolve(|| self.random.text(1..=80));
        let project = overrides.project.resolve(|| {
            self.optional(|random| {
                let name = random.identifier(1..=12);
                EntryProject { path: PathBuf::from(format!("/shop/{name}/{name}.csproj")), name }
            })
        });
        let place = overrides.place.resolve(|| {
            self.optional(|random| {
                let path = PathBuf::from(format!("/shop/{}.cs", random.identifier(1..=12)));
                let [line, column] = [random.usize_in(1..=5_000), random.usize_in(1..=120)].map(|number| u32::try_from(number).unwrap_or(u32::MAX));
                EntryPlace { path, start: Some(SourcePosition { line, column: Some(column) }), end: None }
            })
        });
        let tool = overrides.tool.resolve(|| self.optional(|random| random.identifier(1..=8)));
        let help_address = overrides.help_address.resolve(|| self.optional(|random| format!("https://example.com/{}", random.identifier(1..=8))));
        let explanation = overrides.explanation.resolve(|| self.optional(|random| random.text(1..=80)));
        ErrorListEntry { severity, code, description, project, place, tool, help_address, explanation }
    }

    /// Creates `count` entries with random values.
    pub fn create_many(&mut self, count: usize) -> Vec<ErrorListEntry> {
        (0..count).map(|_| self.create()).collect()
    }

    /// Returns what `create` returns, or nothing.
    fn optional<T>(&mut self, create: impl FnOnce(&mut DeterministicRandom) -> T) -> Option<T> {
        let is_present = self.random.usize_in(0..=1) == 1;
        is_present.then(|| create(&mut self.random))
    }
}

/// The values to pin when [`ErrorListEntryFixture::create_with`] creates an [`ErrorListEntry`]. Every field left at [`Override::Random`] gets a random valid
/// value.
#[derive(Debug, Default)]
pub struct ErrorListEntryOverrides {
    /// How serious the entry is.
    pub severity: Override<Severity>,
    /// Its code.
    pub code: Override<Option<String>>,
    /// What it says.
    pub description: Override<String>,
    /// The project it belongs to.
    pub project: Override<Option<EntryProject>>,
    /// The place it points to.
    pub place: Override<Option<EntryPlace>>,
    /// The program or task it comes from.
    pub tool: Override<Option<String>>,
    /// The address of its documentation.
    pub help_address: Override<Option<String>>,
    /// The explanation of the rule that found it.
    pub explanation: Override<Option<String>>,
}
