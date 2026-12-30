# Inheritance margin

Observed in: Visual Studio 2022, Windows, Dark theme, editor zoom 100%
Observer: agent session, 2026-12-21, from the operator's captures of 2026-12-21
Sources: nine operator-provided captures, not kept in the repository (`2026-12-21-22-01-00.PNG`,
`2026-12-21-22-02-00.PNG`, `2026-12-21-22-03-00.PNG`, `2026-12-21-22-04-00.PNG`, `2026-12-21-22-05-00.PNG`,
`2026-12-21-22-07-00.PNG`, `2026-12-21-22-08-00.PNG`, `2026-12-21-22-08-40.PNG`, `2026-12-21-22-09-00.PNG`); the public
documentation of the C# Advanced options page under Text Editor (the Inheritance Margin group); the MIT-licensed
source of `dotnet/roslyn` (its InheritanceMargin feature) for the relationships and how targets are gathered.

## Summary

A C# file whose declarations implement, override or inherit something shows a small blue icon in a strip left of its
line numbers. A programmer sees at a glance which members take part in an inheritance relation and which types below
them depend on a declaration. Clicking an icon opens a list of the related declarations, grouped by what they are
related as, and choosing one goes to its declaration.

Each requirement names its source: **captured** (seen in the operator's captures), **documented** (public
documentation), **roslyn** (the behavior of Roslyn's inheritance margin), **operator** (a standing decision), or
**decision** (our own choice where neither captures nor documentation settle the matter).

## Requirements

### The margin and its icons

- **INHERIT-001** (captured; decision for the hidden and combined forms) — The inheritance margin lies between the
  indicator margin and the line numbers. With **Show inheritance margin** on and **Combine inheritance margin with
  indicator margin** off (the defaults) it is a strip 18 px wide at 100% zoom, filled with the editor background, and it
  moves the line numbers and the text 18 px to the right. It scales with the editor zoom like the other margins
  (EDITOR-043). While the setting is off, or while the margin is combined with the indicator margin, no strip of its own
  exists (its width is 0).
- **INHERIT-002** (captured) — A line that begins a declaration with at least one inheritance relationship shows one
  icon in the margin: a 16 × 16 px image, its left edge 1 px inside the margin's left edge and its center halfway down
  the line's box (in the captures the blue tile's 9 px start at x = 1 inside the image and y = 3, and at y = 3 the tile's
  rows line up with the line's number). Lines without such a declaration show nothing.
- **INHERIT-003** (roslyn; decision for constructors) — Declarations that can carry icons: classes, records, structs
  and interfaces that are not static, and their direct members — methods (ordinary, explicit interface implementations,
  operators and conversions), properties, indexers, events, and event fields. Enums, delegates, static classes,
  constructors, finalizers, fields, local functions and accessors never have icons.
- **INHERIT-004** (captured; decision for the unobserved icons and labels) — Every relationship has an icon: a blue
  tile 9 × 9 px with a black glyph, beside a light arrow. The glyph is a serif `I` for interfaces and interface members
  and a ring for classes, structs and their members; the arrow points up for what a declaration takes from a base or
  interface, down for what derives from or implements it, and both ways when it has relations in both directions.

  | Relationship | Where it applies | Icon | Heading in the list |
  |---|---|---|---|
  | `implementedInterface` | class or struct implementing an interface | interface tile, up arrow (captured) | Implemented interfaces |
  | `inheritedInterface` | interface inheriting an interface | interface tile, up arrow (decision) | Inherited interfaces |
  | `baseType` | class or struct with a base class | class tile, up arrow (decision) | Base types |
  | `derivedType` | class or struct with derived types | class tile, down arrow (captured) | Derived types |
  | `implementingType` | interface with implementing types | interface tile, down arrow (decision) | Implementing types |
  | `implementedMember` | member implementing an interface member | interface tile, up arrow (captured) | Implemented members |
  | `overriddenMember` | member overriding a base member | class tile, up arrow (captured) | Overridden members |
  | `overridingMember` | member overridden below | class tile, down arrow (captured) | Overriding members |
  | `implementingMember` | interface member implemented below | interface tile, down arrow (captured) | Implementing members |
  | `inheritedImport` | global imports shown at the top of a file | braces on a blue tile | our own title, see INHERIT-022 |
- **INHERIT-005** (captured for the kinds seen; decision for the rest) — When a line gathers several relationships, one
  icon stands for all of them, by the first rule that matches, with `I↑` standing for `implementedInterface`,
  `inheritedInterface` or `implementedMember`, `I↓` for `implementingType` or `implementingMember`, `O↑` for `baseType` or
  `overriddenMember`, and `O↓` for `derivedType` or `overridingMember`:
  1. `I↑` and `O↓`: two stacked tiles (interface above class) with a double-headed arrow (decision);
  2. `I↑` and `O↑`: two stacked tiles (interface above class) with an up arrow (captured: a class that implements an
     interface and derives from a class);
  3. `I↑` and `I↓`: the interface tile with a double-headed arrow (captured: an interface with base interfaces and
     implementing types);
  4. `O↑` and `O↓`: the class tile with a double-headed arrow (decision);
  5. only `I↑`: the interface tile with an up arrow (captured);
  6. only `I↓`: the interface tile with a down arrow (captured);
  7. only `O↑`: the class tile with an up arrow (captured);
  8. only `O↓`: the class tile with a down arrow (captured);
  9. only `inheritedImport`: the global imports icon (decision).
- **INHERIT-006** (decision) — Icons move with their lines as the text scrolls or the window changes; they take the
  extra height of reference hint rows above a line into account. A declaration hidden inside a collapsed region has no
  icon; the header of a collapsed region keeps its own. The margin, the icons and their hover boxes scale with the
  editor zoom.
- **INHERIT-007** (captured for the box; decision for what hovering shows) — Putting the pointer on an icon shows a
  box 18 × 18 px around it at 100% zoom: fill #2E2E2E, 1 px border #424242, with the icon's 16 px image inside. The box
  stays while the list opened from the icon is open. The pointer is the normal arrow. Resting on the icon shows a
  tooltip in our own words: for one declaration "Inheritance of {name}", for only global imports "Global imports", and
  for several declarations on a line "Inheritance of several members".
- **INHERIT-008** (documented option; decision for the look) — With **Combine inheritance margin with indicator margin**
  on, no separate strip exists and the icons are drawn centered in the indicator margin instead, with the same size,
  hover box, tooltip and click behavior. With **Show inheritance margin** off, no margin and no icons are shown, and
  the language host is asked nothing. While the indicator margin is not shown (EDITOR-003), icons that are combined with
  it have a strip of their own, as without the option (decision).

- **INHERIT-009** (observed, operator, 27 Dec) — In a comparison the text of the file, at the right, has the margin and its
  icons, also in inline mode, beside the lines of that text. An earlier version has none, since the language services know
  the file as it is now (inferred; COMPARE-036). A click opens the list there, not in another tab of the file (inferred).

### The list that opens from an icon

- **INHERIT-010** (captured) — Clicking an icon opens a list: its top left corner is at the pointer, moved left or up as
  far as needed to stay inside the window (in the captures the corner lies at the click point, over the icon). The list
  has a 1 px #424242 border, fill #2E2E2E and a shadow as menus have; it is at most 400 px tall (captured: 400 px at
  100% zoom with many targets); it is as wide as its widest row needs. When its rows are taller than its height it
  scrolls with the mouse wheel and shows at the right a scroll bar: a 9 px wide thumb in #4D4D4D, with small #999999
  arrows at its top and bottom (captured).
