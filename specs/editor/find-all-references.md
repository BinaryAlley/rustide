# Find All References

Observed in: Visual Studio 2022 (version not recorded), Windows 10, Dark theme, 100% display scale
Observer: agent session, 2026-12-25
Sources: a sample solution of our own with two projects; public documentation of finding references in Visual Studio
(https://learn.microsoft.com/en-us/visualstudio/ide/finding-references). The captures named are kept in
`plan/inspiration/observer-2026-12-25/`

## Summary

Find All References lists every place in the solution that uses the symbol at the caret, with the line of code, and takes
the user from one to the next. It uses the results window that Go To Implementation has (GODEF-004, GODEF-014 to GODEF-021);
this spec says what is different or was left open there.

Each requirement names its source: **observed**, **documented** (public documentation), **inferred** or **decision**.

## Requirements

### Searching

- **FINDREF-001** — **Command** (observed). `edit.find-all-references` "Find All References", Shift+F12 and Ctrl+K, R; the
  context menu shows the second one (EDCTX-001). It is enabled as Go To Definition is (GODEF-001) and acts on the name at the
  caret, whether that is a declaration or a use.
- **FINDREF-002** — **What is found** (observed, except where marked). All uses in source of the symbol, in every project of
  the solution, also in files that are not open and with the text of open files as it is in the editor (the last is
  inferred).
  - The declaration itself is not a result; it is the heading of the results (FINDREF-007).
  - For a type also the uses of its constructors, under a heading of their own. A `new Basket(...)` stands there only, not
    under the type as well.
  - `nameof(...)` counts, comments and strings do not.
  - A line that uses the symbol twice gives two results.
  - Symbols of libraries can be searched too: `List` gives its uses in the solution.
  - For a member that overrides or implements another one also the uses of the members that belong together, each under its
    own heading (inferred).
  - Settled on 2026-12-25 (decision): `new()` without a type is a use of the constructor, marked at `new`; so are `this(...)` and `base(...)`, marked at the keyword. A symbol with several
    declarations has its heading's place at the first by path, then line. A related definition is told only when something uses it. Code made by a generator is searched only when
    it is a file on the disk. A project with several target frameworks has the framework behind its name, such as `Orchard.App (net11.0)`, and each gives its results.
  - At the name of a constructor, declared or in a `new Basket(...)`, the search is for that constructor alone, as one for a method leaves out its overloads; a constructor
    that nobody declared stands for its type. A name in an XML documentation comment such as `<see cref="..."/>` is a use, as in REFHINT-020: its kind is Name for a method and
    empty for anything else (decision, 2026-12-25).
- **FINDREF-003** — **The window** (observed). It opens at once, before anything is found, takes the keyboard focus into its
  list and selects nothing. The first Down selects the first heading. It is named `'Basket' references` on its tab and
  `'Basket' references - Entire solution` in its title bar, after the scope box. It opens where the results window of
  GODEF-004 stands: below the documents, or slid out when it is hidden at the edge. The editor keeps its view and caret.
- **FINDREF-004** — **Results as they are found** (decision; AGENTS.md rules 24 and 46). The list fills while the search runs,
  with the moving line of FINDFILES-031 above the headings, and a result that shows stays in its order; the headings count
  up. In the small sample the list was empty at 0.4 s and complete at 3.4 s, and no sign of progress was seen.
- **FINDREF-005** — **One search at a time** (decision, as GODEF-005). A new search, closing the window or closing the solution
  cancels the one under way, and the language host then stops working on it. Esc in the list cancels a running search
  and otherwise does what it always does. A change of the text does **not** cancel it, unlike GODEF-005: the search goes on
  for the solution as it was at its start, and results are mapped forward (AGENTS.md rule 25).
- **FINDREF-006** — **A second search** (observed) takes the same window: its names and results are replaced, those of Go To
  Implementation included. Only with Keep Results is another window used (FINDREF-018).

### The list

- **FINDREF-007** — **Groups** (observed). By default "Project then Definition":
  1. the project, in bold, with the number of results in it, such as `Orchard.App (4)`; projects by name;
  2. below it, further in, the definition: the icon of its kind, its text in bold with the colors of code, and the number,
     such as `class Basket (4)`, `Basket.Basket(string) (1)`, `string Basket.Label { get; set; } (4)`. The type comes before its
     constructors;
  3. the results, sorted by file name, then line, then column, with the guide of GODEF-017 at their left.

  Each heading can be folded away.
- **FINDREF-008** — **A result's row** (observed). Code is the line of source without the spaces at its beginning, with the
  colors it has in the editor, and with the found name on a blue fill. Of two uses in one line, each row marks its own. A
  selected row keeps the colors, and its mark is not told apart from the fill of the selection.
- **FINDREF-009** — **Columns** (observed), from left to right: Code, File, Line, Col, Project, Path, Containing Member,
  Containing Type, Kind, Repository. The seventh, eighth and tenth are so narrow at first that only dots show, and a tooltip
  gives the heading's name. Rustide shows Code, File, Line, Col, Project, Kind and Path (decision): the containing member and
  type can come with a chooser of columns, Repository is left out. The columns can be sized and moved as GODEF-021 says.
- **FINDREF-010** — **Kind** says how the place uses the symbol (observed for these; the names of the others are documented):

  | Text | When |
  |---|---|
  | Read | the value of a variable, field or property is read; also every call of a method |
  | Write | it is set, also as an `out` argument; a declaration with a value is no result (FINDREF-002; decision, 2026-12-25) |
  | Read, Write | both at once, such as `count++` (inferred) and a `ref` argument (decision, 2026-12-25) |
  | Constructor | the type is created (the column cut the word off in the capture) |
  | Name | inside `nameof` |
  | (empty) | any other use, such as a type of a parameter, field or variable |

  Searching one method does not find the uses of its overloads (observed).
- **FINDREF-011** — **The code around a result** (observed). While the pointer rests on a result's row, a box shows the line
  with up to three lines before and after it, in the editor's font and colors, the found name marked. It stands below the
  pointer, and goes when the pointer leaves the row. For a heading no box shows (inferred). The lines are those of the open
  document, or of the file on the disk when it is not open; when neither can be read no box shows (decision, 2026-12-25).
- **FINDREF-012** — **Nothing found** (observed). For a symbol without uses the list has a heading "Not applicable (1)", below
  it, with an information icon and folded away, "Symbols without references (1)", and in that a row that names the symbol. For a
  caret on no symbol the window opens as well, named "Find References", with a row that says so. Rustide opens the window with
  one line in place of the list, not folded away (decision): "No references to 'Run' were found." or "There is no symbol at the
  caret."; the window's names are then `'Run' references` and "Find References". That second name is also the one until the symbol is known (decision, 2026-12-25).

### Going to a result

- **FINDREF-013** — **Selecting** a result, by a click or with the arrow keys, shows its place in the editor: the file comes to
  the front with the caret directly before the name, its line in the middle (GODEF-019), and the focus stays in the list
  (observed). A file that is not open opens in the preview tab (observed). Until Rustide has that tab, selecting shows
  only places in files that are open already (decision; GODEF, Out of scope). A heading that is selected with the arrow
  keys moves nothing (observed for the project; decision for the definition).
- **FINDREF-014** — **Enter or a double click** on a result does the same and moves the focus into the document, which gets an
  ordinary tab (observed). On a definition's heading they go to the declaration (observed for the double click); on a
  project's heading they fold it (GODEF-004). A click on the arrow of a definition's heading folds that one (observed), and so
  does one on the arrow of a project's heading (decision, 2026-12-25). A definition of a library has no declaration to go to, and
  the status bar says so (decision, 2026-12-25).
- **FINDREF-015** — **F8 and Shift+F8** (observed) go to the next and previous row wherever the focus is, move the selection of
  the list along, and put the focus into the document. They stop at the results and at the headings of definitions, where they
  go to the declaration, and pass over the headings of projects. They belong to the list that was used last: after a click into
  the Error List they go through the errors (observed; FINDFILES-035). At the end they begin again at the other end (decision,
  as FINDFILES-035). A search uses its list, and so does a click into it. Only the keys go to the list that was used last: the
  commands of each list always act on their own (decision, 2026-12-25).
- **FINDREF-016** — **After an edit** the rows keep pointing at their place, as FINDFILES-039; the list is not searched again by
  itself (decision).

### The toolbar

- **FINDREF-017** — **What the controls of GODEF-016 do** (observed, except where marked):

  | Control | What it does |
  |---|---|
  | Scope box | Entire Solution and External Sources, External Sources, Entire solution, Current Project, Current Document, Changed Documents, Open Documents, in this order. It filters what was found at once, without a new search; headings count what is left, and the title bar says the scope, such as `'Basket' references - Current Document (Basket.cs)`. Rustide leaves out the first two, which need a service for public code (decision) |
  | Copy | copies the selected rows (Ctrl+C) in the form of the list view; there only while a row is selected (decision: disabled instead) |
  | Previous Location, Next Location | Shift+F8 and F8 |
  | Clear All Filters | takes back the scope, the filters and the search text (FINDFILES-072) |
  | Group by | Project then Definition, Definition only, Definition then Project, Path then Definition, Definition, Project then Path, Project then Containing Type, Project, Containing Type then Containing Member, No Grouping, Project only |
  | Keep Results | FINDREF-018 |
  | List View | shows the results as plain text, one line each, `<path>(<line>):<code>`, without headings; Group by is disabled then |

  Copy and the two buttons for locations, the scope, Group by with the first three choices, "No Grouping" and "Project only"
  come first; the choices with containing types and paths may stay red (decision; AGENTS.md rule 30).
  - Copy needs a selected result; the headings among the selected rows are left out. The documents of the scopes are followed: a
    scope shows other results when another document becomes active, opens, closes or changes (decision, 2026-12-25).
  - For implementations Group by has "No Grouping" and "Project only", since they have no definitions (decision, 2026-12-25).
- **FINDREF-018** — **Keep Results** (observed). The button stays pressed for this window, and the next search opens another
  window with its own results. The new window opened below the documents, docked, although the first one was hidden at the edge.
  Limits are those of FINDFILES-073 (decision). The commands act on the window that was used last. The state
  `symbol-results.windows` lists the windows, and the command `symbol-results.show-window` shows one of them by its number
  (decision, 2026-12-25).
- **FINDREF-019** — **Search box** (observed). What is typed filters the list while typing, without regard to capitals, by the
  code and the file (seen: "mark" leaves the lines of `Market.cs`, one of which does not have the word in its code); it looks in
  all columns (inferred). Headings without results go, the others count what is left. Esc or the cross in the box empties
  it, and the focus stays in the box.
- **FINDREF-020** — **Context menu of the list** (observed): Show Columns ▸, Grouping ▸, Lock column widths — Copy (Ctrl+C) — Go
  To Previous Location (Shift+F8), Go To Next Location (F8), as FINDFILES-040. Shift+F10 and the menu key open it too
  (CTXMENU-010).
- **FINDREF-021** — **Settings** (decision). Group by is remembered between runs, one for references and one for
  implementations (`references.grouping`, `project-then-definition` by default); the scope begins as "Entire solution" with
  every search. No row of `specs/options/` belongs to this feature. The setting for implementations is
  `implementations.grouping`, `project-only` by default (decision, 2026-12-25).
- **FINDREF-022** — **Automation** (decision; AGENTS.md rules 22, 61 and 62). `edit.find-all-references` takes the optional
  `path` of GODEF-001. The state is `symbol-results.window` (GODEF-014), which gets for this feature: what was searched
  (`references` or `implementations`), whether a search runs, the definitions with their numbers, and for each place its
  definition, its kind, and where in the code the found name begins and ends. It stays a long state read in parts. The commands
  of the toolbar are those of GODEF-016.
  - The names of the new fields (decision, 2026-12-25): `searched`, `isSearching`, `hasMore`, `problem` (the sentence when the search failed or did not finish) and `definitions` with
    `number`, `code`, `codeParts`, `locationCount` and, with a place, `path`, `line` and `column`; a place gets `definition`, `kind`, `codeStart` and `codeEnd`. When there is more, the window says in a line
    below the results that only the first 100,000 are shown.
  - Every group has an `id`, which the arguments of `symbol-results.toggle-group` and `symbol-results.select` take: the name of
    the project, `definition 3`, or `Orchard.App > definition 3` for a definition in a project; its `level` begins at 0. The
    places of references stand in the order in which they were found, whatever the list sorts by, and `isShown` says of each
    whether the scope and the search box leave it in the list (decision, 2026-12-25).
  - **What an agent reads of a search**, also of a person's (decision, 2026-12-25): places outside the folders that it may read are left out, and every number counts only what this agent is told. A definition
    whose file is outside is told without `path`, `line` and `column`, and only when a place of it is told; when it is the one that was searched and nothing of it is told, only the name of the symbol is.
    When the search was asked for in a file of a folder that is closed to agents, that name is withheld too, wherever it stands (MCPOPTIONS-054, GODEF-014).
    When such a search fails, `problem` tells the agent that it failed and that the reason is withheld, and the status bar tells it nothing of it.
- **FINDREF-023** — **Other ways here** (decision). A click on a reference hint opens its own list, grouped by
  file, which can move into one of the windows here (REFHINT-050, REFHINT-052).

### Messages of the language host

All of this is a decision (2026-12-25; AGENTS.md rules 25, 26, 46 and 48). Places in a request are UTF-16 offsets; lines and columns in an answer are counted
from 1, columns in UTF-16 code units, as in GODEF-010. All messages refuse fields that they do not know.


On the wire the names of the two notifications end like those of all others: `referencesFoundNotification` and `referencesTakenNotification`.

- **FINDREF-024** — `findReferencesRequest` has `requestId`, `path`, `version` and `position`, as `symbolLocationRequest` has. The host searches the solution as it is
  when the request comes, with the texts that it was sent, and goes on when a text changes afterwards (FINDREF-005). A cancellation ends the search at once.
- **FINDREF-025** — `referencesFound` is a notification with a batch of what was found: `requestId`, `definitions` and `places`.
  - A definition has `number`, counted from 0 in the order in which they are told, `code` (parts as in GODEF-015), `icon` (the names that the completion list has for kinds
    of symbols), and `path`, `line` and `column` of its declaration, all three `null` for a symbol of a library. It is told before the first of its places, or in the same
    batch, and only once. The symbol at the caret is always told, also when nothing uses it.
  - A place has `definition` (the number), `project` (the name), `path`, `startLine`, `startColumn`, `endLine`, `endColumn`, `kind`, `code`, `codeStart` and
    `codeEnd`. `kind` is `read`, `write`, `readWrite`, `constructor`, `name` or `other` (FINDREF-010; open question 1: `name`). `code` is the line without the
    white space at its beginning, in parts, and `codeStart` and `codeEnd` are where the name stands in it, in UTF-16 code units.
  - A line of more than 1,000 code units is told as the 1,000 around the name. That counts after the white space at its beginning is gone, and never cuts a character in two (decision, 2026-12-25).
- **FINDREF-026** — **Batches.** One holds at most 200 places, and is sent when it is full or 200 ms after its first place. At most 4 may be under way: the frontend says with
  `referencesTaken` (`requestId` and `batchCount`, as `buildOutputTaken` has them) how many it has taken, and until then the host holds back: it describes and sends nothing. The search of Roslyn cannot
  be paused; what it finds meanwhile waits in a compact form, up to the limit of FINDREF-027 (decision, 2026-12-25). No batch
  comes after the response.
- **FINDREF-027** — `findReferencesResponse` has `requestId` and an `outcome`, whose `kind` is `completed` with `symbol` (its short name, empty where no symbol is at the
  position) and `hasMore`, `cancelled`, or `failed` with a `message`. After 100,000 places the host stops and says `hasMore`, which is false when there are exactly that many. A version that the host does not have or a
  document that is not open is `cancelled`; a position outside the text or inside a character is `failed`.
- **FINDREF-028** — **What the frontend refuses.** A place whose definition was not told, one that ends before it starts, a mark outside its code, a number that was told
  already and a place after the limit are left out, and the log says so; the rest is shown. A batch or a response that nobody waits for is ignored. When the host stops
  before the response, what was found stays, and the window says that the search did not finish. A place with a line or column 0, or with a mark that ends before it begins, is left out too; of a definition with only some of `path`, `line` and
  `column` none counts; a batch of more than 200 is taken as any other (decision, 2026-12-25). When places after the limit were left out, there are more than were
  told, whatever `hasMore` says (decision, 2026-12-25).
- **FINDREF-029** — **Mapping.** Each place belongs to the text that its file had when the search began. The frontend maps it forward through the changes since, as for
  other results, and leaves out one whose name was changed (FINDREF-016). For a file that is not open the place is taken as it is. That goes for one that was closed during the search too.
  A place in a text whose changes are not known is left out. Text put directly before or behind a name does not change it (decision, 2026-12-25).

## Measurements

By pixel runs in 2026-12-25-02-41-56.png, from the left edge of the window's content; what is not named is as in GODEF.

| Item | Value |
|---|---|
| Expander and text of a project's heading | 12 px and 22 px |
| Expander, icon and text of a definition's heading | 21 px, 33 px and 51 px |
| Guide of the results | 4 px wide, 60 px from the left edge (GODEF-017: 49 px with one level of headings) |
| Text of the Code heading and of the code | 76 px (66 px there), so each level of headings adds about 10 px |
| Rows | results 19 px apart; the first result 20 px below its heading |
| Fill behind the found name | #0E4583, about 16 px tall |
| Group box | 175 px wide; the scope box 150 px |

Captures: 2026-12-25-02-41-53.png (0.4 s after the command), 2026-12-25-02-41-56.png (a class),
2026-12-25-02-42-22.png (row selected, box with the code around), 2026-12-25-02-42-33.png and 2026-12-25-02-42-36.png (the two
lists of the toolbar), 2026-12-25-02-43-45.png (no symbol), 2026-12-25-02-43-59.png (a property: Read and Write),
2026-12-25-02-44-06.png (a type of a library), 2026-12-25-02-48-37.png (a method), 2026-12-25-02-44-57.png (no references), 2026-12-25-02-45-21.png (search box),
2026-12-25-02-45-38.png (list view), 2026-12-25-02-45-52.png (current document), 2026-12-25-02-46-06.png (context menu).

## Edge cases

- A file that belongs to two projects gives its results under both (inferred).
- Very many results: FINDFILES-041's limit of 100,000 rows holds here too (decision).
- A failed search says so in the status bar and in the window; what was found stays (decision).
- An agent's search lists places only in folders the agent may read (decision; AGENTS.md rule 63).

## Out of scope

- Searching public code outside the solution, the Repository column, and filters in the headings of the columns.
- View Call Hierarchy and Track Value Source.

## Open questions

1. What does Kind say for a method that is named without being called? Not observed. Default: Name.
2. Does F8 begin again after the last result? Not observed for this window. Default: yes, as in the results of Find in Files.
3. How does the product show progress in a large solution? The sample was too small. Default: FINDREF-004.
