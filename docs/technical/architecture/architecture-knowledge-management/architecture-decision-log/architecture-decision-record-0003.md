# ADR 0003: Code coloring, classification names, and a long-lived language host with mirrored documents

- **Status:** accepted
- **Date:** 2026-12-18

## Context

C# files must be colored as specs/editor/syntax-coloring.md describes: at once from the text alone, then with the
colors only the compiler knows (type names, calls, locals), and the same must work later for other languages (Rust,
C, C++) and other themes. AGENTS.md rule 4 fixes the two passes: tree-sitter in the frontend, then Roslyn's
classification from the language host. Rule 24 forbids the user interface thread from waiting, rule 25 asks that late
results be moved to the current text, and rule 26 asks that host requests be cancellable and that the frontend survive
the host. Until now the host was started for one project evaluation and then ended, so it could not answer anything
about open documents.

## Decision

1. **Classification names are the shared vocabulary.** What a piece of text is (`keyword.control`, `type.class`,
   `string.escape`) is a dotted name, from the general to the particular, defined in `rustide-syntax` (L1) as
   `Classification`. Language services give names; themes map names to styles, falling back to the nearest ancestor
   they name, so a language may add its own kinds and every theme still colors them, and a theme may color a whole
   family at once. The names common to all languages are `Classification`'s associated constants.
2. **The classifier extension point.** A language registers a `Classifier` with the text editor (through
   `LanguageSupport`, beside its structure provider). The editor asks it for a `DocumentClassifier` per open document
   and hands that each new text on a background thread, one at a time, with the change since the previous one, so a
   classifier can keep state between versions. `TreeSitterClassifier` serves any tree-sitter grammar with a highlight
   query whose captures are classification names; it reparses incrementally and reclassifies only what changed.
3. **The editor keeps classifications per line**, offsets counted from the line's start (`ClassificationMap` in
   `rustide-editor`), so an edit moves only the spans of the lines it touches. Results for an older text are moved
   through the edits made since. The semantic pass fills a second map that wins over the syntax pass where it has
   spans, except where an edit has since made something else than a name of the text.
4. **The language host lives as long as the solution is open.** `rustide-workspace` owns one host process per open
   solution, speaks to it with concurrent requests matched by `RequestId`, cancels a request when its result is no
   longer wanted, and starts the host again when it exits, sending the open documents again.
5. **The frontend owns document text; the host mirrors it.** Open documents are sent to the host when opened, as
   versioned changes in UTF-16 offsets while edited, and closed when closed. Every request about a document names the
   version it is for, and the host answers for that version or not at all. The host loads the solution into a Roslyn
   workspace and maps Roslyn's classification type names to our classification names; Roslyn's names and types never
   cross the protocol.

## Consequences

- A new language is a feature crate that registers a classifier (and later its other services); a new theme is a
  table of classification names and styles. Neither changes the core.
- A theme that names only a few families still colors every language sensibly, but two kinds that a theme wants to
  tell apart need two names, so kinds are named finely even where the Dark theme gives them one color.
- The host holds a Roslyn workspace of the whole solution in memory, and loads it once per open solution; the project
  evaluation for Solution Explorer remains a separate, earlier step.
- Every document edit is sent to the host. The frontend never waits for the host: coloring from the host arrives
  later and is moved forward or dropped.