- **INHERIT-011** (captured; decision for the exact insets) — The list holds heading rows and target rows, each 22 px
  tall at 100% zoom. A heading row fills its row with #333333, up to the scroll bar's column when there is one; it
  carries the icon of its one relationship, 16 × 16 px, its image 7 px from the list's left edge (the blue tile starts
  8 px from it) and centered vertically in the row, and its label about 31 px from the left edge in #D6D6D6. A target
  row carries the symbol icon of the target's kind, as the completion list draws it (for example the purple cube for a
  method and the gold type icon for a class), 16 × 16 px with its image about 22 px from the left edge, then its name
  about 46 px from the left edge in #D6D6D6. Target rows under the pointer, and the target row the keys highlight, have
  the highlighted fill and border of a menu row (decision; not captured). A member row has the heading's fill and insets and
  the symbol icon of the declaration's kind. A target row that cannot be chosen has its label in the disabled text color
  and its icon dimmed.
- **INHERIT-012** (captured for names and order; decision for group order) — A target's name is written like the
  language writes it without a namespace: containing types included, generic type parameters included and special types
  shortened, as `AlbumAlphaFilterSpecification.ToExpression`, `AlwaysFalseFilterSpecificationFixture<T>.ToExpression`,
  `UserRepository.GetLibraryOwnershipAsync` and `IUserRepository.GetLibraryOwnershipAsync`. Targets are sorted by name
  (byte order), and groups appear in the order of the relationship table in INHERIT-004, each with its heading.
