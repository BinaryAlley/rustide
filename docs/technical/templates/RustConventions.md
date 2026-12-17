---
name: rust-conventions
description: Project-specific Rust conventions for explicit naming, types, errors, documentation, comments, file layout and manifests. Load this before writing or reviewing any .rs file or Cargo.toml. Distinguishes rules the build already enforces (rustfmt, clippy, workspace lints, cargo-deny) from judgment-based rules that need review.
---

# Rust Conventions

> This file is the canonical, tracked copy of the `rust-conventions` agent skill. The local `SKILL.md` stubs in `.claude/skills` and `.opencode/skills` point here, so the skill content is maintained in this file only. It is reference material for AI agents; the contributor-facing rules live in [CONTRIBUTING.md](../../CONTRIBUTING.md) and [AGENTS.md](../../../AGENTS.md). Test conventions live in [RustTestConventions.md](RustTestConventions.md).

The build enforces many rules through `rustfmt.toml`, `[workspace.lints]` in the root `Cargo.toml`, `clippy.toml` and `deny.toml`. The rules below are split into two groups: skip re-checking the first group (the checks already fail if it is violated), and focus review effort on the second group (no tool can evaluate these, only judgment can).

## Group 1: build-enforced (do not spend review time re-checking these, but you must still write new code following them)

Formatting, by `cargo +nightly fmt` with `rustfmt.toml`. Formatting is the only step that uses the nightly toolchain, because the import and comment options are unstable; everything else uses the toolchain pinned in `rust-toolchain.toml`.

- Lines, including comments, are at most 160 columns. Anything that fits on one line is written on one line, including parameter lists, struct literals and method chains.
- Imports are merged into one `use` per crate and grouped in three blocks: `std`, external crates, then `crate`. Each block is sorted.
- In `impl` blocks, associated types and constants come before functions.
- Comments use `//` and `///` only, never `/* */`. Code in doc comments is formatted too.
- Field init shorthand (`Self { text, version }`), the `?` operator, uppercase hex digits, LF line endings.

Lints, by `[workspace.lints]` and `clippy.toml`. Every crate sets `[lints] workspace = true`. The checks run with `-D warnings`.

- **The whole `clippy::all` and `clippy::pedantic` groups are errors**, except `must_use_candidate`. That includes: inlined format arguments (`format!("{name}")`), `# Errors` and `# Panics` sections on public functions that need them, identifiers in docs written in backticks, no casts that can truncate or lose a sign (use `try_from`), functions of at most 60 lines, at most 6 parameters.
- **No panics outside tests**: no `unwrap()` anywhere, including tests; no `expect()`, `panic!`, `todo!`, `unimplemented!` or `unreachable!`; no indexing or slicing with `[]` (use `.get()`); no slicing a string by byte range; no `unwrap()` inside a function that returns `Result`.
- **No `#[allow]`.** Silence a lint only with `#[expect(lint, reason = "...")]`, and only where AGENTS.md rule 37 permits it. `#[expect]` fails the build once the lint stops firing, so stale exceptions cannot pile up.
- **No `unsafe` code** (`unsafe_code` is denied). Only modules in `rustide-platform` may carry `#[expect(unsafe_code, reason = "...")]`. Every `unsafe` block has a `// SAFETY:` comment and contains one unsafe operation.
- **Documentation on every item**, public and private, including struct fields, enum variants and modules (`missing_docs`, `missing_docs_in_private_items`). Every public type implements `Debug`.
- **Visibility is as narrow as it can be.** `pub` only on items reachable from outside the crate; `pub(crate)` written exactly so, never `pub(in crate)`. A struct's fields are either all public or all private.
- **No single-character identifiers**, except `x` and `y` for coordinates.
- **No paths longer than two segments in code.** Import the item instead: `use std::sync::Arc;`, then `Arc::new(...)`. `use` declarations themselves are exempt.
- `Self` inside `impl` blocks, not the type's name.
- `to_owned()` turns a `&str` into a `String`, never `to_string()`. `Arc::clone(&value)` and `Rc::clone(&value)`, never `value.clone()` on a reference-counted pointer.
- Literal suffixes are separated by an underscore: `1_u32`, `0.5_f32`. Long literals are grouped: `0x9E37_79B9_7F4A_7C15`.
- Module files are `name.rs` next to a `name/` folder, never `mod.rs`.
- No `println!`, `eprintln!` or `dbg!`; log through `tracing`. No `std::process::exit`. No `std::thread::sleep`. No `std::sync::Mutex` or `std::sync::RwLock`: use `parking_lot`.
- No wildcard `_` arm when matching an enum: name every variant, so adding a variant breaks every match that must handle it.
- No `let _ =` on a value that must be used, or without a type annotation. No shadowing a binding with an unrelated value.
- Unit structs and unit variants have no brackets: `struct Marker;`, not `struct Marker {}`.

