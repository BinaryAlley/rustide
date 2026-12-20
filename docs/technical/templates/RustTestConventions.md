---
name: rust-test-conventions
description: Exact conventions and reference templates for Rust tests and fixtures in this project - test layout (unit, integration, hostile-input, behavior, property) in a tests/ tree kept apart from src/, file and module mirroring rules, the instance-based fixture pattern with overrides, bounded randomness, naming, and per-kind test templates. Load this before writing or reviewing any test file or fixture file (anything under a crate's tests/ folder).
---

# Rust Test Conventions

> This file is the canonical, tracked copy of the `rust-test-conventions` agent skill. The local `SKILL.md` stubs in `.claude/skills` and `.opencode/skills` point here, so the skill content is maintained in this file only. It is reference material for AI agents; the contributor-facing rules live in [CONTRIBUTING.md](../../CONTRIBUTING.md) and [AGENTS.md](../../../AGENTS.md). Everything in [RustConventions.md](RustConventions.md) applies to test code too, except where this file says otherwise. This file covers Rust tests only; the C# language host in `host/` is not covered here.

## Testing is mandatory, and behavior is tested first

Every behavior is tested (AGENTS.md rule 40), and no crate's line coverage drops below 90%. For spec requirements, bug fixes, protocol messages, extension point contracts and hostile inputs, the test comes first (AGENTS.md rule 48). For security and the language host protocol, the author of the tests is a separate session, which never reads an implementation; everywhere else the implementer is the author too, and takes these steps in the same order:

1. **The test author** writes the tests from the spec requirement or the bug report, before any implementation exists. Tests are named after the behavior the spec describes, not after the code the author expects. The author may define the public signatures the tests call, as the spec implies them; it writes no implementation.
2. **The test author** runs the tests and sees each one fail for the expected reason: an assertion that does not hold, or a missing item the test names. A test that fails for another reason (a typo, a wrong import) has not been seen failing yet. The failing run goes in the report.
3. **The implementer** writes the least code that makes the tests pass, then refactors with the tests green. It never changes, weakens or deletes a test that another session wrote; one that looks wrong is reported, not edited.

When all parts of a feature are done, a session that wrote none of it sweeps through the whole feature and adds the tests that are missing (AGENTS.md rule 48).

Tests written first, from the spec, check what the code must do. Tests written after, from the code, tend to restate what the code happens to do, and pass whether or not it is right. Tests for internal functions that emerge while implementing may be written alongside the code, in the same change; they still follow every rule in this file.

## Test layout: `src/` holds production code only

Test code never shares a file or a folder with production code. A crate's `src/` folder holds production code only; every test, fixture and test double lives in the crate's `tests/` folder, in a tree that mirrors `src/`. The only trace of tests in a source file is its last two lines, which point to its unit tests.

```text
crates/rustide-text/
├── Cargo.toml                         Sets `autotests = false` and declares the `integration` test target.
├── src/                               Production code only.
│   ├── lib.rs                         Points to `tests/fixtures/fixtures.rs` with `#[path]`.
│   ├── byte_offset.rs
│   ├── error.rs
│   └── text_snapshot.rs               Ends with `#[cfg(test)] #[path = "../tests/unit/text_snapshot.rs"] mod tests;`.
└── tests/
    ├── fixtures/
    │   ├── fixtures.rs                The root of the `fixtures` module: one `mod` per fixture file, and the re-exports.
    │   └── text_snapshot.rs           `TextSnapshotFixture` and `TextSnapshotOverrides`.
    ├── unit/
    │   ├── text_snapshot.rs           Unit tests for `src/text_snapshot.rs`.
    │   └── text_snapshot.txt          Committed. Written by proptest when a property test in `text_snapshot.rs` fails.
    └── integration/
        ├── main.rs                    The root of the `integration` test target.
        ├── text_snapshot.rs           Integration tests for `TextSnapshot`.
        └── hostile_input.rs           Hostile-input tests for the crate.

crates/rustide-automation/
└── tests/
    └── behavior/
        ├── main.rs                    The root of the `behavior` test target.
        └── editor/
            └── peek_definition.rs     Behavior tests for `specs/editor/peek-definition.md`.
```

There are five kinds of test. Each kind has one place, and nothing else goes there:

| Kind | Location | Tests |
|---|---|---|
| **Unit** | `tests/unit/<source path>.rs` | One source file, through any item it has, private ones included. |
| **Property** | Inside the unit test file, in a `proptest!` block | Invariants over generated inputs. |
| **Integration** | `tests/integration/<source path>.rs` | One source file's type, through the crate's public API only. |
| **Hostile input** | `tests/integration/hostile_input.rs` | Input no well-behaved caller produces (see [Hostile-input tests](#hostile-input-tests)). |
| **Behavior** | `crates/rustide-automation/tests/behavior/<area>/<feature>.rs` | A spec's requirements, through commands run headless. |

Rules:

- **A test file mirrors the source file it tests**, with `src/` replaced by `tests/unit/` or `tests/integration/`. `src/text_snapshot.rs` gets its unit tests at `tests/unit/text_snapshot.rs` and its integration tests at `tests/integration/text_snapshot.rs`; `src/editor/caret.rs` gets `tests/unit/editor/caret.rs`. A behavior test file mirrors its spec: `specs/editor/peek-definition.md` gets `tests/behavior/editor/peek_definition.rs`.
- **One test file per source file** for each kind. Do not combine tests of several source files in one test file, and do not split one source file's tests over several files of the same kind.
- **A source file reaches its unit tests through a `#[path]` attribute**, as its last item: `#[cfg(test)]`, then `#[path = "<relative path>"]`, then `mod tests;`, each on its own line. The path is relative to the folder of the source file: `"../tests/unit/text_snapshot.rs"` from `src/text_snapshot.rs`, `"../../tests/unit/editor/caret.rs"` from `src/editor/caret.rs`. Never write tests inline as `mod tests { ... }`, and never put a test file under `src/`.
- **Test targets are declared, not discovered.** Every crate sets `autotests = false` in `[package]` and declares its test targets explicitly: `integration` at `tests/integration/main.rs`, and, in `rustide-automation`, `behavior` at `tests/behavior/main.rs`. A target's `main.rs` only declares modules. Never add another test target.
- **Every test file starts with a doc comment** naming what it tests, in exactly one of these forms:
  - ``//! Unit tests for [`TextSnapshot`].``
  - ``//! Integration tests for [`TextSnapshot`].``
  - ``//! Hostile-input tests for [`rustide_text::TextSnapshot`]: offsets and texts that no well-behaved caller produces.``
  - `//! Behavior tests for the requirements in specs/editor/peek-definition.md.`
- **Test functions have no doc comment**, except the spec coverage line in behavior tests (see [Behavior tests](#behavior-tests)). Their name says what they test.
- **Test code imports through `crate::`** (unit tests and fixtures) or the crate's root (integration tests): `use crate::{ByteOffset, TextSnapshot};`, `use rustide_text::{ByteOffset, TextSnapshot};`. Never `use super::*;`.

## Fixtures

### Location: always in the crate that defines the type, no exceptions

Every fixture lives in `tests/fixtures/<source path>.rs` of the crate that defines the type it creates, mirroring the type's source file. There is no "local" or "shared" distinction to decide: the location is the same whether the fixture is used by one unit test file, by the crate's integration tests, or by other crates.

```text
Type:     crates/rustide-text/src/text_snapshot.rs                  TextSnapshot
Fixture:  crates/rustide-text/tests/fixtures/text_snapshot.rs       TextSnapshotFixture

Type:     crates/rustide-workspace/src/document.rs                  Document
Fixture:  crates/rustide-workspace/tests/fixtures/document.rs       DocumentFixture
```

- **The fixtures are a module of the library, compiled only for tests.** `lib.rs` declares it as `#[cfg(any(test, feature = "fixtures"))]`, then `#[path = "../tests/fixtures/fixtures.rs"]`, then `pub mod fixtures;`. The root file is `tests/fixtures/fixtures.rs`, inside the folder, because a file loaded through `#[path]` finds its child modules in its own folder. `Cargo.toml` declares the feature as `fixtures = ["dep:rustide-testkit"]`, plus any other optional dependency the fixtures need.
- **Other crates use the fixtures** through a dev-dependency with the feature: `rustide-text = { workspace = true, features = ["fixtures"] }`. The crate's own integration tests do the same, as a dev-dependency on itself.
- **Never define a fixture, a fake or a helper that builds test values inside a test file**, and never define one for a type from another crate. Ask for, or add, the fixture in the crate that owns the type.
- **Before creating a fixture, search** `crates/*/tests/fixtures/` for `<TypeName>Fixture`. If the crate has no fixtures yet, create `tests/fixtures/fixtures.rs` and the `fixtures` feature following the layout above, rather than putting the fixture anywhere else.
- **Hand-written test doubles** for a trait follow the same rule: they live in the fixtures of the crate that defines the trait, named `Fake<TraitName>` (for example `FakeLanguageHost`). No mocking crates.

### Fixtures are always used through an instance

This is a hard rule with no exceptions. A fixture is a struct, created with `Default` and held in a binding named after the type it creates (`let mut snapshot_fixture = TextSnapshotFixture::default();`). It is used only through its methods. There are no free functions such as `fn make_snapshot()` and no associated functions without `self`.

The reasons are practical, not stylistic:

- **State per instance.** A fixture carries its own random source and its own counters, such as `next_version`, so values are unique within one fixture and independent across fixtures. A free function would need global state, and tests that share global state interfere when run in parallel.
- **Composition.** A fixture for a type that contains other types holds those types' fixtures as fields (for example, a `DocumentFixture` holds a `snapshot_fixture: TextSnapshotFixture`) and creates its parts through them, so every rule about the parts applies once.
- **One contract everywhere.** Every value of a type that a test needs is created the same way, so the "random unless pinned" contract cannot be bypassed.

A fixture has exactly these public methods, with these names, for every type:

| Method | Returns |
|---|---|
| `create(&mut self)` | One valid value, with every field random. |
| `create_with(&mut self, overrides: <Type>Overrides)` | One valid value, with the fields pinned in `overrides` and the rest random. |
| `create_many(&mut self, count: usize)` | `count` valid values, each with every field random. |

Never add type-specific creation methods such as `create_empty()` or `create_with_text()`; pin the field through the overrides instead.

### Overrides: random or pinned, field by field

- **`<Type>Overrides` has one public field per input of the type**, in the same order as the type's fields, each of type `rustide_testkit::Override<T>`, and derives `Debug, Default`. A field left at `Override::Random` gets a random valid value; `Override::Fixed(value)` pins it.
- **A field that is an `Option<T>` in the type** is `Override<Option<T>>` in the overrides. `Override::Fixed(None)` forces the absence, `Override::Fixed(Some(value))` pins a value, and `Override::Random` lets the fixture choose either.
- **Tests set only the fields they care about** and fill the rest with `..<Type>Overrides::default()`.
- **Fixtures create valid values only.** A test that needs an invalid value builds it explicitly, in the test, through the type's own constructor (see the hostile-input tests).

### Randomness is deterministic and bounded

- **Every random value in a fixture comes from the fixture's own `rustide_testkit::DeterministicRandom`.** Never from `rand::thread_rng()`, the system clock, a hash of an address, or anything else that differs between runs. `DeterministicRandom` starts from a fixed seed, so a test that fails, fails the same way on every run and every machine.
- **Every draw takes an explicit, finite range in one step:** `self.random.usize_in(0..=255)`, `self.random.text(0..=256)`. Never draw repeatedly until a value satisfies a predicate. A narrow predicate can take an unbounded number of draws, and a test that hangs is worse than a test that fails.
- **When two values share an invariant, derive the second from the first** with a range that cannot be empty or inverted. For a range inside a text, draw `start` from `0..=length`, then `end` from `start..=length`, both snapped to character boundaries. Never draw both independently and discard the pairs that do not fit.
- **If no single range expresses the valid values,** list them explicitly (an array or a slice) and draw an index into the list.
- **Counters** (identifiers, versions) are fields of the fixture instance, start at 1 and increase by one per value created. Never a `static`, an `AtomicU64` or a `thread_local!`.

### Fixture template (reference exemplar: match this structure exactly)

`tests/fixtures/text_snapshot.rs`:

```rust
//! The [`TextSnapshotFixture`] type.

use rustide_testkit::{DeterministicRandom, Override};

use crate::TextSnapshot;

/// Creates [`TextSnapshot`] values for tests.
#[derive(Debug, Default)]
pub struct TextSnapshotFixture {
    /// The random source for generated values.
    random: DeterministicRandom,
    /// The version the next snapshot gets when its version is random. Each fixture counts on its own.
    next_version: u64,
}

impl TextSnapshotFixture {
    /// Creates a snapshot with random text and the next version.
    pub fn create(&mut self) -> TextSnapshot {
        self.create_with(TextSnapshotOverrides::default())
    }

    /// Creates a snapshot from the values pinned in `overrides`, and random values for the rest.
    pub fn create_with(&mut self, overrides: TextSnapshotOverrides) -> TextSnapshot {
        let text = overrides.text.resolve(|| self.random.text(0..=256));
        let version = overrides.version.resolve(|| {
            self.next_version = self.next_version.saturating_add(1);
            self.next_version
        });
        TextSnapshot::new(text, version)
    }

    /// Creates `count` snapshots with random values.
    pub fn create_many(&mut self, count: usize) -> Vec<TextSnapshot> {
        (0..count).map(|_| self.create()).collect()
    }
}

/// The values to pin when [`TextSnapshotFixture::create_with`] creates a [`TextSnapshot`]. Every field left at [`Override::Random`] gets a random valid value.
#[derive(Debug, Default)]
pub struct TextSnapshotOverrides {
    /// The text of the snapshot.
    pub text: Override<String>,
    /// The version of the snapshot.
    pub version: Override<u64>,
}
```

`tests/fixtures/fixtures.rs`:

```rust
//! Fixtures for this crate's types, for this crate's tests and, through the `fixtures` feature, other crates' tests.

mod text_snapshot;

pub use text_snapshot::{TextSnapshotFixture, TextSnapshotOverrides};
```

`Override` and `DeterministicRandom` come from `rustide-testkit`, a test-only crate that every crate with fixtures depends on optionally, behind its `fixtures` feature. `Override::resolve(generate)` returns the pinned value or calls `generate`. `DeterministicRandom` offers only bounded draws: `u64_in(range)`, `usize_in(range)` and `text(length_range)`, where `text` mixes one-byte and multi-byte characters so that every text-handling test meets both. Add a bounded draw to `DeterministicRandom` when a fixture needs one; never work around a missing one with a loop.

## Tooling (use these, not alternatives)

- **Test framework:** the built-in `#[test]` harness.
- **Runner:** `cargo nextest run`. Doc tests run separately with `cargo test --doc`, because nextest does not run them.
- **Coverage:** `cargo llvm-cov nextest`, with `--fail-under-lines 90` per crate.
- **Property tests:** `proptest`.
- **Serialization tests:** `serde_json`, asserting the exact wire format inline as a raw string. No snapshot-file libraries.
- **Test doubles:** hand-written `Fake<Trait>` structs in the defining crate's fixtures. No `mockall` or other mocking crates.
- **Temporary files and folders:** `tempfile::TempDir`, never a fixed path, and never the user's home folder, the repository's `temp/` folder or any other part of the repository.
- **gpui code:** gpui's own test support (`gpui::test` and its test contexts), never a second async runtime brought in only for tests.

## Test function naming

Test names follow one pattern, in snake case:

`<function>_when_<condition>_should_<outcome>`

What `<function>` is depends on how the test reaches the code:

- **Unit, property, integration and hostile-input tests call a Rust function directly.** `<function>` is the literal name of the function or method the test's Act step calls: `slice_when_end_is_inside_a_character_should_return_not_character_boundary`, `replace_when_range_is_valid_should_produce_a_later_version`, `serialize_when_called_should_produce_the_wire_format`.
- **Behavior tests run a command, not a function.** `<function>` is the command's name in snake case, not the Rust function that happens to implement it: `peek_definition_when_symbol_has_two_definitions_should_list_both`. Never name a behavior test after a handler or an internal function.

More rules:

- **`when_called`** is the condition when there is no particular condition: `serialize_when_called_should_produce_the_wire_format`.
- **The outcome states the observable result**, not "works", "succeeds" or "is_correct": `should_return_out_of_bounds`, `should_keep_earlier_snapshots_unchanged`.
- **Never mix the two `<function>` forms in one file.**

## Test body structure

- **Every test body is split by `// Arrange`, `// Act` and `// Assert` comments**, in that order, with one blank line between the sections. The markers are written bare, without a period.
- **`// Arrange` is left out when there is nothing to set up**, for example when the Act step parses a literal. Do not add an empty Arrange section to satisfy the pattern, and do not flag its absence.
- **Act is one call**: the call the test is named after.
- **All setup happens in Arrange**, including creating fixtures. There is no shared setup between tests: no `static`, no `lazy_static`, no `OnceLock` of test data. A helper that builds values is a fixture.
- **A fallible call that must succeed uses `.expect("...")`**, with a message-style text (lowercase, no period) stating why it cannot fail: `.expect("the whole text is a valid range")`. `unwrap()` is never used, not even in tests; the lint enforces this.
- **An expected failure is taken with `.expect_err("...")`** and then asserted on: `let error = result.expect_err("a request with an unknown field must be rejected");`.
- **Equality is asserted as `assert_eq!(actual, expected)`**, in that order. When the error type implements `PartialEq`, assert the whole result: `assert_eq!(result, Err(TextError::NotCharacterBoundary { offset: ByteOffset::new(1) }))`. When it does not, match the variant and print the value: `assert!(matches!(result, Err(TextError::OutOfBounds { .. })), "unexpected result: {result:?}")`.
- **Assert relations, not values we chose** (AGENTS.md rule 41): `assert!(replaced.version() > snapshot.version())`, not `assert_eq!(replaced.version(), 2)`. Exact values are right only when they follow from the test's own input ("world" sliced from "hello world") or from an external contract (a wire format).
- **One behavior per test.** Several assertions are fine when they check the same behavior.
- **No sleeps, timeouts or timing assertions in tests.** Waiting is done by awaiting the event; performance is checked by `cargo xtask perf` (AGENTS.md rule 46).

### Several inputs, one assertion: table-driven tests

Rust has no parameterized `#[test]`. When the same assertion holds for several inputs, write one test with a table of cases. Each case starts with a short description, which the assertion message prints, so a failure names its case. Arrange builds the table; the `// Act` and `// Assert` markers go inside the loop.

```rust
#[test]
fn slice_when_range_is_invalid_should_return_the_matching_error() {
    // Arrange
    let snapshot = TextSnapshot::new("aé", 1);
    let cases = [
        ("start after end", ByteOffset::new(2), ByteOffset::new(1), TextError::InvertedRange { start: ByteOffset::new(2), end: ByteOffset::new(1) }),
        ("end past the text", ByteOffset::new(0), ByteOffset::new(4), TextError::OutOfBounds { end: ByteOffset::new(4), length: ByteOffset::new(3) }),
        ("start inside a character", ByteOffset::new(2), ByteOffset::new(3), TextError::NotCharacterBoundary { offset: ByteOffset::new(2) }),
    ];

    for (case, start, end, expected) in cases {
        // Act
        let result = snapshot.slice(start, end);

        // Assert
        assert_eq!(result, Err(expected), "case: {case}");
    }
}
```

## Property tests

- **Property tests live in the unit test file** of the source file whose invariant they check, in one `proptest!` block at the end of the file, and follow the same naming and Arrange, Act and Assert rules. The file then imports `use proptest::prelude::*;`, the only glob import allowed. Assertions inside `proptest!` use `prop_assert!` and `prop_assert_eq!`.
- **Every strategy is bounded:** string patterns state their length (`"\\PC{0,64}"`), collections their size (`proptest::collection::vec(any::<u8>(), 0..=256)`), and numbers their range (`0..=u32::MAX`).
- **Valid inputs are derived, never filtered.** Do not use `prop_filter` or `prop_assume!` to reach a narrow set of valid inputs. proptest gives up after too many rejected cases, so a narrow filter makes the test fail at random. Build the valid input with `prop_flat_map` and `prop_map` instead, as `text_with_range` below derives character boundaries from the generated text.
- **A strategy function** is named after what it produces, is documented, and lives in the test file that uses it. A strategy needed by several test files moves to the fixture file of the type it produces.
- **Regression files are committed.** When a property fails, proptest records the failing case in a `.txt` file next to the test file (`tests/unit/text_snapshot.txt`) and replays it on every later run. A regression file is never deleted or edited to make a run pass (AGENTS.md rule 43).
- **Do not lower the number of cases** to make a run faster.

```rust
/// Returns a strategy for a text and two character boundaries in it, in order.
///
/// The boundaries are derived from the text, never filtered from arbitrary offsets, so every generated case is valid.
fn text_with_range() -> impl Strategy<Value = (String, ByteOffset, ByteOffset)> {
    "\\PC{0,64}".prop_flat_map(|text| {
        let boundaries: Vec<usize> = text.char_indices().map(|(index, _)| index).chain([text.len()]).collect();
        let boundary_count = boundaries.len();
        (Just(text), Just(boundaries), 0..boundary_count, 0..boundary_count).prop_map(|(text, boundaries, first, second)| {
            let start = boundaries[first.min(second)];
            let end = boundaries[first.max(second)];
            (text, ByteOffset::new(start), ByteOffset::new(end))
        })
    })
}

proptest! {
    #[test]
    fn replace_when_range_is_valid_should_contain_replacement_at_start((text, start, end) in text_with_range(), replacement in "\\PC{0,16}") {
        // Arrange
        let snapshot = TextSnapshot::new(text, 1);
        let replacement_end = ByteOffset::new(start.get() + replacement.len());

        // Act
        let replaced = snapshot.replace(start, end, &replacement).expect("the strategy only produces valid ranges");

        // Assert
        prop_assert_eq!(replaced.slice(start, replacement_end), Ok(replacement.as_str()));
    }
}
```

## Templates

Identify the kind of test, then follow its template exactly, substituting only the concrete types. Every template here is taken from files that were compiled, linted and run with the workspace configuration.

### Unit tests (`tests/unit/text_snapshot.rs`)

```rust
//! Unit tests for [`TextSnapshot`].

use rustide_testkit::Override;

use crate::{
    ByteOffset, TextError, TextSnapshot,
    fixtures::{TextSnapshotFixture, TextSnapshotOverrides},
};

#[test]
fn slice_when_range_is_inside_text_should_return_that_text() {
    // Arrange
    let mut snapshot_fixture = TextSnapshotFixture::default();
    let snapshot = snapshot_fixture.create_with(TextSnapshotOverrides { text: Override::Fixed("hello world".to_owned()), ..TextSnapshotOverrides::default() });

    // Act
    let slice = snapshot.slice(ByteOffset::new(6), ByteOffset::new(11));

    // Assert
    assert_eq!(slice, Ok("world"));
}

#[test]
fn slice_when_end_is_inside_a_character_should_return_not_character_boundary() {
    // Arrange
    let snapshot = TextSnapshot::new("é", 1);

    // Act
    let result = snapshot.slice(ByteOffset::new(0), ByteOffset::new(1));

    // Assert
    assert_eq!(result, Err(TextError::NotCharacterBoundary { offset: ByteOffset::new(1) }));
}

#[test]
fn replace_when_range_is_valid_should_produce_a_later_version() {
    // Arrange
    let mut snapshot_fixture = TextSnapshotFixture::default();
    let snapshot = snapshot_fixture.create();

    // Act
    let replaced = snapshot.replace(ByteOffset::new(0), ByteOffset::new(0), "inserted").expect("an empty range at the start is always valid");

    // Assert
    assert!(replaced.version() > snapshot.version());
}
```

A unit test file covers, for each public and `pub(crate)` function of its source file: the success path, every distinct error variant the function can return, and the boundaries of its input (empty, one element, the maximum). Private functions are covered through the functions that call them.

### Integration tests (`tests/integration/main.rs` and `tests/integration/text_snapshot.rs`)

The test target, in the crate's `Cargo.toml`:

```toml
[[test]]
name = "integration"
path = "tests/integration/main.rs"
```

```rust
//! Integration tests for the public API of `rustide-text`.

mod hostile_input;
mod text_snapshot;
```

```rust
//! Integration tests for [`TextSnapshot`].

use rustide_text::{ByteOffset, TextSnapshot, fixtures::TextSnapshotFixture};

#[test]
fn replace_when_called_repeatedly_should_keep_earlier_snapshots_unchanged() {
    // Arrange
    let mut snapshot_fixture = TextSnapshotFixture::default();
    let original = snapshot_fixture.create();
    let original_text = original.slice(ByteOffset::new(0), original.length()).expect("the whole text is a valid range").to_owned();

    // Act
    let edited = original.replace(ByteOffset::new(0), original.length(), "replaced").expect("the whole text is a valid range");

    // Assert
    assert_ne!(edited, original);
    assert_eq!(original.slice(ByteOffset::new(0), original.length()), Ok(original_text.as_str()));
}

#[test]
fn create_many_when_versions_are_random_should_give_each_snapshot_a_higher_version() {
    // Arrange
    let mut snapshot_fixture = TextSnapshotFixture::default();

    // Act
    let snapshots: Vec<TextSnapshot> = snapshot_fixture.create_many(3);

    // Assert
    assert!(snapshots.windows(2).all(|pair| pair[0].version() < pair[1].version()));
}
```

Integration tests check what callers in other crates rely on: how the public types work together, and guarantees that span several calls, such as snapshots staying unchanged after an edit. They never repeat a unit test through the public API.

### Hostile-input tests

```rust
//! Hostile-input tests for [`rustide_text::TextSnapshot`]: offsets and texts that no well-behaved caller produces.

use rustide_text::{ByteOffset, TextError, TextSnapshot};

#[test]
fn slice_when_offsets_are_at_the_maximum_should_return_out_of_bounds() {
    // Arrange
    let snapshot = TextSnapshot::new("text", 1);

    // Act
    let result = snapshot.slice(ByteOffset::new(usize::MAX), ByteOffset::new(usize::MAX));

    // Assert
    assert!(matches!(result, Err(TextError::OutOfBounds { .. })), "unexpected result: {result:?}");
}

#[test]
fn replace_when_text_contains_nul_and_four_byte_characters_should_keep_them() {
    // Arrange
    let snapshot = TextSnapshot::new("a\0𝄞b", 1);

    // Act
    let replaced = snapshot.replace(ByteOffset::new(0), ByteOffset::new(1), "").expect("the first character is a valid range");

    // Assert
    assert_eq!(replaced.slice(ByteOffset::new(0), replaced.length()), Ok("\0𝄞b"));
}
```

Every crate that reads input it does not control has a `tests/integration/hostile_input.rs`. That covers files from disk, solution and project files, host protocol and debug adapter messages, output of processes we run, and text typed or pasted by the user. Each test asserts three things, whatever the input: no panic, a typed error (or a defined result), and no partial change of state.

Cover every category that applies to the input, unless it clearly cannot occur:

- **Text:** empty; NUL characters; characters of two, three and four bytes; combining characters; a byte-order mark; CR-only, CRLF and mixed line endings; one line of 1 MB; offsets at `usize::MAX` and inside a multi-byte character.
- **Bytes that should be text:** invalid UTF-8; UTF-16 with and without a byte-order mark; truncated in the middle of a character.
- **Structured files** (`.sln`, `.slnx`, project files, JSON, XML): truncated at every structural level; unknown elements and fields; duplicate keys; nesting 1,000 levels deep; a value of 1 MB; a path that escapes the solution folder.
- **Protocol messages** (language host, debug adapter): unknown fields (rejected); missing fields; wrong types; a payload of 16 MB; a response to a request that was cancelled; a response for a document version that is no longer current; a response that never comes.
- **Process output** (MSBuild, netcoredbg, the language host): non-UTF-8 output; the process exiting in the middle of a message; output that never ends; the process failing to start.

Sizes in hostile-input tests are fixed and bounded, never "as large as possible".

### Wire-format tests (host protocol messages, `tests/unit/definition_request.rs`)

```rust
//! Unit tests for [`DefinitionRequest`].

use proptest::prelude::*;

use crate::{DefinitionRequest, DocumentId, Utf16Offset};

#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let request = DefinitionRequest { document_id: DocumentId::new(7), version: 3, offset: Utf16Offset::new(42) };

    // Act
    let json = serde_json::to_string(&request).expect("a definition request always serializes");

    // Assert
    assert_eq!(json, r#"{"documentId":7,"version":3,"offset":42}"#);
}

#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Act
    let result = serde_json::from_str::<DefinitionRequest>(r#"{"documentId":7,"version":3,"offset":42,"extra":true}"#);

    // Assert
    let error = result.expect_err("a request with an unknown field must be rejected");
    assert!(error.to_string().contains("extra"), "unexpected error: {error}");
}

proptest! {
    #[test]
    fn deserialize_when_given_serialized_request_should_return_the_same_request(document_id in 0..=u64::MAX, version in 0..=u64::MAX, offset in 0..=u32::MAX) {
        // Arrange
        let request = DefinitionRequest { document_id: DocumentId::new(document_id), version, offset: Utf16Offset::new(offset) };
        let json = serde_json::to_string(&request).expect("a definition request always serializes");

        // Act
        let round_tripped: DefinitionRequest = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, request);
    }
}
```

Every protocol message type has exactly these three tests as a minimum: the exact wire format of one fully populated value, the rejection of an unknown field, and a round trip over generated values. The exact JSON is the contract with the C# side, so here, unlike elsewhere, asserting exact values is the point.

### Tests with a fake

Code that talks to another process (the language host, the debug adapter, MSBuild) is unit tested against a `Fake<Trait>` from the fixtures of the crate that defines the trait. These rules apply:

- **A fake's default behavior is the success path**: it answers every request at once with a valid response. Tests that are not about failure rely on that default instead of configuring it.
- **The default is a convenience, not a substitute for testing failure.** For every default a fake provides, the test file has at least one test that overrides it to exercise the opposite path: the request fails, the process crashes, the response never comes, or the request is cancelled. That test asserts both the outcome (the error, the restart, the state the user sees) and that nothing that should not have happened did: no edit applied, no stale result shown, no second request sent.
- **Every asynchronous operation has a cancellation test**: cancel it after it starts and before the fake answers, then assert that the operation ends without a result and that its late answer, when it arrives, is dropped (AGENTS.md rule 25).
- **A fake records what it received**, so tests assert on the requests it was sent, field by field, rather than only on the final result.

### Behavior tests

Behavior tests drive the application headless, through `rustide-automation`: they run commands and assert on the state the commands produce, never on pixels, window positions or the machine's fonts (AGENTS.md rule 45). They live in the `behavior` test target of `rustide-automation`, declared like the `integration` target, with `name = "behavior"` and `path = "tests/behavior/main.rs"`.

- **One file per spec**, mirroring the spec's path, with the doc comment `//! Behavior tests for the requirements in specs/<area>/<feature>.md.`
- **Each test function covers one or more requirements**, named in a one-line doc comment: `/// Covers PEEK-001 and PEEK-002.` This is the only doc comment a test function has.
- **Every requirement in the spec is covered** by a behavior test or by a manual check recorded in the change (AGENTS.md rule 50).
- **Test names use the command, not the implementation** (see [Test function naming](#test-function-naming)).

## When no template fits

If the code under test does not clearly match one of the templates above, still apply the layout, naming, fixture and body-structure rules, and model the closest existing test file in the same crate rather than inventing a new structure. Ask the operator before creating a new kind of test or a new test location that this file does not list.