- **INHERIT-013** (captured; decision for dimmed rows) — Choosing a target that is declared in the files of the
  solution closes the list, opens the target's file if it is not open, and puts the caret at the start of the
  declaration's name, through the same place navigation as the Error List and the Output window (so the jump is
  recorded in the navigation history). A target whose declaration is not in the source files (one from a library, or a
  project-level global import) is shown dimmed and cannot be chosen (Rustide has no viewer for declarations outside the
  source).
- **INHERIT-043** (decision, 2026-12-30) — A list that an agent opens leaves the keyboard where it is, as the list of references does
  (REFHINT-056).
- **INHERIT-014** (decision) — Esc and a press outside the list close it without moving anywhere; the editor gets the
  focus back. Up and Down move the highlight over the choosable target rows, Home and End to the first and last, Page
  Up and Page Down by a page and scroll the highlight into view, and Enter chooses the highlighted row. Other keys do
  nothing and do not reach the text. The list closes when the document's text changes, the document closes, or one of
  the margin's settings changes.
- **INHERIT-015** (roslyn; decision for several declarations on a line) — When several declarations with relationships
  begin on one line, the one icon opens a list that first gives each declaration a heading row with its symbol icon and
  name, then its relationship groups and targets. Global imports (INHERIT-022) are not declarations: each of their
  groups has its own heading and target rows and no member heading. Only global imports on a line give the global
  imports icon.

### What relationships are found

- **INHERIT-020** (roslyn; decision for source-only targets below) — For a class, record or struct: all base classes
  other than `object` and `System.ValueType` are `baseType` targets, and all implemented interfaces, transitively, are
  `implementedInterface` targets; every class or struct in the solution's source that derives from it, transitively, is
  a `derivedType` target. For an interface: all base interfaces, transitively, are `inheritedInterface` targets, and
  every type in the solution's source that implements it or derives from it — classes, structs and derived interfaces,
  transitively — is an `implementingType` target. `object`, `System.ValueType`, `System.Enum`, error types, enums and
  delegates are never targets. Static types have no icons.
- **INHERIT-021** (roslyn) — For a member of a class or struct: the members it overrides, up its overridden chain, are
  `overriddenMember` targets; the members in the solution's source that override it, transitively, are
  `overridingMember` targets; the interface members it implements — directly, explicitly or implicitly, or through a
  member it overrides — are `implementedMember` targets. For a member of an interface: the members in the solution's
  source that implement it, and the overrides of those implementations, are `implementingMember` targets.