Dependencies, by `cargo deny check` with `deny.toml`:

- Licenses only from the list in AGENTS.md rule 31; no wildcard versions; crates.io only, unless `allow-git` lists the repository.

## Group 2: judgment-based (this is what review effort should focus on, a linter cannot check these)

The project's three priorities, in equal measure, are performance, architecture, and extensibility and modularity (see "What matters most" in [AGENTS.md](../../../AGENTS.md)). The first two sections below apply them to code; the rest keep code consistent.

### Performance

- **Design for the large case from the start**: a solution of 1,000 projects, a file of 100,000 lines, a line of 1 MB, a search over every file. Choose data structures and algorithms by how they behave there, not on the sample in front of you.
- **Work on the typing path is proportional to the edit, never to the document.** A keystroke updates what it touched: incremental parsing, ranges mapped forward, caches invalidated by range. Nothing rescans, re-highlights or re-lays-out a whole document per keystroke.
- **Rendering does only what changed.** Layout and text shaping are cached and reused across frames; nothing that could be reused is recomputed or reallocated per frame.
- **Large data is shared, not copied**: immutable snapshots behind `Arc`, borrowed slices, ranges into existing text. A `clone()` of a large structure, or of a `String` or `Vec` on a hot path, needs a reason, and `clone()` is never the fix for a borrow-checker error when a borrow or a restructuring works.
- **Hot paths do not allocate per item** when a buffer can be reused, and do not collect into an intermediate `Vec` that is only iterated once.
- **Slow or blocking work runs off the UI thread** (AGENTS.md rule 24), and results arrive asynchronously, versioned (rule 25).
- **Measure before tuning, and keep the numbers.** A change that claims a speed-up shows a benchmark or a `cargo xtask perf` result; a change to the editor, rendering or the typing path runs `cargo xtask perf` (AGENTS.md rule 52).

### Reuse and structure

- **One implementation per concept.** Before writing a helper, a type, a trait or a mechanism, search the workspace for an existing one. Extend it when it almost fits; never write a second (AGENTS.md rules 58 and 59).
- **A new feature mirrors the closest existing feature**: the same files, the same order of items, the same way of registering commands, state and extension points. Read that feature before writing the new one.
- **Features meet only at extension points** (AGENTS.md rule 57). Code that calls into another feature's internals, or a feature crate that depends on another feature crate (rule 60), is a defect.
- **Every user action is a command, and every piece of visible state is registered state**, so that menus, keybindings, tests and MCP all reach it the same way (AGENTS.md rules 22, 61 and 62). A feature that works in the window but not through MCP is not finished.

### Naming

