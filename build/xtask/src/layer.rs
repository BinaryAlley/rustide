//! The [`Layer`] type.

use std::fmt;

/// One of the ordered layers of the crate graph, lowest first. A crate may depend only on crates in its own layer or a lower one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Layer {
    /// L0: ropes, immutable snapshots, edits and version mapping.
    Zero,
    /// L1: tree-sitter, the language host protocol, the debug adapter client and operating system calls.
    One,
    /// L2: the editor model, the command registry and keybindings, and theme tokens.
    Two,
    /// L3: the session, with the solution, documents, and the language host and debugger clients.
    Three,
    /// L4: the user interface shell and the headless automation interface.
    Four,
    /// One crate per feature, such as the Solution Explorer. A feature crate never depends on another feature crate.
    Features,
    /// The desktop app and the headless command-line app.
    Applications,
}

impl fmt::Display for Layer {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Self::Zero => "L0",
            Self::One => "L1",
            Self::Two => "L2",
            Self::Three => "L3",
            Self::Four => "L4",
            Self::Features => "Features",
            Self::Applications => "Apps",
        };
        formatter.write_str(name)
    }
}

#[cfg(test)]
#[path = "../tests/unit/layer.rs"]
mod tests;
