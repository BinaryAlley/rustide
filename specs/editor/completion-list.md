# Completion list

Observed in: Visual Studio 2022 Community (version not recorded), Windows 10, Dark theme, default options as found,
display scaling 100% (96 DPI), editor zoom 100%
Observer: agent session, 2026-12-18; revised by an agent session, 2026-12-18, from the capture of the options page and
the operator's decision on the defaults (COMPLETION-080, COMPLETION-182)
Sources: our own SDK-style console project (one C# file declaring a class with a property, a field, an event, three
overloads of one method and a static method, an enum, an attribute class and a `Main` method with a few locals),
opened in a separate instance of the product started for this purpose, and captured with only that instance's window
in the picture (captures not kept in the repository); public documentation:
[C# code completion](https://learn.microsoft.com/en-us/visualstudio/ide/visual-csharp-intellisense),
[Using code completion](https://learn.microsoft.com/en-us/visualstudio/ide/using-intellisense?view=vs-2022),
[C# code completion options](https://learn.microsoft.com/en-us/visualstudio/ide/reference/options-text-editor-csharp-intellisense?view=vs-2022),
[Completion of types from namespaces that are not imported](https://learn.microsoft.com/en-us/visualstudio/ide/reference/intellisense-completion-unimported-types-extension-methods?view=vs-2022),
[AI-assisted ranking of completions](https://learn.microsoft.com/en-us/visualstudio/intellicode/intellicode-visual-studio)

## Summary

The completion list is the small list of suggestions that appears below the caret while a programmer types C# code:
the names, keywords and snippets that can go at that position, filtered by the letters typed so far. The programmer
picks one with the arrow keys or the mouse and commits it with Tab, Enter or a punctuation key, so long names are
typed with a few keystrokes and misspellings are avoided. Beside the selected item, a description box shows the
item's signature and its documentation summary. A filter bar at the bottom narrows the list to kinds of items, and
can add types from namespaces the file does not import. Our name for the feature is "completion list"
([../../docs/feature-names.md](../../docs/feature-names.md)).

Each requirement names its source: **observed** (seen in the product with our own sample), **public documentation**,
or **inferred** (a reading of the evidence that the operator should confirm). Colors are Dark theme tokens in
[../theme/dark.md](../theme/dark.md) (THEMEDARK-092 to THEMEDARK-102, plus code colors already listed there). Sizes are
screen pixels at 100% display scaling.

The items come from the language host (AGENTS.md rule 4): Rustide's frontend draws the list, filters, sorts and
commits; the host supplies the items, their kinds, the description text and the edits a commit makes (inferred
division of work; the product shows no such split).

**Words used below.** The *word* is the identifier being typed at the caret: the run of letters, digits and
underscores around the caret (empty right after a `.` or a space). The *filter text* is the word's text. An item is
*fully selected* when its row is filled, and *softly selected* when its row only has an outline (COMPLETION-083).

## Requirements

### When the list opens

- **COMPLETION-001** — Typing the first letter of an identifier where a name can be written (the start of a
  statement, the right side of an assignment, an argument) opens the list (observed: `p`, `P`, `S`, `q`, `Z`, `x` on
  an empty line of a method body). It appears about a tenth of a second after the keystroke (observed with a window
  poll; for reference only, AGENTS.md rule 41).
- **COMPLETION-181** — The list opens as soon as possible, and the first list in a document opens as quickly as the
  later ones (operator, 2026-12-18: the list should open at once; waiting for it interrupts typing). The language host
  prepares a document for completion when the document opens and when the solution has loaded, before any list is
  asked for, so the first keystroke does not pay for that preparation (inferred: measured on a sample solution, the
  first list after opening took 0.4 to 0.8 s and later lists about 15 to 25 ms; for reference only, AGENTS.md rule
  41). Preparing never delays a list asked for meanwhile, and never runs on the typing path (AGENTS.md rule 24).
- **COMPLETION-002** — Typing `.` after an expression opens the list of that expression's members (observed after a
  local, a class name, a string local, an enum name and the `int` keyword). Committing an item with `.` opens the next
  list at once (COMPLETION-066).
- **COMPLETION-003** — Typing a space after `new` opens the list, with the type the context expects fully selected
  (observed: in `Plot p2 = new `, the class `Plot` was selected). The public documentation adds return statements as
  such a context.
- **COMPLETION-004** — Typing a space after `=` in an assignment to an enum-typed variable opens the list with the
  enum type fully selected; the enum's members are offered as qualified names (`Season.Spring`, `Season.Summer`, ...)
  beside the other items (observed). Typing a space after `as` or `is` opens a filtered list (public documentation).
- **COMPLETION-005** — Typing `(` after a method name, or `[` after an expression, opens the list for the first
  argument or index, after the closing bracket has been inserted (observed: `Plant(`, `plot.Water(`, `plot[`). After
  `(` the parameter information box also opens, directly below the line, and the list begins below the box
  ([parameter-info.md](parameter-info.md), PARAMINFO-011).
- **COMPLETION-006** — In an attribute list, typing `[` alone does not open the list; typing the first letter of the
  name does. Attribute classes are offered without their `Attribute` suffix (`Marker` for `MarkerAttribute`, `MarshalAs`)
  (observed).
- **COMPLETION-007** — After `using `, typing the space does not open the list; typing the first letter of the
  namespace does, offering namespaces, keywords such as `static`, and snippets (observed).
- **COMPLETION-008** — The list does not open while typing inside a `//` comment, inside a string literal, in a number
  (`count = 3` left no list open), or while typing the name of a new local whose type is a built-in type (`int c`)
  (observed). The public documentation says the same of comments and strings. One kind of string is an exception:
  regular expressions (COMPLETION-182).
- **COMPLETION-182** — **Regular expressions.** Inside a string literal that is a regular expression, the list offers
  the pieces of the regular expression language, such as `\d` or `[^ ]`, each with a few words that say what it matches
  (Roslyn's published source, under the MIT license; capture: the options page has "Show completion list" under "Regular
  Expressions", on).
  - It opens when `\`, `[`, `(` or `{` is typed, and with Ctrl+Space; a letter does not open it (same source). What is
    offered at a place, and what is inserted, comes from the language service and is shown unchanged; filtering, keys
    and looks are those of every list.
  - Which strings count is the same as for coloring (SYNTAX-070): today the literal after a `// lang=regex` comment.
    When coloring learns to recognize more of them (question 5 of [syntax-coloring.md](syntax-coloring.md)), this list
    follows (decision).
  - It is the setting `csharp.show-completion-in-regular-expressions`, on by default (operator, 2026-12-18), which
    agents may change. Off, no list opens there by typing or with Ctrl+Space (decision).
  - Until the language host offers these items, no list opens in any string, and the option is in the not-implemented
    red (AGENTS.md rule 30).
- **COMPLETION-009** — While typing the name of a new local whose type is a class, the list opens in suggestion mode
  (COMPLETION-080) offering a name built from the type, made unique if needed (observed: `Plot p` offered `plot1`,
  `plot` being taken), described as a suggested name (COMPLETION-147).
- **COMPLETION-010** — **Complete Word** (Ctrl+Space): when exactly one item matches the word, the word is completed
  at once and no list appears (observed: `greetin` became `greeting`). When several match, the list opens filtered by
  the word as if it had been typed (observed: `plo` gave `plot`, `plots`, `Plot`). On an empty word it opens the full
  list, scrolled to and softly selecting the most recently committed item (observed). Command label and key from the
  public documentation.
- **COMPLETION-011** — **List Members** (Ctrl+J) opens the list without completing, even when one item matches, and
  shows every item, not only the matches: the items matching the word come first, best match selected, followed by
  all other items in alphabetical order (observed with `greetin` and `plo`). Command label and key from the public
  documentation.
- **COMPLETION-012** — Deleting a character while the list is closed does not open it (observed). The product has an
  option to change this, off by default (public documentation). In Rustide it is the setting
  `completion-list.show-after-deleting` (options page, "Show completion list after a character is deleted"), which agents
  may change. On, Backspace and Delete open the list, filtered by what is left of the word, when the caret is then in or
  beside a word; deleting a whole word at once does not, nor does deleting while the edits of an item are awaited
  (COMPLETION-185) (decision).

### What the list contains

- **COMPLETION-020** — The list offers every kind of name valid at the position, each kind with its own icon
  (COMPLETION-120): locals and parameters, fields, constants, properties, events, methods, extension methods, enum
  members, classes (records included, inferred), structures, interfaces, enums, delegates, namespaces, keywords
  (`sbyte`, `scoped`, `static`, `global`, `goto`) and snippets (`propfull`, `cw`, `#if`, `#region`) (observed). Members
  inherited from base types are included (observed: `Equals`, `GetHashCode`, `GetType`, `ToString` on a class).
- **COMPLETION-021** — Overloads of a method are one item, shown once by name (observed: three overloads of `Water`
  gave one `Water` row). The description counts the others (COMPLETION-143).
- **COMPLETION-022** — A generic type or method shows `<>` after its name (`Predicate<>`, `PriorityQueue<>`,
  `CreateChecked<>`); the brackets are not inserted on commit (inferred).
- **COMPLETION-023** — Types from namespaces the file does not import are offered too, each with its namespace as
  secondary text at the right end of the row (`Plane` with `System.Numerics`) (observed). While the expander is on
  (COMPLETION-162), they are added when the filter text first has two letters (observed: present for `Pl`, `qu`, `SB`,
  `StrBu`; absent for `p`, `q`, `Z`, also after 9 s), or when the user presses the expander before that. Once added they
  stay for as long as this list is open and the expander is on, whatever the word's length (observed for one letter, after
  Backspace and after Alt+A; for an empty word by decision). *Revised 2026-12-24 (observed, answer 11; before, they never
  appeared with one letter).* The list does not wait for them: adding them is only filtering what the language host has
  already given, and asks it nothing (AGENTS.md rules 24 and 26). Committing one inserts the name and adds the `using`
  directive for its namespace among the file's other `using` directives, in sorted position (observed: `using
  System.Text;` was added after `using System.Collections.Generic;`); a single Undo removes both (observed).
- **COMPLETION-024** — A snippet item shows the snippet's title as secondary text (observed: `cw` with
  `Console.WriteLine`).
- **COMPLETION-025** — Members that are not public carry a small overlay on their icon: a padlock for private
  (observed on a private static method); the public documentation names further overlays for protected and internal
  members (COMPLETION-121).
- **COMPLETION-026** — After `EnumName.`, the enum's members are listed by their own names, in alphabetical order
  (not declaration order) (observed: `Autumn`, `Spring`, `Summer`, `Winter`).

### Sorting and preselection

- **COMPLETION-030** — With no filter text the items are in alphabetical order, ignoring case; names starting with `#`
  come first (observed: `#if`, `#region`, `AccessViolationException`, `Action`, ...; `plot` before `Plot`). The members of
  the enum that the place expects, which are offered with the enum's name before them (COMPLETION-004), are in the order of
  their declaration, at the place of the enum's name (observed 2026-12-24, answer 7: `Season.Spring`, `Season.Summer`,
  `Season.Autumn`, `Season.Winter`; the language host says the order with each item's sort text).
- **COMPLETION-031** — With filter text, the matching items are sorted by how well they match, best first, and
  alphabetically within each group (observed; the grouping is our reading of these lists):
  1. exact match with the same case (`plot` for `plot`);
  2. exact match ignoring case (`Plot` for `plot`);
  3. prefix with the same case (`plots` for `plo`; `Plant`, `PlatformID`, `Plot` for `Pl`);
  4. prefix ignoring case (`plot`, `plots` for `Pl`; `ParamArrayAttribute`, `Plant` for `p`);
  5. word-start ("camel hump") matches (`IUnaryPlusOperators<>`, `ObsoletedOSPlatformAttribute` for `Pl`;
     `SafeBuffer`, `SerializationBinder` for `SB`);
  6. matches inside a word (`ApplicationException` for `pli`).

  Within each group, items from imported namespaces come before items from namespaces that are not imported
  (observed: `Plot` before `Plane`, `Queue<>` before `QualifiedAce`).
- **COMPLETION-032** — When the filter text is a single character, the list keeps all items: the matching ones first,
  as in COMPLETION-031, followed by all the others in alphabetical order (observed for `q`, `Z`, `S` after `using`,
  and a single `x`). From two characters on, only matching items remain (COMPLETION-040). Of the items from namespaces
  that are not imported, if they have been added (COMPLETION-023), only the matching ones are shown, after all matching
  items from imported namespaces however well they match (observed for the place, answer 11; that the others are left out
  is a decision).
- **COMPLETION-033** — When the list opens with filter text, the first item in the sorted order is fully selected,
  except that among equally good matches the most recently committed item is chosen (observed: `Pl` selected `Plant`
  at first, and `Plot` after `Plot` had been committed). When the context expects a type, that type is fully selected
  (COMPLETION-003, COMPLETION-004).
- **COMPLETION-034** — When the list opens with no filter text (after `.`, `[`, `(`, or Ctrl+Space on an empty word),
  the most recently committed item in the list is softly selected and scrolled into view; if none of the list's items
  has been committed before, the first item is softly selected (observed: `plot` after `[`, `greeting` after
  Ctrl+Space, `Plant` after `Plant(`, `Equals` first after `plot.`). The product forgets the recently committed items
  when it closes (public documentation).

### Filtering while typing

- **COMPLETION-040** — Each letter typed while the list is open filters the list again by the whole word (observed). An
  item matches when the filter text is (observed): a prefix of its name in any case (`pl` matches `Plot`); the starts
  of the name's words in order, each word start matched by one or more of its leading letters, in any case (`SB` and
  `sb` match `SafeBuffer`; `StrBu` matches `StringBuilder`; `ion` matches `IReadOnlyCollection<>` as I-On); or, with
  three or more letters, a run of letters inside a word (`pli` and `xcep` matched mid-word; `pl` did not match
  `ApplicationException`).
- **COMPLETION-041** — In each matching item, the letters that matched the filter text are drawn bold, in the item's
  usual text color; the other letters stay regular (observed for prefix, word-start, mid-word and case-insensitive
  matches). With no filter text nothing is bold.
- **COMPLETION-042** — The list shrinks to the number of matching items when they fit without scrolling, and grows
  again as they increase (observed: 6 rows for `pl`, 3 for `plo`).
- **COMPLETION-043** — When a typed letter leaves no item matching, the list stays open showing the items that matched
  before that letter, with nothing bold, and the first one softly selected (observed: `plx` kept `plot`, `plots`,
  `Plant`, ...). When nothing matched a single typed character, all items are shown with the first softly selected
  (observed for `x`).
- **COMPLETION-044** — Backspace while the list is open filters again by the shorter word. Deleting the word's last
  character leaves the list open with all items and the previously selected item softly selected, scrolled into view
  (observed).
- **COMPLETION-045** — Moving the caret with Left or Right inside the word keeps the list open and filtered by the
  whole word (observed). Moving it out of the word (before its first character) closes the list (observed).

### Selecting

- **COMPLETION-060** — Down and Up move the full selection one item, scrolling the list to keep it in view (observed).
  When the selection is soft, the first Down (or Up, inferred) makes the same item fully selected without moving
  (observed: Down in suggestion mode, and six presses from a soft first item reached the sixth item).
- **COMPLETION-061** — Page Down and Page Up move the selection by the number of rows the list shows, counting a
  partly visible row (9 in the 8½-row list), scrolling so the selected item is the last or first visible row
  respectively (observed).
- **COMPLETION-062** — Home and End are not taken by the list: they move the caret in the editor as usual, which
  closes the list (observed for Home; End inferred).
- **COMPLETION-063** — Clicking an item fully selects it and leaves the list open and the keyboard focus in the editor
  (observed). Double-clicking an item commits it (observed). Rows have no hover highlight (observed).
- **COMPLETION-064** — The mouse wheel scrolls the list by three items per notch without changing the selection
  (observed). The description box stays where it was while its item is scrolled out of view (observed), until something
  else than the wheel changes the selection or the items (decision).

### Committing and closing

- **COMPLETION-065** — Committing replaces the whole word (not only the part before the caret, inferred) with the
  selected item's text and closes the list. A method is inserted by name only, without parentheses (observed:
  `plot.Wat` + Tab gave `plot.Water`).
- **COMPLETION-066** — **Tab** commits the selected item, whether fully or softly selected (observed). **Space** and
  these punctuation keys commit the fully selected item and are then typed after it (observed: `.`, `(`, `[`, `;`,
  `,`, `+`, `=`, space, and 2026-12-24, answer 9: `)` `]` `:` `<` `>` `?` `!` `-` `*` `/` `%` `&` `|` `^` `~` `@` `#` `\`
  `"` `'` `}` `{`). Any other character that cannot be part of a name does the same (inferred). What the typed key
  then does is ordinary editing: `(` and `[` get their closing bracket, `.`, `(` and `[` open a new list
  (COMPLETION-002, COMPLETION-005), `;` triggers formatting of the statement.
- **COMPLETION-067** — **Enter** commits a fully selected item and inserts no line break, whether or not the word was
  typed in full (observed with `plo` and with `plot`). With a soft selection, Enter does not commit: it closes the list
  and inserts a line break as usual (observed). The product has an option that makes Enter also insert a line break
  after a fully typed word, or always (public documentation); the observed behavior is the product's default as found.
- **COMPLETION-068** — Committing a snippet item expands the snippet at once (observed: `cw` + Tab gave
  `Console.WriteLine();` with the caret inside the parentheses). Snippet expansion itself is out of scope.
- **COMPLETION-069** — **Esc** closes the list and keeps the typed text unchanged (observed).
- **COMPLETION-070** — The list closes when the editor loses the keyboard focus (observed: a click in Solution
  Explorer) and when the caret leaves the word (COMPLETION-045). Opening a menu, of the main menu or any other, takes the
  focus too: the list closes, so it never lies above a menu, and an answer that arrives while the menu is open opens
  nothing (decision, 2026-12-25).
- **COMPLETION-183** — **An item is committed for the text its list was made for** (decision, 2026-12-25). It concerns the
  items whose edits the language host makes, such as snippets, overrides and types that are not imported. What was typed
  since the list was asked for does not keep them from being committed.
  - `version` in `completionCommitRequest` is the version of the text that the list was asked for, not that of the text as
    it is now. The host makes the change on the document that it keeps with the list. The edits of the answer are in the
    offsets of that version, and the caret in the text that these edits make of it.
  - The host answers as long as the document is open and the entry is in its latest list, whatever was typed since, also
    when the frontend has given it the whole text anew meanwhile. It answers `cancelled` for any other version, for an entry
    of a list that a newer one has replaced, and for every list from before the document was closed, even if it has been
    opened again.
  - The frontend carries the edits forward to the text as it is now (AGENTS.md rule 25). The edit that covers the word
    reaches to the end of the word as it is now, so that no letter typed since is left over (COMPLETION-065); the others are
    mapped as usual.
- **COMPLETION-184** — **Several carets** (EDITOR-100; decision, 2026-12-25). An item is committed at every caret whose word
  is the same as the one at the main caret, in one undo step, and all the carets stay. An item whose edits the language
  host makes puts its text in at each of them, and makes its other edits, such as a `using` directive, once. When the words
  at the carets differ, or something is selected, no list opens and an open one closes.
- **COMPLETION-185** — **While the edits of a committed item are awaited** the user can go on working (decision, 2026-12-25;
  AGENTS.md rules 24 and 25). When the edits come:
  - Nothing that was typed is lost. Text typed at the start of the word stays before the item. Text typed right behind the
    word goes to the caret that the item asks for, such as the one between the parentheses of a snippet; with an item that
    asks for none, or that a character has committed, it stays behind the item, with that character first.
  - What the item puts in gets the line breaks of the document.
  - If the word was changed or taken away meanwhile, nothing is put in and nothing is said. Undo and Redo drop every item
    that is awaited, and so does another text of the document, such as one loaded from the disk, which also closes an open
    list.
  - Further items can be committed meanwhile; each of them is put in. A `using` directive that two of them bring is added
    once. Directives that several of them bring to the same place stand in the order in which the language host puts
    them, `System` first, one below the other. An alias or a `using static` that comes there is only put in: the code is
    correct, but may not be sorted.
  - While an input method composes text, the edits wait until it has finished.
  - The next list that `.`, `(` or `[` opens when it commits an item (COMPLETION-066) is asked for after the edits were
    made, since the language does not know the shortened word, if the caret is still behind that character or in a name
    begun there and no other list has opened.
- **COMPLETION-186** — When the language cannot give a list that typing asked for, nothing is said, as with formatting
  (FORMAT-022). Complete Word and List Members say why there is none (decision, 2026-12-25).
- **COMPLETION-187** — **On an empty line whose caret stands at the indentation that the line needs** (EDITOR-130), committing
  an item first writes that indentation as real white space, as typing a letter there does (EDITOR-131), in the same undo
  step (decision, 2026-12-25). With an item whose edits the language host makes, the white space is there at once; if
  something is typed before the edits come, that and the item are steps of their own.

### Suggestion mode

- **COMPLETION-080** — Ctrl+Alt+Space switches between completion mode and suggestion mode, for every list opened
  afterwards until pressed again (observed; key and the two mode names from the public documentation). In Rustide it is
  a command (AGENTS.md rule 22) with that key. In which mode Rustide starts is the setting
  `completion-list.default-mode` (options page, "Default completion mode:"; public documentation for the choices), which
  agents may change:

  | Choice | Value | At the start of Rustide |
  |---|---|---|
  | Automatic, the default (operator, 2026-12-18) | `automatic` | completion mode: punctuation and Enter commit (COMPLETION-066, COMPLETION-067) |
  | Tab-only | `tab-only` | suggestion mode, in which only Tab commits what the user has not chosen (COMPLETION-082); the documentation says that it completes only on Tab, and that this is suggestion mode is inferred |
  | Last used | `last-used` | the mode in use when Rustide was last closed, completion mode the first time |

  With each choice the key still switches for the rest of the session, in all documents. With "Automatic" and "Tab-only"
  the switch is forgotten when Rustide closes. With "Last used" it is kept as `completion-list.last-mode`, a setting on
  no page with the values `completion` and `suggestion`, written only while "Last used" is chosen (decision). Choosing another default takes effect at once, as if Rustide had just started (decision).
- **COMPLETION-081** — In suggestion mode the list has an extra row at its top showing the typed text in bold, its text
  aligned with the item names, separated from the items by a 2 px line (THEMEDARK-093); the best match is softly
  selected (observed).
- **COMPLETION-082** — In suggestion mode, space and punctuation do not commit: they are typed after the word as typed
  (observed for space). Tab commits the softly selected item; Down fully selects it, after which it commits like in
  completion mode (inferred for keys other than Tab); Enter with the soft selection inserts a line break (observed).
- **COMPLETION-083** — A fully selected row is filled with THEMEDARK-094 and its text drawn in THEMEDARK-096. A softly
  selected row has no fill: a 1 px outline in THEMEDARK-094 around the row's text area (the row without its icon
  column), and its text keeps the normal item color (observed in both modes).

### Layout

- **COMPLETION-100** — The list is a popup over the editor, not clipped to it: near the right edge of the editor it
  extends over the neighbouring tool window (observed).
- **COMPLETION-101** — Horizontal position: the list's left outer edge is at the left edge of the word's first
  character, so the icons stand under the word's start and the item names begin 22 px to its right (observed: word
  start and list edge both at the same pixel column, after a `.` and on an empty word). In an editor that is split side
  by side it moves to the left to stay in its pane (SPLIT-038).
- **COMPLETION-102** — Vertical position: the list opens below the caret's line, its top outer edge 4 px below the
  bottom edge of the caret line box (observed). When it does not fit between the line and the bottom of the editor,
  it opens above the line instead, its bottom outer edge directly against the top edge of the caret line box (observed
  near the bottom of the editor, and at 200% zoom over the text). When there is no room above it either, it is below the
  line, moved up only as far as Rustide's window needs (decision).
- **COMPLETION-103** — Rows are 20 px tall. The list shows at most 8½ rows (171 px of rows) and scrolls beyond that;
  with fewer items it shows exactly as many rows as items (observed: list heights 202 px with 9 or more items, 191 px
  with 8, 151 px with 6, 111 px with 4).
- **COMPLETION-104** — Width: the rows that have been on the screen since the list opened decide it, the partly visible
  one too. The list is wide enough for the widest of them, its name and its secondary text, and at least as wide as its
  filter bar. It only grows: scrolling back, filtering to fewer items or taking a letter away leaves it as wide as it was,
  and the next list starts anew. *Revised (2026-12-24, observed, answer 5; before, the exact rule was open).* Observed
  widths: 312 px with the full general list and ten filter buttons, unchanged when filtering to fewer items; 360 px once
  items with namespaces appeared; 144 px for a member list with four filter buttons; 150 px for `int.`; 71 px for an
  enum's four members with one filter button; 88 px and then 529 px when a very long name came into view.
  - No list is wider than Rustide's window, in which it is drawn. A list that would reach over the window's right edge
    moves to the left as far as it needs, and what does not fit in a list as wide as the window is cut off at the right
    (decision: at the edge of the screen the product was not tried).
- **COMPLETION-105** — Inside a row, from the left (observed, measured from the list's left outer edge): the 1 px
  border, the icon column 19 px wide holding a 16 × 16 icon centered vertically, then the text area, which holds the
  selection fill or outline; the name's first letter starts 2 px into the text area. Secondary text (namespace,
  snippet title) is right-aligned at the right end of the text area.
- **COMPLETION-106** — When the items do not all fit, a vertical scroll bar 18 px wide takes the right end of the item
  rows: a track with a 9 px wide thumb in its middle and small triangle arrows at both ends, in the colors of
  THEMEDARK-017 (observed). Without overflow there is no scroll bar and the rows run to the right border. The mouse does on
  it what SCROLLBAR-010 to SCROLLBAR-014 say, and the list stays open (decision, 2026-12-30).
- **COMPLETION-107** — The list has a 1 px border (THEMEDARK-093) on all sides and the background THEMEDARK-092. It
  casts no shadow (observed: the editor background continues right below the border).
- **COMPLETION-108** — Item text uses the environment's UI font, not the editor font, at the same size as menus and
  Solution Explorer: capital letters 9 px tall (observed), which matches a 9-point font at 100% (inferred). Names are
  drawn in THEMEDARK-095, secondary text in THEMEDARK-095's secondary role (same value), the selected name in
  THEMEDARK-096. The font's name cannot be measured (question 1).
- **COMPLETION-109** — **Zoom.** The whole list follows the zoom of its editor: rows, icons, text, borders and lines,
  scroll bar, filter bar, the 4 px below the line, and the description box. All sizes in this spec are those at 100%.
  Lengths are rounded to whole pixels, and none gets smaller than 1 px (decision, as the editor's rows). At every zoom the
  list shows at most 8½ rows. When the zoom changes while a list is open, the list changes with it (decision).
  *Added 2026-12-24 (observed, answers 2 and 6):* rows are 18 px tall and the list 182 px at 90%, 20 px and 202 px at
  100%, 40 px and 404 px with a border of 2 px at 200%.

### Icons

Rustide draws its own icons (AGENTS.md rule 16). Each kind gets an icon drawn in the completion icon palette
(THEMEDARK-102), 16 × 16 px at 100%. The descriptions below give the metaphor, shape and color seen, so a similar but
distinct drawing can be made; the same icons are used on the filter buttons (COMPLETION-160).

- **COMPLETION-120** — Icons per kind (observed):
  - **Local or parameter**: a small blue box drawn in perspective (like a brick), outlined, between a pair of light
    gray square brackets.
  - **Field**: the same blue box without brackets.
  - **Constant**: a light gray square outline holding a short blue equals sign.
  - **Property**: a light gray wrench, diagonal.
  - **Event**: a gold lightning bolt, outlined.
  - **Method**: a purple cube in perspective, outlined, with a dark fill.
  - **Extension method**: the method cube with a small light arrow pointing down at its lower right, drawn with a
    dotted shaft.
  - **Enum member**: two stacked cards, the back one outlined in blue, the front one filled blue with a white bar.
  - **Class**: a gold outline diagram of three small squares joined by lines, the squares turned like diamonds.
  - **Structure**: two overlapping filled blue squares, the back one darker.
  - **Interface**: a blue "lollipop": a small circle on a line joined to a larger circle.
  - **Enum**: two stacked gold cards with text lines, outlined.
  - **Delegate**: a purple briefcase, outlined.
  - **Namespace**: a pair of gray curly braces.
  - **Keyword**: four light gray horizontal text lines of different lengths, the first drawn as a blue outlined bar.
  - **Snippet**: a dark gray square with a light outline whose bottom edge is dotted.
- **COMPLETION-121** — Access overlays sit on the icon's lower right corner: a small light gray padlock for private
  members (observed); the public documentation lists a star for protected and a heart for internal members.

### Description box

- **COMPLETION-140** — While an item is selected (fully or softly), a description box shows beside the list, about
  0.4 s after the selection settles; when the selection moves, the old box disappears at once and the new one appears
  after the same delay (observed with a window poll: 350–460 ms; for reference only, AGENTS.md rule 41).
- **COMPLETION-141** — Position: the box's left edge directly against the list's right outer edge, its top at the
  top of the selected row (observed). When the box does not fit between the list and the right edge of the screen,
  it is placed left of the list instead, its right edge directly against the list's left outer edge, still at the
  selected row's height (observed). When it fits on neither side, it takes the side with more room and wraps there
  (COMPLETION-142; observed in two cases, the rule is inferred). *Revised (2026-12-24, observed, answers 8 and 10):*
  - Rustide draws the box inside its window, so the window's edges stand for those of the screen (decision). A box that
    would reach over the bottom of the window moves up as far as it needs (decision). Where the side with more room has
    not even five line heights for a text, the box is left out (decision).
  - The box stays when the view scrolls under the open list, and moves with the list (decision: that the product seems to
    lose it then is not copied).
- **COMPLETION-142** — Look: 1 px border THEMEDARK-100, fill THEMEDARK-099, padding about 3 px at the left and top and
  4 px at the right, lines 16 px apart, in the same UI font as the list (capital letters 9 px tall). The box is as wide
  as its longest line (observed: 24 px tall for one line, 40 px for two). *Revised (2026-12-24, observed, answer 8; before,
  the width and the wrapping were open):* it has no maximum width of its own. Only a line longer than the room beside the
  list wraps, between words.
- **COMPLETION-143** — Contents: the first line is the item's signature, colored like code (THEMEDARK-066 for
  keywords, the type colors THEMEDARK-081 to THEMEDARK-083 for type names, THEMEDARK-084 for the method name,
  THEMEDARK-085 for local and parameter names, THEMEDARK-069 for punctuation, THEMEDARK-101 for other text), for
  example `void Plot.Water()`, `string Plot.Name { get; set; }`, `bool object.Equals(object? obj)`. For a method
  with overloads, the first overload's signature is followed by a plain-text count of the others, "(+ 2 overloads)".
  The second line is the documentation comment's summary in THEMEDARK-101, when there is one (observed).
- **COMPLETION-144** — Prefixes and special forms (observed): a local is shown as `(local variable) Plot? plot`; an
  extension method as `(extension) ReadOnlyMemory<char> string?.AsMemory() (+ 4 overloads)`; a type as `class
  Demo.Plot`, `readonly struct System.SByte`, `enum Demo.Season`; a namespace as `namespace System`; an enum member
  with its value, `Season.Autumn = 2`; a keyword as its name followed by the word for keyword.
- **COMPLETION-145** — For a snippet item, the box shows the snippet's title, then a line saying it is a code snippet
  for that title (observed). Rustide writes this line in its own words (AGENTS.md rule 15).
- **COMPLETION-146** — When an item has the same name as a snippet (such as `Equals`), the box adds a last line
  telling the user to press Tab twice to insert the snippet (observed). Rustide writes this line in its own words;
  whether it implements the double Tab is question 13.
- **COMPLETION-147** — For a suggested name (COMPLETION-009), the box only says that it is a suggested name (observed),
  in our own words.

### Filter bar

- **COMPLETION-160** — Below the rows, separated from them by a 1 px line (THEMEDARK-093), a bar 28 px tall holds
  square buttons 24 × 24 px at a 28 px pitch, each showing a kind's icon (COMPLETION-120). From the left: the
  expander button (COMPLETION-162), a 2 px vertical separator (THEMEDARK-093), then one button per kind present in the
  list's full set of items, in this order (observed across several lists): namespaces, classes, structures,
  interfaces, enums, enum members, delegates, constants, fields, events, properties, methods, extension methods, locals
  and parameters, keywords, snippets. *Revised 2026-12-24 (observed, answer 7; before, the place of the enum members was
  open).* Kinds absent from the list get no button (observed: the member list of a class showed only fields, events,
  properties, methods). The last button of all comes with COMPLETION-166.
- **COMPLETION-161** — Each kind button toggles a filter. While one or more are on, the list shows only items of
  those kinds (several on combine) and keeps the filter text applied; turning the last one off shows all kinds again
  (observed with the keyboard). A button that is on is filled with THEMEDARK-097 and keeps its icon's colors; while
  any filter is on, the buttons that are off are drawn dimmed (THEMEDARK-098) (observed). Buttons for kinds that have
  no item matching the current filter text are drawn dimmed too, and look the same (observed with `pl`, and answer 12).
  Only the glyph is dimmed, not a fill behind it (inferred), and the expander never is (observed).
- **COMPLETION-162** — The expander button (a green plus inside four light gray corner marks) turns the items from
  namespaces that are not imported on and off (COMPLETION-023). It is filled with THEMEDARK-097 while such items are
  in the list, and not filled when they are off or have not been added (observed: off for one-letter filters; Alt+A
  removed them and Alt+A again restored them). Pressed while they have not been added yet, it adds them (observed). It is
  on by default (public documentation).
  - Whether it is on when a list opens is the setting `completion-list.show-unimported-items`, on by default (options page,
    "Show items from unimported namespaces"; OPTCSHARP-012), which agents may change. With the setting off, the expander
    still adds the items to the open list (decision).
- **COMPLETION-163** — Pointing at a button, the expander too, fills it with THEMEDARK-097 and, after a moment, shows a
  tooltip below it naming what the button does and its key in parentheses (observed). A button held down with the mouse
  looks the same, and it acts when the mouse button is let go on it (observed 2026-12-24, answer 12); let go elsewhere, it
  does nothing (decision, as every button). The keys, which work while the list is open
  (observed for Alt+M, Alt+C, Alt+A), are: expander Alt+A; namespaces Alt+N; classes Alt+C; structures Alt+S;
  interfaces Alt+I; enums Alt+E; delegates Alt+D; constants Alt+O; fields Alt+F; events Alt+V; properties Alt+P;
  methods Alt+M; extension methods Alt+X; locals and parameters Alt+L; keywords Alt+K; snippets Alt+T; enum members
  Alt+B (observed in the tooltips). Rustide's tooltip text is our own, for example "Methods only (Alt+M)" and "Include
  types from other namespaces (Alt+A)". The tooltip looks like the description box (inferred from the captures).
- **COMPLETION-164** — Every filter button and the expander is also a registered command with the key above, so it
  works headless (AGENTS.md rules 22 and 62) (requirement of ours, not an observation).

- **COMPLETION-166** — *(A later stage, not built.)* At the right end of the bar, after the snippets, one more button shows
  only the items whose type fits what the place expects (observed 2026-12-24, answer 7, after `season = ` and after `plot.`
  on an empty statement); its key is Alt+J. It needs the language host to say of each item whether its type fits, which the
  protocol does not have: the host only says which single item is preselected. Its icon is to be our own drawing (AGENTS.md
  rule 16). Until then Rustide has neither the button nor the key.

- **COMPLETION-165** — The setting `completion-list.show-item-filters`, on by default (options page, "Show completion item
  filters"; OPTCSHARP-012), which agents may change, says whether lists have the filter bar. Without the bar the keys of
  COMPLETION-163 and their commands work as before, and the list is as wide as its rows need (decision).

### Suggestions ranked by a model

- **COMPLETION-180** — The product can rank, with a trained model, the items most likely wanted at the position and
  place them at the top of the list, each marked with a star (public documentation). No starred items appeared in
  the installation observed (after `Console.` and after a string local's `.`), so their look was not seen. Whether
  Rustide should offer anything like it is question 3; until decided, Rustide has no such ranking.

## Measurements

All at 100% display scaling and 100% editor zoom, from screen captures of our own instance's window (PNG, sampled
with a script). Text is drawn with subpixel antialiasing, so text colors are the per-channel maximum inside the
glyphs, checked against the exact code colors where they occur in the description box.

| Item | Value | How measured |
|---|---|---|
| List background | #1F1F1F (THEMEDARK-092) | pixel runs across rows |
| List border, filter bar line, expander separator, suggestion-mode line | #2E2E2E, 1 px (separator and suggestion-mode line 2 px) (THEMEDARK-093) | pixel runs |
| Selected row fill; soft selection outline | #3D3D3D; outline 1 px (THEMEDARK-094) | pixel runs |
| Item and secondary text | #D6D6D6 (THEMEDARK-095) | channel maximum in names and namespaces |
| Selected item text | #FAFAFA (THEMEDARK-096) | channel maximum on the selected row |
| Filter button on, hovered, expander on | fill #3D3D3D, 24 × 24 px (THEMEDARK-097) | pixel runs |
| Dimmed filter button glyph | about #4E4E4E (THEMEDARK-098) | brightest pixel of dimmed glyphs |
| Scroll bar | track #2E2E2E 18 px, thumb #4D4D4D 9 px, arrows #999999 (THEMEDARK-017) | pixel runs |
| Description box | fill #424242 (THEMEDARK-099), border #3D3D3D (THEMEDARK-100), plain text #F1F1F1 (THEMEDARK-101) | pixel runs; channel maximum |
| Description code colors | #569CD6, #4EC9B0, #DCDCAA, #9CDCFE, #DCDCDC occur as exact pixels | most common pixels in the signature |
| Row height | 20 px | icon repeat distance |
| Rows visible before scrolling | 8½ (171 px) | list heights with many items |
| Filter bar | 1 px line + 28 px bar; buttons 24 px, pitch 28 px | pixel runs |
| Icon | 16 × 16 px in a 19 px column | pixel runs |
| Name start | 22 px right of the list's left outer edge (20 px to the selection's left edge) | pixel runs |
| Gap below the caret line box | 4 px; above: 0 px | pixel runs, list below and above |
| Capital letter height, list and description | 9 px | glyph rows |
| Description box | 24 px tall for one line, 40 px for two; padding about 3 px left and top, 4 px right | window rectangles and pixel runs |
| Delays | list about 0.1 s after the key; description 0.35–0.46 s after the selection changes | window poll every 5 ms; reference only |
| Wheel | 3 items per notch | captures before and after one notch |

## Edge cases

- **No room below**: the list opens above the line (COMPLETION-102).
- **No room on the right for the description**: the box goes to the left of the list (COMPLETION-141).
- **The view scrolls under the open list**: list and description stay, at the word (COMPLETION-141).
- **Caret near the right edge of the editor**: the list extends over the neighbouring tool window (COMPLETION-100).
- **Nothing matches**: COMPLETION-043.
- **Single-character filter**: all items stay, items from namespaces that are not imported by COMPLETION-032.
- **Very long name or secondary text**: cut off only in a list as wide as Rustide's window (COMPLETION-104).
- **Item scrolled out of view by the wheel**: the description stays (COMPLETION-064).
- **Enter on a soft selection**: inserts a line break, commits nothing (COMPLETION-067).
- **Undo after committing a type that needed a `using`**: one Undo removes both (COMPLETION-023).

## Out of scope

- The parameter information box shown after `(`, which [parameter-info.md](parameter-info.md) describes, and quick information
  on hover.
- Snippet expansion and its fields; automatic closing of brackets and quotes; formatting on `;`.
- Gray inline suggestions of whole lines from an AI assistant (an extension that offers them was installed in the
  product observed; none appeared during these observations).
- The look of the options pages. The settings that change triggers, Enter behavior, snippet inclusion and the expander's
  default are in [../options/settings-index.md](../options/settings-index.md).
- Completion in languages other than C#, and in other themes. The list in the Immediate window is that of
  [immediate.md](../debugger/immediate.md), IMMEDIATE-030 to IMMEDIATE-037.
- The look of the description box's links and rich documentation (lists, code blocks, exceptions sections).

## Open questions

1. Which font do the list and the description box use (name and size)? The 9 px capital height suggests the
   environment font at 9 points. Rustide uses its UI font token (AGENTS.md rules 18 and 23).
   **Observed 2026-12-24:** The page for fonts and colors in the options gives the completion list and the editor's
   tooltips (the description box looks like one of them) each a font of its own that a user can change; both stood at
   Segoe UI, size 9. Whether the operator ever changed them is not known. The size is that at 100% editor zoom (answer 2).
   Rustide may use that font only when the system has it (AGENTS.md rule 18). Captures 2026-12-24-00-32-01.png (list) and
   2026-12-24-00-32-13.png (tooltip).
2. Does the list follow the editor zoom, or stay at the UI size when the editor is zoomed? Not tested.
   **Observed 2026-12-24:** It follows the editor zoom, whole: rows, icons, text, border, scroll bar, filter bar and the
   description box all grow and shrink with it. The same list at three zooms: rows 18 px tall and the list 182 px at 90%,
   20 px and 202 px at 100%, 40 px and 404 px at 200%, where the border is 2 px wide; always 8½ rows. At 200% there was no
   room below the line, so the list stood above it, over the text. Captures 2026-12-24-00-19-22.png (90%),
   2026-12-24-00-20-12.png (100%) and 2026-12-24-00-20-05.png (200%).
   *Adds to COMPLETION-102 to COMPLETION-108*, whose sizes hold at 100% editor zoom only: COMPLETION-109.
3. Should Rustide have anything like model-ranked, starred suggestions (COMPLETION-180)? If yes, a capture of starred
   items (for example after `Console.` in an installation where they appear) would show their look.
4. The product's default Enter behavior was "never add a line break" (COMPLETION-067). Should Rustide offer the other
   two behaviors as options later?
5. What exactly decides the list's width (COMPLETION-104): all items, the first items shown, or the visible ones; is
   there a maximum?
   **Observed 2026-12-24:** The rows that have been on the screen decide it, and the list only grows. With a class of
   twenty short members (`A01` to `A20`) and one very long name at the end of the alphabet, the list opened 88 px wide;
   when the long name's row came half into view by Down, the list was 529 px wide; back at the first rows it stayed at
   529 px. In the same way a list that had grown for items with a namespace kept its width when Backspace took these rows
   away. No maximum was met: a name of 210 letters made the list 1,433 px wide, over the tool window beside the editor and
   with the name shown whole. The lower limit is the filter bar. Whether the width stops at the edge of the screen was
   not tried. Captures 2026-12-24-00-20-30.png (opened), 2026-12-24-00-20-37.png (after Down),
   2026-12-24-00-20-43.png (back at the top) and 2026-12-24-00-21-07.png (the longest name). Now in COMPLETION-104.
6. Is 8½ rows the intended maximum height, or did it depend on the screen or the window size? A capture with the
   caret near the top of a tall editor would confirm.
   **Observed 2026-12-24:** 8½ rows is the maximum of its own. With the caret's line at y 344 of a window 1,040 px tall,
   and so more than 600 px of free editor below it, the list still showed 8½ rows, at 90%, 100% and 200% zoom. Capture
   2026-12-24-00-19-22.png.
7. Where does the enum members button go in the filter bar order when other kinds are present (for example after
   `= ` in an enum assignment)?
   **Observed 2026-12-24:** Directly after the enums and before the delegates. The whole bar after `season = ` was:
   expander, namespaces, classes, structures, interfaces, enums, enum members, delegates, methods, locals and parameters,
   keywords, snippets, and at the right end one more button that COMPLETION-160 does not list: it shows only the items
   whose type fits what the place expects, its key is Alt+J, and its icon is two overlapping light gray boxes with a small
   blue arrow pointing into each. The same button was there after `plot.` on an empty statement. Capture
   2026-12-24-00-22-19.png (pointer on that button, with its tooltip).
   In that list the qualified enum members stood in the order of their declaration (`Season.Spring`, `Season.Summer`,
   `Season.Autumn`, `Season.Winter`), not in the alphabetical order that COMPLETION-030 gives and that COMPLETION-026 saw
   after `EnumName.`.
   *Differs from COMPLETION-160*, which has no such last button, and *from COMPLETION-030* for the enum members. Now in
   COMPLETION-030, COMPLETION-160 and COMPLETION-166.
8. What is the description box's maximum width, and how does it wrap a long summary?
   **Observed 2026-12-24:** There is no fixed maximum: the box may take the room between the list and the edge of the
   screen, and only then the text wraps, between words. A summary of about 640 letters gave a box 1,548 px wide (from
   the list at x 359 to x 1906 of a screen of 1920) with the signature in one line and the summary in three. A signature
   of 1,200 px was one line. With the list further right (x 1386) the box went to its left side and took the room there,
   from x 25 to the list, wrapped into three lines too. So a box that fits on neither
   side seems to take the side with more room (inferred; it fits a third case too: beside a list from x 243 to x 1675 the
   box stayed on the right, 245 px of room against 243, 235 px wide, its second line wrapped).
   Captures 2026-12-24-00-21-14.png, 2026-12-24-00-21-23.png, 2026-12-24-00-22-38.png and 2026-12-24-00-21-07.png.
   Now in COMPLETION-141 and COMPLETION-142.
9. Which other punctuation keys commit (for example `)`, `]`, `:`, `<`, `?`, `!`, `-`, `*`)? Only `.`, `(`, `[`, `;`,
   `,`, `+`, `=` and space were tried.
   **Observed 2026-12-24:** Every one that was tried: with `plo` typed and `plot` fully selected, each of `)` `]` `:` `<`
   `>` `?` `!` `-` `*` `/` `%` `&` `|` `^` `~` `@` `#` `\` `"` `'` `}` `{` committed the item and was then typed after it
   (`plot)`, `plot]`, ...); `"`, `'` and `{` also got their closing partner. Each was tried on an empty line of a method
   that was otherwise complete. On lines that followed unfinished ones (`plo]`, `plo:` left standing above) many of the same
   keys committed nothing; the list was not looked at there, so why is not known. Capture 2026-12-24-00-25-06.png (`)`),
   the others follow it.
   This confirms what COMPLETION-066 inferred, which now lists them.
10. Is the missing description for the first item near the screen edge (Edge cases) a rule or a timing accident?
    **Observed 2026-12-24:** It is no rule about the first item. With the list at x 1386 and at x 1436 the description of
    the first, softly selected item appeared as usual, at the left of the list, without any key. It was missing in one
    other case: letters typed at the right edge of the editor made the text scroll sideways, the list moved with it, and
    2 s later the selected item still had no description. So the box is probably lost when the view scrolls under an open
    list (inferred from one case). Captures 2026-12-24-00-22-38.png, 2026-12-24-00-22-56.png (both with the box) and
    2026-12-24-00-23-03.png (without). Rustide keeps the box (COMPLETION-141).
11. Do the items from namespaces that are not imported ever appear with a one-letter filter, for example after waiting
    longer (COMPLETION-023)?
    **Observed 2026-12-24:** Not by waiting: `p` alone showed none of them after 9 s, and the expander stayed off. But they
    can be there with one letter:
    - after typing `pl` and deleting the `l`, the expander stayed on;
    - pressing Alt+A with only `p` typed turned the expander on, and further down the list, behind all the matching items
      of imported namespaces, came the types of other namespaces that begin with P (`Partitioner<>`, `Path`,
      `PbeParameters`, each with its namespace).
    Captures 2026-12-24-00-19-17.png (after waiting), 2026-12-24-00-19-29.png (after Backspace), 2026-12-24-00-19-47.png and
    2026-12-24-00-19-57.png (after Alt+A, at the top and scrolled down).
    *Differs from COMPLETION-023*, by which they appear only with two or more letters: that holds for lists that were just
    opened by typing. Now in COMPLETION-023, COMPLETION-032 and COMPLETION-162.
12. With several filter buttons on, is the dimmed look of the others the same as for kinds with no matching items
    (both measured about #4E4E4E), and what does a pressed (mouse down) button look like?
    **Observed 2026-12-24:** The look is the same: with the class and method filters on, the glyphs of all other kind
    buttons were as dim as those of kinds without a match, and only the two buttons that are on have the fill; the expander
    is not dimmed. A button held down with the mouse looks exactly like one under the pointer: the fill #3D3D3D, 24 px
    square, nothing else; the filter acts when the button is let go. Captures 2026-12-24-00-21-55.png (two filters on),
    2026-12-24-00-22-21.png (held down) and 2026-12-24-00-22-27.png (let go). Now in COMPLETION-161 and COMPLETION-163.
13. Should Rustide implement "press Tab twice to insert the snippet" for items named like a snippet (COMPLETION-146)?