- **Names are explicit, full words, however long they get.** Screens are wide and storage is cheap; a name is never shortened to save space. `snapshot`, `document_id_map`, `replacement_end`, `character_count`, `length`, never `snap`, `doc_id_map`, `repl_end`, `char_cnt`, `len`. This deliberately departs from the Rust ecosystem's habit of short, C-style names (`len`, `buf`, `ctx`, `fmt`, `rng`, `cfg`, `src`, `dst`, `idx`, `ptr`, `tmp`, `val`, `res`, `msg`, `args`). The lint catches single letters; review catches everything else.
- **The only shortened forms allowed** are `id` (identifier) and names of formats and standards that nobody spells out: `json`, `toml`, `xml`, `html`, `svg`, `url`, `uri`, `http`, `utf8`, `utf16`. Everything else is spelled out: `user_interface`, not `ui`; `language_server`, not `lsp`; `debug_adapter`, not `dap`; `syntax_tree`, not `ast`; `input_output`, not `io`; `operating_system`, not `os`; `graphics_processor`, not `gpu`; `scale_factor`, not `dpi`. Product names are written as products are named: `msbuild`, `nuget`, `roslyn`.
- **Names from other crates are used as they are**: `Vec`, `Arc`, `fmt::Display`, `str::len`, `char_indices`. A trait method keeps the trait's name (`fn fmt`), but its parameters get our names (`formatter`, not `f`). Everything we define follows our rules, so our types have `length()`, not `len()`, even though the standard library uses `len()`.
- **gpui parameters are named after their type**: `window: &mut Window`, `context: &mut Context<Self>`, `app: &mut App`. Never `cx`, even though gpui's own code uses it.
- **Closure parameters are named after what they hold**: `|offset|`, `|(index, _)|`, `|pair|`. A closure that ignores its parameter uses `|_|`.
- **Lifetimes are named after what they borrow from**: `'text`, `'snapshot`. Never `'a`.
- **Generic type parameters**: `T` when it is the only one and has no particular role; otherwise a descriptive name such as `Item` or `Provider`.
- **Domain terms** are the ones defined in `docs/glossary.md`, spelled exactly as there. A change that introduces a new domain term adds it to the glossary. Do not use Visual Studio's internal or SDK type names as our terms (AGENTS.md rule 9).
- **Booleans**: fields, variables and parameters start with `is_`, `has_`, `can_`, `should_`, `was_` or `are_`. Functions returning `bool` read as a yes-or-no question: the same prefixes, or a third-person verb such as `contains`, `intersects` or `starts_with`.
- **Functions** follow the Rust API guidelines:
  - getters have no `get_` prefix (`version()`), except `get()` on a newtype, which returns the wrapped value;
  - conversions are `as_` (cheap borrow), `to_` (expensive or owned) and `into_` (consumes `self`);
  - constructors are `new`, `with_<what>` or `from_<what>`; fallible variants start with `try_`.
- **Type suffixes** state a type's role, and every type with that role carries the suffix:

  | Role | Suffix | Example |
  |---|---|---|
  | Error enum | `Error` | `TextError` |
  | Host protocol message the frontend sends and expects an answer to | `Request` | `DefinitionRequest` |
  | Answer to a request | `Response` | `DefinitionResponse` |
  | Host protocol message with no answer | `Notification` | `DiagnosticsNotification` |
  | Something that happened, sent to subscribers | `Event` | `DocumentOpenedEvent` |
  | Identifier newtype | `Id` | `DocumentId` |
  | Construction-time options for a type | `Options` | `HostLaunchOptions` |
  | User-visible, persisted preferences | `Settings` | `EditorSettings` |
  | Test fixture and its overrides | `Fixture`, `Overrides` | `TextSnapshotFixture`, `TextSnapshotOverrides` |
  | Hand-written test double for a trait | `Fake` prefix | `FakeLanguageHost` |

  Other types get no role suffix: no `Data`, `Info`, `Manager`, `Helper`, `Util` or `Dto`.
- **Files** are named after their primary type in snake case: `text_snapshot.rs` holds `TextSnapshot`. **Crates** are named `rustide-<area>`, with the area in full words: `rustide-user-interface`, `rustide-debug-adapter`.

### Types and units

