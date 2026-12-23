# Go To Definition, Go To Base and Go To Implementation

Observed in: Visual Studio 2022, Windows
Observer: the operator's captures of 2026-12-21 and 2026-12-22, read by an agent session
Sources: one capture of the text editor's context menu and two of the window with the results of Go To Implementation (2026-12-22-08-54-00.png and 2026-12-22-12-13-00.png; not kept in the repository); public documentation of code navigation and of finding references in Visual Studio, with its published screenshot of the references window

## Summary

Go To Definition, Go To Base and Go To Implementation ask the language service of the active document where a symbol is declared, what it is based on, or what implements or overrides it, and take the caret there. They are reached from the keyboard, from the text editor's context menu, and from the Edit menu for Go To Base.

Each requirement names its source: **observed**, **documented**, or **decision**.

## Requirements

- **GODEF-001** — **Commands** (observed in the menu; decision for availability and arguments). The commands are `edit.go-to-definition` "Go To Definition", F12; `edit.go-to-base` "Go To Base", Alt+Home; and `edit.go-to-implementation` "Go To Implementation", Ctrl+F12. Each is registered as available with a handler, acts in the text editor's key context, and takes the optional argument `path`, naming an open document to act on, as other editor commands do (MENUBAR-030). Without it, the command acts on the active document. It is enabled while the active document is one the text editor shows and its text has loaded. It fails with a message and moves nothing when the document is still loading or no language service serves its file. Agents can run them, and they need no permission (ADR 0006). Go To Base is row 3 of the Edit menu (MENUBAR-028), and the three commands are rows of the editor's context menu (EDCTX-001).
- **GODEF-002** — **Go To Definition** (observed; decision for choosing a place). The command asks the language service for the declarations in source of the symbol at the caret, including the declarations of a type that has several, such as the parts of a partial type. With a place, the command opens its file when it is not open, brings it to the front, and selects the name the place spans, putting the caret at its start. A file that is already open is activated without opening a second copy. A place in the same document only selects the name. The move is recorded in the navigation history as a jump (NAVHIST).
- **GODEF-003** — **Go To Base** (documented; decision for the order). The command asks for the base symbol of the symbol at the caret. For a type, these are its base class in source when it has one (not `object` or an unresolved type) followed by its base interfaces; for an interface, its base interfaces. For a member, these are the member it overrides, otherwise the interface members it implements explicitly, otherwise the interface members it implements implicitly. The places of the first symbol in this order are gone to, as in GODEF-002.
- **GODEF-004** — **Go To Implementation** (documented; observed for the window's names; decision for the search and the results window; operator, 2026-12-22). The command asks for what implements, overrides or derives from the symbol at the caret: for an interface, the types that implement it; for a class or struct, the classes that derive from it at any depth; for a member of an interface, the members that implement it; and for another member, the members that override it. When the answer has places, they are shown in the symbol results tool window, which opens below the documents so that its tab stands among the bottom windows; if it was auto-hidden, it slides out. The window is named after what it shows (observed): its tab, in a tab strip and on the edge of the main window while it is auto-hidden, reads `'<symbol>' implementations`, where `symbol` is the short name of the symbol at the caret, and its title bar adds the scope and reads `'<symbol>' implementations - Entire solution` (DOCK-047). Both change with every new answer that has places. Until its first results the window is closed and has the name it is registered with, "Find Symbol Results", on its tab and in its title bar. Its content is a toolbar (GODEF-016) over a list with the columns Code, File, Line, Col, Project and Path, in that order, which looks as GODEF-017 and GODEF-018 say. The rows are grouped under one heading per project that a place is in, in the order of the projects' names ignoring case, each heading giving the project's name and the number of places in it, in bold; places in no project follow under a heading "Miscellaneous Files". A single click on a project heading selects it; double-clicking it or pressing Enter on it collapses or expands its rows. A single click on a place selects it; double-clicking it or pressing Enter on it opens its file at the place as GODEF-002 says, recording the jump. The window docks, floats, auto-hides, closes and resets like any other tool window. Go To Definition and Go To Base do not open the window; they go to their place directly (GODEF-002, GODEF-003). *Revised 2026-12-22 (operator): the tab was titled "Find Symbol Results" before, and the toolbar is now GODEF-016.*
- **GODEF-005** — **One request at a time, for the current text** (decision). A request carries the snapshot version of the text and the caret's position at the moment the command runs. A request whose answer is no longer needed is cancelled, so that the language service stops searching (AGENTS.md rule 26). At most one request of these three commands is under way in the whole window: starting another one, in the same document or in any other, cancels the one under way, and an answer that still comes to the cancelled one moves nothing. Changing the text of the document that asked cancels its request, and closing that document cancels it. Peek Definition asks with a request of its own, which PEEK-003 describes: in the editor that asked, Go To Definition, Go To Base or Go To Implementation cancels it, and Peek Definition cancels a request of these commands that the same editor made. An answer that still comes for a version that is no longer the document's is dropped silently. A `Cancelled` answer changes nothing. A failed answer moves nothing and the status bar says, in our words, "<command> failed: <why>"; for example "Go To Definition failed: ...". When the answer holds no place, nothing moves, the Find Symbol Results window stays as it was, and the status bar says "No definition found in source.", "No base symbol found in source." or "No implementation found in source." for the three commands. A failure to start, such as a file with no language service, is reported as the command's failure. *Revised 2026-12-23 (sweep of the feature): a change of the text cancels the request; before, only its answer was dropped when it came.* *Revised 2026-12-23 (decision after the second sweep): one request in the whole window; before, each document kept a request of its own, so that one started in another document stayed under way and its late answer took the active document away.*
- **GODEF-006** — **Language service extension point** (decision). A language service finds the places through `LanguageDocument::find_symbol_locations`, given the snapshot, the caret's byte offset and a `SymbolRelation` (`Definition`, `Base` or `Implementation`), and returns a future that resolves to `SymbolLocations`, or to a language service error. `SymbolLocations` holds `symbol`, the short name of the symbol at the position (empty when there is none), and `locations`, the list of `SymbolLocation`. Each `SymbolLocation` holds the file's path, the line and UTF-16 column where the name starts and ends, counted from 1, and `code`, the declaration's label shown in the results list (GODEF-011). A service that does not implement it returns no places and an empty symbol. The request is cancelled when its future is dropped. The error `Outdated` is ignored and `Failed` is reported as GODEF-005 says.
- **GODEF-007** — **Go to the definition with a modifier key and a click** (observed on the options page; decision for the settings and click behavior). Holding the chosen modifier key while clicking a name in the text goes to its definition, as GO TO DEFINITION does for the clicked position, instead of only placing the caret. The click places the caret at the clicked position, as every click does, and then runs `edit.go-to-definition` there for the user, as the command's key and its menu row do (AGENTS.md rule 22); while the setting of PEEK-014 is on, it runs `edit.peek-definition` in its place. The behavior has two settings: `editor.enable-go-to-definition-on-click`, an on/off setting that is on by default and shown on the options page Text Editor > General (OPTEDITOR-001) as the check box "Enable mouse click to perform Go to Definition", and `editor.go-to-definition-click-modifier`, a choice of `alt`, `ctrl` and `ctrl-alt`, `ctrl` by default. The click goes to the definition only when the first setting is on, the second setting's exact modifier key is held, without Shift or the platform or function modifier, and the document has a language service. Otherwise the click does what a click always does. Both settings are registered with the settings registry and listed in the `options.settings` state with their values, defaults and allowed values; the feature follows a change at once. The modifier choice is not shown in the options window yet because the window has no choice-from-a-list control (OPTIONS-041, stage 2); it is listed in OPTIONS-079. The captured "Open definition in peek view" check box is the setting `editor.open-definition-in-peek-view`: while it is on, the click peeks at the definition instead of going there (PEEK-014). *Revised 2026-12-23 (second sweep of the feature): the click runs the registered command at the caret that it has placed; before, it asked the language service itself, as nobody's command, and left the caret where it was.*
- **GODEF-010** — **Host protocol** (decision; protocol version 13, operator 2026-12-22). The frontend sends a `symbolLocationRequest` message with `requestId`, `path`, `version` (the document text's version), `position` (a UTF-16 code unit offset in the text) and `relation` (`definition`, `base` or `implementation`). The host answers with one `symbolLocationResponse` for the same `requestId` whose outcome is `completed` with `symbol` and `locations`, `cancelled`, or `failed` with a `message`. `symbol` is a string, empty when no symbol is at the position; each location has `path`, `startLine`, `startColumn`, `endLine`, `endColumn` and `code`, lines and columns counted from 1 and columns in UTF-16 code units. Fields appear in that order: `{"requestId":9,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[{"path":"C:/Sample/Shelf.cs","startLine":3,"startColumn":14,"endLine":3,"endColumn":19,"code":"class Shelf"}]}}`. Messages are camelCase and reject fields they do not know. Requests are cancellable: dropping a request sends a cancellation notification for its id. The C# service maps `completed` to `symbol` and the places, `cancelled` to `Outdated`, `failed` to `Failed`, and a stopped host or a response of another kind to `Unavailable`. *Revised by GODEF-015:* from protocol version 14 on, `code` is a list of parts.
- **GODEF-015** — **Colored code labels; protocol version 14** (operator, 2026-12-22; capture 2026-12-22-08-54-00.png: the Code column writes `class` in the keyword color and the type's name in the color of class names). In a `symbolLocationResponse`, each location's `code` is no longer a string but a list of parts, in reading order. A part is an object with exactly the fields `text` and `classification`, in that order, as the parts of a completion description are: `text` is the part's text; `classification` is one of the shared classification names (ADR 0003), or `null` for text without a color of its own, such as spaces and punctuation. The label that a person reads is the texts of the parts joined, without anything between them; it is what GODEF-011 describes as the label. A location with an empty list has an empty label. Example: `{"requestId":9,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[{"path":"C:/Sample/Shelf.cs","startLine":3,"startColumn":14,"endLine":3,"endColumn":19,"code":[{"text":"class","classification":"keyword"},{"text":" ","classification":null},{"text":"Shelf","classification":"type.class"}]}]}}`. A `code` that is a string, a part with a field left out or a field that is not known, and a `text` or `classification` of another kind are refused, as any message of a wrong shape is. The protocol version is 14; a host and a frontend of different versions refuse each other as before. The C# host builds the parts from Roslyn's public display parts of the declaration's label and maps their kinds to the shared classification names with the mapping that completion descriptions use (COMPLETION, `CompletionEntries`); a kind without a shared name gives `null`. In `rustide-language`, `SymbolLocation::code` holds the parts as `DescriptionPart`s, and the C# service drops a classification name that it does not know to `None` instead of failing.
- **GODEF-011** — **C# language host** (documented, from Roslyn's public APIs; decision for the rules). The host finds the symbol at the position with Roslyn's symbol finder; where there is no symbol, or it is a keyword, comment, string, number or white space, the answer is completed with an empty `symbol` and no places, and a request for a position outside the document's text fails. For a definition, it returns the symbol's declarations in source, and for a symbol from metadata it looks for its source definition, returning none when there is no source definition. For a base, it applies the order of GODEF-003 and keeps the symbol order, sorting only the places within each symbol. For an implementation, it uses Roslyn's searches for interface implementations, derived classes (through all levels), interface members and overrides; in a loose file it searches only that document's project. It keeps only places in source files with a non-empty span, converts each line and UTF-16 column to count from 1, sorts the places by path, line and column except where GODEF-003 keeps the symbol order, and removes duplicates. `symbol` is the symbol's name without its namespace or parameters: for a type its name, for a constructor its type's name, for an indexer `this`, and otherwise the symbol's `Name`. Each place's `code` is the label the results list shows: for a type, its kind keyword (`class`, `struct`, `interface`, `enum`, `delegate`, `record` or `record struct`) and its minimally qualified display with type parameters, such as `class EntityId<TId>`; for a member, its minimally qualified display, with parameters for methods and constructors. A document changes with its current text, including an unsaved loose file and definitions in another project of the solution.
- **GODEF-014** — **The results window's commands and state** (decision; AGENTS.md rules 22, 61 and 62). The command `symbol-results.open` takes the optional argument `row`, the 0-based position of a place among the `locations` that the state lists, and opens it as GODEF-002 says; without it, it opens the selected place; it fails with a message when there is no such place or none is selected. The command `symbol-results.toggle-group` takes the argument `project`, the name of a group as the state lists it, and collapses or expands its rows; it fails when there is no such group. The command `symbol-results.select` takes either `row` (a place's position among `locations`) or `group` (a group's project name) and the optional argument `selection` (`only`, `toggle` or `range`; `only` when left out), and selects that row; when the group of the place is collapsed, the command expands that group first, so that the place it selects is on the screen; it fails when neither or both are given, when there is no such place or group, or when `selection` is unknown. They run headless and through MCP. `symbol-results.window` is registered state: `title` (the title bar's text), `tabTitle` (the text of the tab and of the name on the main window's edge), `symbol`, `isShown`, `groups` (each `project`, `count` and `isCollapsed`), `locations` (all places in order, each `code`, `codeParts`, `file`, `line`, `column`, `project` and `path`), `columns` as the list's state, `rows` as the rows on the screen, `toolbar` as its toolbar state, and `selectedRow` (the selected place's position among `locations`, or null). `code` is the label as a person reads it, the texts of the parts joined; `codeParts` lists the parts that the Code column colors (GODEF-018), each with `text` and `classification`, the shared classification name or null. `title` and `tabTitle` are read from what the docking service draws, so until the first results both are the name the window is registered with, "Find Symbol Results". The toolbar placeholder commands are those of GODEF-016. At least one behavior test reads the state and runs the commands through MCP (AGENTS.md rule 62). *Revised 2026-12-23 (decision of the coordinator after the sweep of the feature): `symbol-results.select` expands the collapsed group of the place that it selects; before, the command completed and selected nothing.*
- **GODEF-016** — **The results window's toolbar** (observed for the controls, their order and their places, capture 2026-12-22-08-54-00.png; documented for what the buttons without a text are called; decision for the commands). The toolbar is the toolbar band that other tool windows have, with these controls from left to right; "|" marks a separator behind the control:

  | Control | Looks | Command |
  |---|---|---|
  | Scope box \| | a drop-down box 150 px wide that reads "Entire solution" | `symbol-results.scope` |
  | Copy \| | button, two pages | `symbol-results.copy` |
  | Previous Location | button, a list with an arrow to the left | `symbol-results.previous-location` |
  | Next Location \| | button, a list with an arrow to the right | `symbol-results.next-location` |
  | Clear All Filters \| | button, a filter list; drawn pressed, with the border of a checked button | `symbol-results.clear-all-filters` |
  | Group by \| | the label "Group by:" and a drop-down box 175 px wide that reads "Project only" | `symbol-results.group-by` |
  | Keep Results | button, a padlock and its name | `symbol-results.keep-results` |
  | List View | button, a list and its name | `symbol-results.list-view` |

  At the right end of the toolbar is a search box, 196 px wide where there is room (THEMEDARK-339), with the text "Search Find All References" while it is empty and a magnifier at its end, which is the shared search box of the toolbars (`symbol-results.search`). The icons are the ones the results of Find in Files show for the same controls (FINDFILES-032). None of these controls does anything yet: each is a placeholder command, drawn in the theme's not-implemented red (AGENTS.md rule 30) and listed in the state's `toolbar` as not implemented, until its own stage. The capture shows Copy, Previous Location, Next Location and Clear All Filters only as icons; the public documentation of finding references names the Copy button, the buttons that go to the previous and to the next location, and the Clear All Filters button, which its published screenshot of the references window shows pressed too. Why it is pressed while no filter is set is not known.
- **GODEF-017** — **The list's look** (observed, capture 2026-12-22-08-54-00.png; decision where said). The list is the shared list control (FINDFILES-033) with rows 19 px tall, and it shows its rows in groups. At its left is a strip 62 px wide for the marks of the groups, without a heading. The Code heading starts behind that strip, after a line like the one that ends every heading, so that the text of the heading and the code of every place start at the same distance, 66 px from the list's left edge. A group's row shows an expander, the triangle that the Solution Explorer's tree shows, whose shape starts 12 px from the left edge: it points down and to the right while the group is expanded and to the right while it is collapsed. Directly behind it, 22 px from the left edge, stand the project's name and the number of its places in round brackets, as `Sample (2)`, in bold in the list's text color; the row's other columns are empty. The row of a place shows a guide at its left: a bar 4 px wide that starts 49 px from the left edge, in the guide's color (THEMEDARK-337), as tall as the row, so that the guides of the rows of one group join into one line from the first place to the last. The texts of the columns File, Line, Col, Project and Path have the list's text color. These columns are 150, 35, 35, 150 and 200 px wide, and Code has the rest (observed for Line, Col and Project, which the capture and the published screenshot of the references window show alike, and for File in that screenshot; decision for Path, as in the results of Find in Files: in the capture File is 270 px and Path 104 px wide, which may be how the operator sized them). A click on the expander does what a click anywhere else on the group's row does (GODEF-004); whether the product toggles the group there is not observed (decision until it is).
- **GODEF-018** — **Colored code** (observed for `class` and the names of classes; decision for the rest). The Code column draws each part of a place's code (GODEF-015) in the color that the theme gives its classification in the editor (the classification styles of the theme, THEMEDARK-066 to THEMEDARK-091): `class` in the color of keywords and the type's name in the color of class names. A part without a classification, and one whose classification the theme does not name, has the list's text color. Only the color is taken from the style. The row that is selected draws its whole code in the list's text color, so that it stays readable on the fill of the selection (decision; a selected row is not in the capture, and the color of keywords has a contrast of about 3.7 to 1 on that fill, where the list's text color has more than 10 to 1). The code is cut off with an ellipsis where the column ends, and its tooltip and the state's `code` are the joined text (GODEF-014). The coloring is part of the shared list control, which every list can use for a cell (THEMEDARK-338).
- **GODEF-012** — **Host robustness and cancellation** (decision). A request names an open document by path and a version of its text: when the host does not have that document open at that version, it answers `cancelled`. A cancelled request answers `cancelled`; an exception while finding places answers `failed` with the message, never a crash. A request whose relation is unknown is rejected as an invalid message, as are messages with unknown fields or missing fields. The host yields to other lighter work while a search is running, so a search never blocks a request that only reads or edits the document (AGENTS.md rule 24).
- **GODEF-013** — **Positions across the boundary** (decision). The frontend converts the caret's byte offset in the snapshot to UTF-16 code units before sending the request, with the document's version and the relation. The host works in UTF-16 units and returns 1-based lines and UTF-16 columns. The frontend turns the returned start and end into the document well's 1-based places and selects the name there, also when non-ASCII characters stand before it on the line.

## Measurements

The menu rows use the context menu control (CTXMENU) and the editor's theme tokens. The context menu capture that shows the commands is measured in [editor-context-menu.md](editor-context-menu.md).

The results window was measured in the capture 2026-12-22-08-54-00.png, at 100% scaling, by pixel runs along rows and columns. Distances are from the left edge of the window's content, which is the list's left edge.

| Item | Value |
|---|---|
| Title bar text | `'ValueObject' implementations - Entire solution` |
| Tab text, in the tab strip below the window | `'ValueObject' implementations` |
| Scope box | 150 px wide, 20 px tall, 7 px from the left edge |
| Checked button (Clear All Filters) | 22 px square, a border of 1 px in the accent color #7160E8, fill #2E2E2E |
| Group box | 175 px wide |
| Search box | 196 px wide, 21 px tall, its right end 2 px before the right edge |
| Headings | 20 px tall with the line below them, 6 px below the toolbar's controls; the lines between them are #3D3D3D |
| Line before the Code heading | 62 px from the left edge |
| Text of the Code heading, and code of a place | 66 px from the left edge |
| Expander of a group | 5 px wide and 6 px tall, 12 px from the left edge, #D6D6D6 |
| Text of a group | 22 px from the left edge, bold, #FAFAFA |
| Guide of the places | 4 px wide, 49 px from the left edge, #666666, from the top of the first place's row to the bottom of the last one's |
| Rows | 19 px apart; the first place of a group stands 20 px below the group's row |
| Keyword in the Code column | #569CD6, as in the editor (THEMEDARK-066 to THEMEDARK-091) |
| File, Line, Col, Project and Path columns | 270, 35, 35, 150 and 104 px wide in a window 1,881 px wide; Code has the rest |

## Edge cases

- No symbol at the caret, a symbol with no place in source, or a symbol whose only base or implementation is in metadata: completed with no places; the status bar says so as in GODEF-005.
- Several declarations of one symbol (for example partial types): for Go To Definition, all are returned in order and the first is gone to; the order of the rest is path, line and column.
- A base type with several base interfaces: the base class comes before its interfaces, and interfaces keep their declaration order.
- A class that implements an interface member implicitly through an inherited member: the interface member is found through Roslyn's implementation lookup.
- A loose file that is not part of a solution: only its own project is searched for implementations; definitions and bases still resolve in its current text.
- Text changed, request replaced, or document closed while a search runs: the request is cancelled; an answer that still comes is dropped, and it moves nothing. A request is replaced by the next one of the three commands, whichever document that one is run in (GODEF-005).
- An AI agent ran the command and its connection ended before the language service answered: the answer is dropped. Nothing opens, nothing moves, the results window stays as it was and the status bar says nothing of it, also when the place lies in the folder of the open solution, which every agent may use (MCPOPTIONS-059): the window is the person's, and nobody is left to go anywhere.
- A missing or crashed host: no places, reported as GODEF-005 says, never a blocked UI thread.
- A code without parts, or parts with empty texts: the Code column is empty for that place, and the other columns show as usual.
- A code with line breaks, or one far longer than a row: it is shown in one line, cut off as every text of a list is (FINDFILES-033), and its parts keep their colors up to the cut.
- A symbol whose name holds a quote or is very long: the tab and the title bar show it as it is; the tab strip cuts off what does not fit, as for every tab (DOCK).

## Out of scope

- Peek Definition, which has a spec of its own ([peek-definition.md](peek-definition.md)).
- Find All References, View Call Hierarchy and Track Value Source: they are rows of the context menu and do nothing yet (EDCTX-004).
- What the controls of the results window's toolbar do (GODEF-016): the scope, copying, going to the previous and the next place, filters, other groupings, keeping results, the list view and searching.
- Hiding, moving, sorting and resizing the columns of the results, and the column chooser at the right end of the headings in the capture.
- The places and sizes that the shared toolbar band and the shared list control give every window: the band's first control stands 3 px from the left edge and its last one 3 px before the right edge, its boxes are 22 px tall, and all rows of a list are equally tall. The capture has 7 px, 2 px, boxes 20 px tall, and a group's row that is 1 px taller than a place's row (Measurements). In the capture the search box also has a drop-down arrow behind its magnifier, which the shared search box does not draw.
- Navigation to Source Link or decompiled sources; the options for them remain "not decided" in [../options/pages/text-editor.md](../options/pages/text-editor.md).
- The inline information box and the inheritance margin, which have specs of their own.

## Open questions

All answers below were observed in Visual Studio 2022 on Windows, in a maximized window of 1920 × 1040 px at 100%
display scale, with a sample solution of our own. The editor stood at a zoom of 90%, which is the operator's own value
and was left as it was; its text area ran from y 115 to y 966 of the captures, so its middle is y 540, and a row of
text was 15 px tall. Reference hints were shown above every type and member, in rows of their own, 12 px tall. The
captures named are kept in `plan/inspiration/observer-2026-12-23/`.

1. After Go To Definition (F12), where is the caret, and is the name selected?
   **Observed 2026-12-23:** The caret stands directly before the first character of the name in the declaration, and
   nothing is selected. Seen for a method in the same file (the position box said Ln: 199, Ch: 17, where the name
   begins), for a local variable (Ln: 11, Ch: 13), and for a method in another file (Ln: 120, Ch: 16). That nothing is
   selected was checked by pressing the Right key afterwards: the caret went one character on (Ch: 18), not to the end
   of the name, and Shift+Right then selected single characters in the selection color. What looks like a selection in
   the captures is the mark that every name under the caret gets: the declaration's name has a green fill (#406F11
   under the 90% text), the uses a dark blue one with a border. Captures 2026-12-23-17-15-55.png (after F12),
   2026-12-23-17-16-28.png (after Right), 2026-12-23-17-16-30.png (after Shift+Right three times).
   *Differs from GODEF-002*, which selects the name and puts the caret at its start: the product only places the caret
   there.
2. After Go To Definition, where does the line of the definition stand in the editor?
   **Observed 2026-12-23:** In the middle, whenever the file is one that was open already, whether it is the file the
   command was run in or another one.
   - Same file, definition far below (line 11 to line 199) and far above the caret: the row of the definition stood at
     y 533 to 547, its middle on the middle of the text area to the pixel. Capture 2026-12-23-17-15-55.png.
   - Same file, definition already on the screen, 3 or 4 lines from the use: the view scrolled all the same, by 58 px
     and by 119 px, until the definition's row stood in the middle. It does not stay where it was. Captures
     2026-12-23-17-22-59.png (before) and 2026-12-23-17-23-03.png (after); 2026-12-23-17-24-24.png and
     2026-12-23-17-24-27.png for a local variable.
   - Near the start of the file, where the line cannot reach the middle, the view stays at the start of the file: from
     line 17 to line 11 nothing moved. From line 17, and from line 291, to line 20 the view ended 12 px below the start
     of the file (line 1 cut off at the top), which is the height of the row of reference hints that line 20 has above
     it; with the hints off this is probably no movement at all (inferred).
   - Another file that was open already, scrolled to its start or with the definition on its screen but not in the
     middle: its tab comes to the front and the definition's row stands in the middle, y 533 to 547. Capture
     2026-12-23-17-20-41.png.
   - Another file that the command has to open: the row stood lower, at y 849 to 863, 316 px below the middle, in two
     tries out of two, and already 0.5 s after the command. Above it on the screen were 26 members with a row of
     reference hints each (26 × 12 px = 312 px), so the line was probably put in the middle before the rows of hints
     took their room, and the first row on the screen was held in place when they came (inferred; with the hints
     switched off the line would then stand in the middle). Capture 2026-12-23-17-20-05.png.
   The spec has no requirement about this; GODEF-002 only says that the file is brought to the front.
3. In which tab does Go To Definition open a file that is not open?
   **Observed 2026-12-23:** In the preview tab, the one at the right end of the row of document tabs, which the next
   file opened this way takes over. The file the command was run in keeps its own tab at the left. A file that is
   open already is only brought to the front, in the tab it has. Captures 2026-12-23-17-20-05.png and
   2026-12-23-17-20-41.png. GODEF-002 does not say which kind of tab; the preview tab is in
   [../shell/document-well.md](../shell/document-well.md).
4. What does a click with Ctrl held do, compared with F12 (GODEF-007)?
   **Observed 2026-12-23:** The same in every respect that was looked at. A click with Ctrl on a use of a method of the
   same file, 3 lines above its declaration, put the caret before the declaration's name (Ln: 303, Ch: 17), selected
   nothing (the Right key went to Ch: 18) and scrolled the declaration's row into the middle (y 533 to 547). A click
   with Ctrl on a use of a method of another file that was not open opened it in the preview tab, the caret before the
   name (Ln: 120, Ch: 16), nothing selected (the Right key went to Ch: 17), the row at y 849 to 863 as in answer 2.
   Captures 2026-12-23-17-24-54.png, 2026-12-23-17-25-40.png and 2026-12-23-17-25-42.png (after Right).
5. Go To Implementation (Ctrl+F12) on a member of an interface that exactly one class implements: what opens?
   **Observed 2026-12-23:** No list. The editor goes straight to the implementing member, as Go To Definition would:
   the file opened in the preview tab, the caret stood before the member's name (Ln: 70, Ch: 17), nothing was selected
   (the Right key went to Ch: 18), and the keyboard focus was in the editor. The windows hidden at the bottom edge
   stayed hidden, and no tab was added to that edge. Capture 2026-12-23-17-26-51.png.
   *Differs from GODEF-004*, which shows the places in the results window whenever the answer has places, also when it
   has one.
6. Go To Implementation on a member that several classes implement: what opens, and where is the keyboard focus?
   **Observed 2026-12-23:** The results window opens, and **the keyboard focus is in its list**, not in the editor.
   - In the operator's layout the windows at the bottom are not pinned, so the window slid into view from the bottom
     edge and a tab `'Fasten' implementations` was added at the left end of the tabs on that edge; its title bar read
     `'Fasten' implementations - Entire solution`. It had the line in the accent color along its upper edge that marks
     the tool window with the focus, and the document's tab no longer showed its pin and close marks, which it
     shows while the document has the focus.
   - No row was selected at first. The first press of Down selected the heading of the group (`Harbor.Core (3)`), the
     second the first place, the third the second place; the caret in the editor did not move by these keys, so they
     went to the list.
   - The three places stood under one heading in the order of their files' names (Buoy.cs, Pier.cs, Quay.cs), each
     with Line and Col of the member's name (90 and 17, 60 and 17, 40 and 17).
   - The editor behind the list kept showing the file and the line the command was run on until a row was selected.
   Captures 2026-12-23-17-27-46.png (just opened), 2026-12-23-17-28-17.png and 2026-12-23-17-28-19.png (after Down).
   GODEF-004 does not say where the focus goes.
7. What does selecting a row of the results do, by the arrow keys or by a single click?
   **Observed 2026-12-23:** It selects the row and at once shows its place in the editor, in the preview tab, while
   the focus stays in the list: the selected row has the fill of a selection with the focus and a dotted outline, and
   the window keeps its accent line. Each further row replaces the file in the preview tab. Selecting the heading of
   the group showed the place of its first row in the same way. A single click on a row did the same as the arrow
   keys. Captures 2026-12-23-17-28-19.png, 2026-12-23-17-29-36.png (arrow keys) and 2026-12-23-17-30-53.png (click).
   *Differs from GODEF-004*, in which a single click only selects and the editor does not follow.
8. What does Enter, or a double click, on a row of the results do?
   **Observed 2026-12-23:** Both open the place for good and move the keyboard focus into the editor.
   - The file is shown in a tab of its own at the left end of the document tabs, no longer in the preview tab.
   - The caret stands before the member's name (Ln: 60, Ch: 17 after Enter; Ln: 40, Ch: 17 after the double click)
     and nothing is selected.
   - The row stood in the middle (y 533 to 547) for the file that was open already, and at y 849 to 863 for the one
     the double click had to open, as in answer 2.
   - The results window lost its accent line and its selected row turned to the grey fill of a selection without the
     focus. Being not pinned, it slid out of view as soon as the pointer was no longer over it; while the pointer
     rested on it, it stayed in view for more than 30 s although the editor had the focus. Its tab stayed on the
     bottom edge.
   Captures 2026-12-23-17-29-40.png (after Enter, pointer over the window), 2026-12-23-17-30-32.png (pointer moved
   away) and 2026-12-23-17-30-58.png (after the double click).
   This matches GODEF-004 except that the name is not selected (answer 1).
9. How does the Code column draw the row that is selected?
   **Observed 2026-12-23:** With its colors, not in one color: on the selection's fill (#275079 with the focus) the
   keyword stayed blue, the class name stayed #4EC9B0 and the member's name stayed #DCDCAA. Capture
   2026-12-23-17-29-36.png, row at y 697.
   *Differs from GODEF-018*, which draws the whole code of the selected row in the list's text color.
