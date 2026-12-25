# Information about the symbol under the pointer

Observed in: Visual Studio 2022, Windows, Dark theme
Observer: the operator's captures of 2026-12-20, measured by an agent session
Sources: eight captures (not kept in the repository); public documentation of the command and its keys

## Summary

Resting the pointer on a name in C# code opens a small box below it: what the name is, its signature in the colors of the
code, what its documentation says, and whether it may be null there.

Each requirement names its source: **observed**, **documented**, or **decision**.

## Requirements

### When it shows

- **SYMINFO-001** — When the pointer has rested for 100 ms on a name, or on anything else the language host can describe, the box opens
  (operator, 2026-12-20: it comes 0.1 to 0.2 s after the pointer stops, and never while it moves). That works also while
  another window has the focus (operator, 2026-12-20). It needs no click, works whether the name is marked or selected
  (observed), and does not move the caret or take the focus.
- **SYMINFO-002** — The box stays while the pointer is on the same name or in the box, and on the way between them. It closes when the
  pointer goes elsewhere, on typing, a click, scrolling, Escape, when the text changes and when the window or the document
  is left (decision). Escape closes only the box then. It also closes when a menu opens, and none opens while a menu is open
  (decision, 2026-12-25).
- **SYMINFO-003** — It does not open while a button is held, while the completion list is open, or on a place without text (decision).
- **SYMINFO-004** — When the language host cannot answer, no box opens and nothing is said (decision). An answer for an older text or
  another name is dropped (AGENTS.md rule 25), and a request that nobody needs any more is cancelled.
- **SYMINFO-005** — The command `edit.quick-info` ("Quick Info", Ctrl+K, Ctrl+I, documented) opens the box at once for the name at the caret, also when the
  option of SYMINFO-030 is off. The box of the command closes as above, and when the caret leaves the name; moving the
  pointer does not close it (decision).

### Contents

- **SYMINFO-010** — **Signature** (observed): the icon of the symbol's kind, with the mark of its accessibility as in the completion list, then the
  signature in the colors of the code, such as `(field) readonly IShelf Bin._shelf`, `(parameter) string name`, `void
  Bin.Add(string name, bool isNew)`, `Error Errors.NotFound { get; }`, `(awaitable) Task<bool> IBin.AddAsync(...)`,
  `interface Tools.IShelf`. The words come from Roslyn unchanged.
- **SYMINFO-011** — **Documentation** (observed): the summary, or for a parameter its own text, on the next line without a gap. Names
  and keywords that the comment refers to have the colors of code.
- **SYMINFO-012** — **More** (observed): each further part after a gap of 8 px: "Returns:" with its text indented on the next line, whether the
  name may be null there, and whatever else Roslyn tells, such as exceptions, captured variables and type parameters.
- **SYMINFO-013** — Remarks of the documentation are a part of their own and follow the option of SYMINFO-031.

### Place and look

- **SYMINFO-020** — The box opens 1 px below the line of the name (observed), its left edge at the pointer (observed: it lies in or behind the
  name), or at the beginning of the name for the command (decision). Without room below it opens above the line. It is moved
  to the left as far as needed to stay in the window (decision).
- **SYMINFO-021** — Fill THEMEDARK-099, text THEMEDARK-101, a border of 1 px of 61/61/61 (observed), as the description box of the completion
  list has them. The text starts 12 px from the left edge, lines are 15 px apart at 100 %, and a box with two lines is
  45 px tall (observed). The font is that of the description box.
- **SYMINFO-022** — The box is as wide as its longest line, at most 1,250 px (observed) and at most as wide as the window. Longer lines wrap;
  those of the signature continue behind the icon's column, the others at the left (observed). A box that would be taller
  than the window is cut at its lower edge (decision).

### Settings and automation

- **SYMINFO-030** — The option **Text Editor > All Languages > General > Show Quick Info on hover** (on by default) switches the box for the pointer, at
  once. While it is off, hovering asks the language host for nothing.
- **SYMINFO-031** — The option **Text Editor > C# > Advanced > Show remarks in Quick Info** (on by default) shows or leaves out the remarks.
- **SYMINFO-032** — The state of the active document has `symbolInformation`: `null`, or `{ start, end, kind, sections: [{ kind, text }] }` while a box is
  open (AGENTS.md rule 61). Agents open it with `edit.quick-info`.
- **SYMINFO-033** — Nothing here holds up typing, scrolling or moving the pointer (rule 24).

### The host

- **SYMINFO-040** — The request `describeSymbol` has `requestId`, `path`, `version` and `position`. The answer has `requestId` and an outcome: `described` with
  `description`, which is `null` where there is nothing to describe; `cancelled`, also for an old version or a document that
  is not open; or `failed` with a message, also for a position behind the end of the text.
- **SYMINFO-041** — A `description` has `start` and `end` of the name, `entryKind` and `accessibility` as an entry of the completion list has them (`null` where
  there is none), and `sections` in order, each with `kind` (`signature`, `documentation`, `remarks` or `more`) and
  `parts` as the description of a completion entry has them. There are no empty sections and no line breaks at the beginning or
  end of one.
- **SYMINFO-042** — It is answered like a completion list: counting references gives way to it (REFHINT-014).

## Out of scope

- Errors and warnings at the place are in [diagnostics.md](diagnostics.md) (DIAG-030 to DIAG-033), which adds sections of the
  kind `diagnostic` to the box, also where there is no symbol.
- The value of a name while a program is paused, which comes before this box, is in
  [variables.md](../debugger/variables.md) (VARIABLES-100 to VARIABLES-107).
- Links to fix errors, links from the types in the box, and the hidden text of collapsed
  regions (EDITOR-018).