- **Every identifier and every unit has its own newtype.** A position in a text is never a bare `usize` or `u32` in a signature: it is `ByteOffset`, `Utf16Offset`, or another type that names its unit. Identifiers are `DocumentId`, `ProjectId`, and so on. Durations are `Duration`; on-screen lengths are gpui's `Pixels`.
- **Text positions inside the frontend are byte offsets.** Positions in the host protocol are UTF-16 offsets, because Roslyn counts in UTF-16. The conversion happens in one place, in `rustide-workspace`, never ad hoc.
- **A newtype's inner field is private.** It is built with `new` and read with `get()`, as `ByteOffset` shows in the templates below.
- **No `bool` parameters on public functions.** Use a two-variant enum, so the call site reads as what it does.
- **Absence is `Option`**, never a sentinel such as `-1`, `0`, `usize::MAX` or an empty string.
- **`#[must_use]`** is written only where ignoring the value is a bug clippy cannot see, such as guards and handles whose drop cancels work. Plain getters and constructors do not get it.
- **Derives** are written in this order: `Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default`, then derives from other crates. Derives and attributes from other crates are written with their crate path and not imported: `serde::Serialize`, `thiserror::Error`.

### Errors

- **Library crates (L0 to L4) return typed errors**: enums deriving `thiserror::Error`, in the crate's `src/error.rs`, named `<Concern>Error`. No `Box<dyn Error>` or `anyhow` in a library signature.
- **Error variants use named fields**, each documented, carrying the values that explain the failure.
- **Apps and `xtask` use `anyhow`**, adding context with `.context("...")` at each step a user would recognize.
- **An error is never dropped silently.** Code that recovers from an error logs it with `tracing` before continuing.

### Messages and comments: two styles

Everything written in this repository's code uses one of two styles, depending on where it appears:

| Style | Applies to | Form |
|---|---|---|
| **Prose** | Doc comments, ordinary comments, `#[expect]` reasons, `// SAFETY:` comments, comments in TOML, YAML, shell, shader and C# files | Full sentences. The first word is capitalized and each sentence ends with a period. |
| **Message** | Error `Display` messages, `tracing` messages, `expect()` messages, `panic!` and assertion messages | A lowercase fragment with no trailing period, so it reads correctly when chained into a longer message: `range end 4 is past the end of the text at 3`. |

Exceptions to the prose style: the `// Arrange`, `// Act` and `// Assert` markers in tests are written bare, without a period. `TODO` comments are `// TODO(#123): handle CRLF line endings.`: the reference in parentheses is required (AGENTS.md rule 35), and the body after the colon starts in lowercase unless it starts with a proper noun or a code identifier. Commented-out code is not allowed at all; delete it.

### Documentation

- **Comments explain why, not what.** Flag comments that restate the code.
- **The first sentence of a doc comment is a summary**, and the form depends on the item:
  - functions use the third person present: "Returns the text between `start` and `end`.", "Creates a snapshot of `text` at `version`.";
  - types, fields and constants use a noun phrase: "An immutable view of a document's text at one version.", "The version this snapshot was taken at.";
  - enum variants describe the case: "The range starts after it ends.";
  - a module that holds one primary type is documented as ``//! The [`TextSnapshot`] type.``;
  - a crate's doc comment is the same sentence as its `description` in `Cargo.toml`.
- **The summary does not expose implementation details** unless callers need them. Such details go in a later paragraph.
- **Items in scope are linked** with intra-doc links: ``[`TextSnapshot`]``, ``[`TextError::OutOfBounds`]``. Parameters and other code are written in backticks without a link: `` `start` ``.
- **Sections** appear in this order, each only when it applies: `# Errors`, `# Panics`, `# Safety`, `# Examples`.

### Module and file layout

- **`lib.rs` holds only** the crate's doc comment, `mod` declarations and `pub use` re-exports.
- **Modules are private** (`mod`), and the public API is re-exported from the crate root. Other crates import from the root (`rustide_text::TextSnapshot`), never from an inner module. The only public module is `fixtures`, which `lib.rs` loads from `tests/fixtures/fixtures.rs` (see [RustTestConventions.md](RustTestConventions.md)).
- **`src/` holds production code only.** Unit tests, fixtures and test doubles live in the crate's `tests/` folder (see [RustTestConventions.md](RustTestConventions.md)). A source file reaches its unit tests only through its last item, a `#[path]` module declaration.
- **One primary type per file**, with its `impl` blocks in the same file. A small private helper type used only by that file may stay in it. Error enums are the exception: they live together in `src/error.rs`.
- **Items in a file appear in this order:**
  1. the module doc comment;
  2. `use` declarations;
  3. `mod` declarations;
  4. constants and statics;
  5. the primary type, followed by its inherent `impl`, then its trait `impl`s: standard library traits in alphabetical order, then other crates' traits, then this workspace's traits;
  6. secondary types, each followed by their `impl`s in the same order;
  7. free functions;
  8. the unit test module, last: `#[cfg(test)]`, `#[path = "../tests/unit/<source path>.rs"]` and `mod tests;`, each on its own line.
