//! The [`CrateRole`] type.

use crate::Layer;

/// The role of every crate in the workspace. This list is where AGENTS.md rule 21 places each crate in a layer; a new crate is added here.
const CRATE_ROLES: [(&str, CrateRole); 46] = [
    ("rustide-text", CrateRole::Layered(Layer::Zero)),
    ("rustide-syntax", CrateRole::Layered(Layer::One)),
    ("rustide-language", CrateRole::Layered(Layer::One)),
    ("rustide-host-protocol", CrateRole::Layered(Layer::One)),
    ("rustide-debug-adapter", CrateRole::Layered(Layer::One)),
    ("rustide-debug-console", CrateRole::Layered(Layer::One)),
    ("rustide-platform", CrateRole::Layered(Layer::One)),
    ("rustide-process-diagnostics", CrateRole::Layered(Layer::One)),
    ("rustide-text-search", CrateRole::Layered(Layer::One)),
    ("rustide-heap-snapshot", CrateRole::Layered(Layer::One)),
    ("rustide-editor", CrateRole::Layered(Layer::Two)),
    ("rustide-commands", CrateRole::Layered(Layer::Two)),
    ("rustide-theme", CrateRole::Layered(Layer::Two)),
    ("rustide-workspace", CrateRole::Layered(Layer::Three)),
    ("rustide-user-interface", CrateRole::Layered(Layer::Four)),
    ("rustide-editor-view", CrateRole::Layered(Layer::Four)),
    ("rustide-automation", CrateRole::Layered(Layer::Four)),
    ("rustide-bookmarks", CrateRole::Layered(Layer::Features)),
    ("rustide-code-coverage", CrateRole::Layered(Layer::Features)),
    ("rustide-breakpoints", CrateRole::Layered(Layer::Features)),
    ("rustide-build", CrateRole::Layered(Layer::Features)),
    ("rustide-call-stack-window", CrateRole::Layered(Layer::Features)),
    ("rustide-solution-explorer", CrateRole::Layered(Layer::Features)),
    ("rustide-task-list-window", CrateRole::Layered(Layer::Features)),
    ("rustide-csharp", CrateRole::Layered(Layer::Features)),
    ("rustide-diagnostic-tools-window", CrateRole::Layered(Layer::Features)),
    ("rustide-exception-settings-window", CrateRole::Layered(Layer::Features)),
    ("rustide-find-in-files", CrateRole::Layered(Layer::Features)),
    ("rustide-git", CrateRole::Layered(Layer::Features)),
    ("rustide-go-to-all", CrateRole::Layered(Layer::Features)),
    ("rustide-error-list-window", CrateRole::Layered(Layer::Features)),
    ("rustide-immediate-window", CrateRole::Layered(Layer::Features)),
    ("rustide-memory-profiler-window", CrateRole::Layered(Layer::Features)),
    ("rustide-new-project", CrateRole::Layered(Layer::Features)),
    ("rustide-output-window", CrateRole::Layered(Layer::Features)),
    ("rustide-packages-window", CrateRole::Layered(Layer::Features)),
    ("rustide-processes-window", CrateRole::Layered(Layer::Features)),
    ("rustide-project-properties", CrateRole::Layered(Layer::Features)),
    ("rustide-quick-find", CrateRole::Layered(Layer::Features)),
    ("rustide-test-explorer", CrateRole::Layered(Layer::Features)),
    ("rustide-containers-window", CrateRole::Layered(Layer::Features)),
    ("rustide-variables-window", CrateRole::Layered(Layer::Features)),
    ("rustide", CrateRole::Layered(Layer::Applications)),
    ("rustide-cli", CrateRole::Layered(Layer::Applications)),
    ("rustide-testkit", CrateRole::TestSupport),
    ("xtask", CrateRole::BuildTooling),
];

/// What a crate is for, which decides what it may depend on and what may depend on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum CrateRole {
    /// A crate in one of the ordered layers.
    Layered(Layer),
    /// The test support crate. Other crates use it only as a dev-dependency or behind their `fixtures` feature.
    TestSupport,
    /// The repository's build tooling. No crate depends on it.
    BuildTooling,
}

impl CrateRole {
    /// Returns the role of the crate named `crate_name`, or `None` when the layer table does not list it.
    pub(crate) fn of_crate(crate_name: &str) -> Option<Self> {
        CRATE_ROLES.iter().find(|(name, _)| *name == crate_name).map(|(_, role)| *role)
    }
}

#[cfg(test)]
#[path = "../tests/unit/crate_role.rs"]
mod tests;