- **INHERIT-022** (roslyn; decision for our titles) — While **Include global imports** is on, the global imports that
  are in scope at the top of the file and come from outside it are listed on the line of the file's first `using`
  directive, or line 1 when it has none: imports that belong to no file as one group titled "Global using
  directives", and for each other file of the project with `global using` directives a group titled "Global usings in
  {file name}" (a file that the SDK generates for its `Using` items counts as such a file). Their targets are the
  imported namespaces and types in the order the compiler has them. Targets from a file lead to that file's directive;
  project-level imports have no place and are dimmed. While the setting is off nothing of this kind is asked for or
  shown.
- **INHERIT-023** (decision) — A declaration's own name in the tooltip and in the state of automation is written like
  a target's name: containing type and generic parameters included, as `Artist`, `FilterSpecification<T>.ToExpression`,
  or `UserRepository.GetLibraryOwnershipAsync`.

### Asking the language host

- **INHERIT-030** (decision; AGENTS.md rules 24 to 26) — The editor asks the language host only for declarations in
  view and in one screenful below it, only while the document is on screen and the margin is shown. A request nobody
  needs any more is cancelled, and an answer for another version or another range is dropped. On an edit the icons of
  the old text are dropped and asked for again once the text has been still for 200 ms. When the language services
  know something new (a solution finished loading, files were added, the host restarted), what is in view is asked for
  again at once. Scrolling to text not yet asked for asks for it. Requesting an icon never holds up typing, scrolling,
  coloring or the completion list.
- **INHERIT-031** (decision; the host protocol) — The frontend sends `inheritanceMargin` with `requestId`, `path`,
  `version`, `start` and `end` (UTF-16 offsets of the range searched) and `includeGlobalImports`. The host answers
  `inheritanceMargin` with `requestId` and an outcome: completed with `items`, each with `line` (counted from 1),
  `name`, `title` (only for a global import group) and `targets`, each with `relationship`, `name`, `kind` (as a
  completion entry kind), and `path`, `line` and `column` (counted from 1, column in UTF-16 units) when the target has
  a source declaration; cancelled, also for a version the host does not have or a document that is not open; or failed
  with a message, also when the range is inverted or past the end of the text. An item is returned only when its
  declaration's name begins inside the range; a global import group only when its anchor (the first `using` directive
  or the start of the text) lies inside it.
- **INHERIT-032** (decision) — The host finds the relationships with Roslyn in the background, giving way to
  interactive requests as counting references does, and answers nothing for a version that changed meanwhile. When the
  host fails or is not there, the editor shows the icons it had (none after an edit) and asks again when the language
  services know something new or the document is shown again.

### Settings, commands and automation

- **INHERIT-040** (documented; decision for the setting names) — Three settings, all changeable by agents:
  - `editor.show-inheritance-margin`, default on: **Show inheritance margin**. Shows or hides the margin and its icons
    at once in all open editors; while it is off nothing is asked of the language host.
  - `editor.combine-inheritance-margin-with-indicator-margin`, default off: **Combine inheritance margin with indicator
    margin**. Moves the icons into the indicator margin and removes the separate strip at once.
  - `editor.include-global-imports-in-inheritance-margin`, default on: **Include global imports**. Asks for and shows
    global import groups or leaves them out, asking again when it changes.

  They stand on **Text Editor > C# > Advanced** under the heading **Inheritance Margin**, labelled as the page names
  them (OPTCSHARP-004).
- **INHERIT-041** (AGENTS.md rules 61 and 62) — The state of a document has `inheritanceMargin`: for each icon in view
  its `line`, `icon` (the name of the image), `name` and `groups`, each with its `relationship`, `title` and `targets`
  (each with `name`, `kind`, `path`, `line`, `column` and `isNavigable`). The `name` is the declaration's own name
  (INHERIT-023), the names of several declarations on the line joined by `, `, or `Global imports` for a line of only
  global imports. When several declarations share a line, their groups follow each other in the order of the list. The
  state also has `inheritanceMarginMenu`: null, or while the list is open its `line` and its `rows` in order, each with
  `kind` (`heading`, `member` or `target`), `text`, `icon` (the name of the image, or null when the row has none) and
  whether it can be chosen (`isEnabled`).