- **Inside an inherent `impl`, items appear in this order:** associated constants, constructors, `pub` methods, `pub(crate)` methods, then private methods.
- **Paths inside a crate start at `crate::`.** Never `super::`, including in test modules.
- **Platform-specific code** (`#[cfg(target_os = "...")]`) appears only in `rustide-platform`.

### Concurrency and logging

- **Locks are `parking_lot`'s.** A lock is never held across an `.await` or across a call into another subsystem, and its guard lives in the smallest scope that works.
- **Logging uses `tracing`**, with structured fields for values, not values formatted into the message: `tracing::warn!(?document_id, "language host restarted")`. The levels mean:
  - `error`: a failure the user sees;
  - `warn`: a failure the code recovered from;
  - `info`: a lifecycle event, such as a solution opening or the language host starting;
  - `debug` and `trace`: detail for developers.

### Manifests

- **`[package]` keys appear in this order:** `name`, `description`, then the inherited keys `version`, `edition`, `rust-version`, `license` and `publish`, each set with `.workspace = true`, then `autotests = false`.
- **Sections appear in this order:** `[package]`, `[features]`, `[dependencies]`, `[dev-dependencies]`, `[build-dependencies]`, the `[[test]]` targets, `[lints]`.
- **Every dependency is declared once in the root `[workspace.dependencies]`.** Crates reference it as `name.workspace = true`, or `{ workspace = true, features = [...] }` when they need features. Dependencies are sorted alphabetically everywhere.
- **Every feature has a prose comment above it** saying what it enables.
- **A new crate is added to the root `members` list**, in alphabetical order, and to the crate list in `build/xtask/src/crate_role.rs` (AGENTS.md rule 21), in the same change.

## Templates

These files follow every rule above. They are taken from files that were compiled, linted and tested with the workspace configuration; match their structure exactly, substituting the concrete types.

### A newtype

```rust
//! The [`ByteOffset`] type.

use std::fmt;

/// A position in a text, counted in UTF-8 bytes from its start.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct ByteOffset(usize);

impl ByteOffset {
    /// Creates an offset `bytes` bytes from the start of a text.
    pub const fn new(bytes: usize) -> Self {
        Self(bytes)
    }

    /// Returns the number of bytes from the start of the text.
    pub const fn get(self) -> usize {
        self.0
    }
}

impl fmt::Display for ByteOffset {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}", self.0)
    }
}
```

### An error enum (`src/error.rs`)

```rust
//! The [`TextError`] type.

use crate::ByteOffset;

/// Why a text operation was rejected.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TextError {
    /// The range starts after it ends.
    #[error("range start {start} is after its end {end}")]
    InvertedRange {
        /// The start of the rejected range.
        start: ByteOffset,
        /// The end of the rejected range.
        end: ByteOffset,
    },
    /// The range reaches past the end of the text.
    #[error("range end {end} is past the end of the text at {length}")]
    OutOfBounds {
        /// The end of the rejected range.
        end: ByteOffset,
        /// The length of the text.
        length: ByteOffset,
    },
    /// The offset falls inside a multi-byte character.
    #[error("offset {offset} is not on a character boundary")]
    NotCharacterBoundary {
        /// The rejected offset.
        offset: ByteOffset,
    },
}
```

### A primary type

```rust
//! The [`TextSnapshot`] type.

use std::sync::Arc;

use crate::{ByteOffset, TextError};

/// An immutable view of a document's text at one version.
///
/// Cloning a snapshot is cheap: clones share the same text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextSnapshot {
    /// The full text of the document.
    text: Arc<str>,
    /// The version this snapshot was taken at. Every edit produces a higher version.
    version: u64,
}

impl TextSnapshot {
    /// Creates a snapshot of `text` at `version`.
    pub fn new(text: impl Into<Arc<str>>, version: u64) -> Self {
        Self { text: text.into(), version }
    }

    /// Returns the version this snapshot was taken at.
    pub const fn version(&self) -> u64 {
        self.version
    }

    /// Returns the length of the text in bytes.
    pub fn length(&self) -> ByteOffset {
        ByteOffset::new(self.text.len())
    }

    /// Returns whether the text is empty.
    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// Returns the text between `start` and `end`.
    ///
    /// # Errors
    ///
    /// Returns a [`TextError`] when the range is inverted, reaches past the end of the text, or has an end inside a multi-byte character.
    pub fn slice(&self, start: ByteOffset, end: ByteOffset) -> Result<&str, TextError> {
        self.check_range(start, end)?;
        self.text.get(start.get()..end.get()).ok_or(TextError::NotCharacterBoundary { offset: start })
    }

    /// Checks that the range from `start` to `end` is ordered, inside the text, and on character boundaries.
    fn check_range(&self, start: ByteOffset, end: ByteOffset) -> Result<(), TextError> {
        if start > end {
            return Err(TextError::InvertedRange { start, end });
        }
        if end > self.length() {
            return Err(TextError::OutOfBounds { end, length: self.length() });
        }
        if let Some(offset) = [start, end].into_iter().find(|offset| !self.text.is_char_boundary(offset.get())) {
            return Err(TextError::NotCharacterBoundary { offset });
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "../tests/unit/text_snapshot.rs"]
mod tests;
```

### A protocol message

```rust
//! The [`DefinitionRequest`] type.

use crate::{DocumentId, Utf16Offset};

/// Asks the language host for the definitions of the symbol at an offset.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DefinitionRequest {
    /// The document the offset is in.
    pub document_id: DocumentId,
    /// The version of the document the offset refers to.
    pub version: u64,
    /// The offset of the symbol.
    pub offset: Utf16Offset,
}

#[cfg(test)]
#[path = "../tests/unit/definition_request.rs"]
mod tests;
```

Every protocol message uses `rename_all = "camelCase"` and `deny_unknown_fields`. Identifier and unit newtypes in the protocol use `#[serde(transparent)]`.

### `lib.rs`

```rust
//! Immutable text snapshots and the offsets that address them.

mod byte_offset;
mod error;
#[cfg(any(test, feature = "fixtures"))]
#[path = "../tests/fixtures/fixtures.rs"]
pub mod fixtures;
mod text_snapshot;

pub use byte_offset::ByteOffset;
pub use error::TextError;
pub use text_snapshot::TextSnapshot;
```

### A crate manifest

```toml
[package]
name = "rustide-text"
description = "Immutable text snapshots and the offsets that address them."
version.workspace = true
edition.workspace = true
rust-version.workspace = true
license.workspace = true
publish.workspace = true
autotests = false

[features]
# Exposes the `fixtures` module to other crates' tests.
fixtures = ["dep:rustide-testkit"]

[dependencies]
rustide-testkit = { workspace = true, optional = true }
thiserror.workspace = true

[dev-dependencies]
proptest.workspace = true
rustide-testkit.workspace = true
rustide-text = { workspace = true, features = ["fixtures"] }

[[test]]
name = "integration"
path = "tests/integration/main.rs"

[lints]
workspace = true
```

## Review priority

When reviewing a `.rs` file or a manifest, spend most of the effort on Group 2, since the checks reject Group 1 violations before the code can merge. Within Group 2, check performance and reuse and structure first: they are the project's priorities, and they are the hardest to fix later. Flag a Group 1 item only when you suspect enforcement is not covering it: an `#[expect]` whose reason does not hold, a crate missing `[lints] workspace = true`, a lint level changed in a crate's own manifest, or a file the checks do not reach.