- **INHERIT-042** (AGENTS.md rule 22) — Two commands:
  - `editor.open-inheritance-menu`, with `line` (the 1-based line of the icon) and optionally the document's `path`
    and the pointer's `x` and `y` in the window (when left out, the list opens below the icon at its left edge; `x` and
    `y` must be given together). It opens the list as a click does; it is enabled while a text editor shows the active
    document, and fails when the target editor has no icon on that line. A click on an icon runs it with the click's
    place.
  - `editor.choose-inheritance-target`, with `path`, `line` and `column` (the target's place, 1-based, column in
    UTF-16 units). It goes to that place (INHERIT-013). Choosing a target row in the list runs it. Both commands are
    harmless for agents.

## Measurements

| Item | Value | How measured |
|---|---|---|
| Indicator margin | 17 px wide at 100% zoom, #333333 | pixel columns of the operator's captures |
| Inheritance margin | 18 px wide at 100% zoom, editor background #1E1E1E; icon image 16 × 16 px, 1 px in from its left edge | pixel columns of the operator's captures |
| Icon tile | 9 × 9 px, #599ED3, at x = 1 and y = 3 of the 16 px image; glyph #000000; arrow #E5E5E5, 5 px wide with a 1 px shaft, center at x = 13.5 | pixel grid of the operator's captures |
| Composite icon | two stacked tiles 7 × 6 px at x = 2, y = 2 and y = 9; arrow 13 px tall | pixel grid of the operator's captures |
| Line pitch in the captures | 17 px; icon rows line up with the line number's rows | row scan of the line numbers and icons |
| Hover box | 18 × 18 px, fill #2E2E2E, border 1 px #424242, icon image 16 × 16 inside | pixel grid of the operator's captures (the box is shown while the list is open) |
| List border and fill | 1 px #424242, fill #2E2E2E | pixel rows and columns of the operator's captures |
| List padding and rows | 2 px above and below the rows; heading and target rows 22 px tall; heading row fill #333333 | pixel rows of the operator's captures |
| List height | at most 400 px; 17 target rows visible under a heading in the captures | border rows of `2026-12-21-22-07-00.PNG` and `-22-08-00.PNG` |
| List labels | heading icon image 7 px from the left border (tile at 8 px), heading label #D6D6D6 about 31 px from it; target icon image 22 px from it, target label #D6D6D6 about 46 px from it | pixel rows of the operator's captures |
| Scroll bar | thumb 9 px wide, #4D4D4D, its right edge 5 px in from the right border; arrows #999999, about 7 px wide and 4 px tall | pixel columns of `2026-12-21-22-07-00.PNG` |
| List width | as wide as the widest row needs: 380 px for long generic names, 334 px and 303 px for shorter ones | border columns of the operator's captures |

## Edge cases

- A file that belongs to no project is analyzed on its own (a loose file): relationships among declarations in that
  file are found; nothing comes from other files.
- A partial type declared in several places shows an icon on each declaration, with the same targets.
- A base type or overridden member from a library still gives its declaration an icon, though its target rows in the
  list are dimmed.
- A file with a syntax error keeps the relationships of the declarations that still have symbols; a declaration with
  no symbol has no icon.
- A static class, an enum, a delegate, a constructor and a field have no icons.
- While the solution is loading, the host may not know the derived types yet; the icons are asked for again when it
  has loaded.
- An icon on the last visible line asks for the next screenful below so that scrolling down a little shows icons at
  once.

## Out of scope

- Languages other than C#.
- Viewing declarations that are not in the source files, and the metadata viewer.
- Showing inherited members in the Completion list or the navigation bar.
- The Visual Basic options page (its Inheritance Margin rows stay unimplemented).

## Open questions

- What the product shows in its hover tooltip and its exact hover colors were not captured; our tooltip text and the
  reuse of the captured pressed-box colors are decided here.
- Whether the product lists metadata targets as enabled rows was not captured; ours are dimmed.
