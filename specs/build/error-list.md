# Error List

Observed in: Visual Studio 2022 (version not recorded), Windows 10, Dark theme, tried by a second session on 2026-12-18
on a solution of our own (marked **observed**); the rest written from public documentation
Observer: agent sessions, 2026-12-18
Sources: https://learn.microsoft.com/en-us/visualstudio/ide/error-list-window (page dated 2026-10-14);
https://learn.microsoft.com/en-us/previous-versions/visualstudio/visual-studio-2015/ide/reference/error-list-window (an
older version: the title and the counts while a filter applies);
https://learn.microsoft.com/en-us/visualstudio/ide/find-and-fix-code-errors (2026-10-08), with published screenshots of
the window in an older, light theme, one of them with the complete toolbar, and one of its context menu;
https://learn.microsoft.com/en-us/visualstudio/ide/projects-and-solutions-options-dialog-box (2026-10-13);
https://learn.microsoft.com/en-us/visualstudio/ide/default-keyboard-shortcuts-in-visual-studio (2026-10-15);
https://learn.microsoft.com/en-us/visualstudio/msbuild/msbuild-diagnostic-format-for-tasks (2026-10-20)

## Summary

The Error List shows the errors, warnings and messages of the solution as a table, one entry for each. A user opens it
after a failed build to see what is wrong, sorts and narrows it, and goes from each entry to its line. The entries
come from builds and, for open documents, from what is found while typing (stage A). Stages, the meaning of
the sources and the rules for all build specs are in [shared-behavior.md](shared-behavior.md).

The published screenshots show an older, light theme. They were used for the layout only; colors are derived from the
Dark theme (THEMEDARK-215 to THEMEDARK-218).

## Requirements

### Layout

- **ERRORLIST-001** (stage 1) — A tool window titled "Error List" (public documentation). From top to bottom: the title
  bar, a toolbar, the column headings, and the entries, which fill the rest (public documentation).
- **ERRORLIST-002** (stage 1) — **Toolbar**, left to right (public documentation: published screenshot):

  | # | Control | Stage |
  |---|---|---|
  | 1 | Scope: a drop-down box, 150 px wide, showing "Entire Solution" | 3 |
  | — | separator | |
  | 2 | "2 Errors" with the error glyph, a button that can be on or off | 1 |
  | 3 | "5 Warnings" with the warning glyph, the same | 1 |
  | 4 | "0 Messages" with the message glyph, the same | 1 |
  | — | separator | |
  | 5 | Clear All Filters: a funnel with a red cross | 3 |
  | — | separator | |
  | 6 | Source: a drop-down box, 150 px wide, showing "Build + Live Analysis" | A |
  | 7 | Search box "Search Error List", 200 px wide, at the right end | 2 |

  The product has the same controls in the same order (observed). The button that clears the filters has the checked
  look while a filter is on, and is drawn in dark gray while none is (observed).

  In a narrow window the search box shrinks first, down to 80 px, then controls are cut off at the right, the search box
  last (decision).
- **ERRORLIST-003** (stage 1) — **Columns** at first, left to right (public documentation; the glyph column without a
  heading is from the published screenshot):

  | Heading | Content | Width at first |
  |---|---|---|
  | (none) | the glyph of the severity, with room for the triangle of ERRORLIST-029 before it | 38 px |
  | Code | the code, such as CS0103, as a link | 70 px |
  | Description | the message's text | what is left |
  | Project | the project's name | 140 px |
  | File | the file's name without its folder | 140 px |
  | Line | the line, counted from 1 | 50 px |

  Widths are decisions. Severity is one of Error, Warning and Message (public documentation).
- **ERRORLIST-004** (stage 1) — **Rows** are all 20 px tall and show one line of text (decision; the product breaks a
  long description onto as many lines as it needs, makes that row taller and centers the other cells in it, observed,
  but rows of one height keep tens of thousands of entries quick). Text that does not fit ends with "...". There are no
  lines between rows; a thin line separates the headings (THEMEDARK-215).
  **A message of several lines shows all of them** (observed 2026-12-29): the first in the row of the entry, with the
  other cells, and each further one below it in the column Description, in a row of its own height (decision, for the
  same reason; the product makes one row taller). They belong to the entry: a click on one selects it, a double-click
  opens it, the fill of the selection covers them all, and the keys go over them to the next entry. They are no entries:
  they are not counted, and what is copied has a space for each line break. White space at the end and empty lines at
  the beginning are left out. At most 500 lines and 10,000 characters are shown, "..." below them says that there is
  more (decision). While the column Description is hidden there is only the row of the entry.
- **ERRORLIST-005** (stage 1) — **Empty texts**, centered at the top of the list in the dimmer gray of THEMEDARK-019
  (decision): "Build the solution to see its errors and warnings here." before the first build, "No errors, warnings or
  messages." after a build without any, and "No entry matches the filters." when filters hide all entries. Without a
  solution the list is blank, and while a build runs that has reported nothing yet it keeps the text it had (decision, 2026-12-19).

### Severity buttons

- **ERRORLIST-010** (stage 1) — The three buttons show and hide entries of their severity. All are on at first (public
  documentation for the choice; inferred for the start). A button that is on has the checked look (THEMEDARK-007); one
  that is off keeps showing its number.
- **ERRORLIST-011** (stage 1) — **Counts.** The button holds the number of entries of its severity and the word, "1
  Error" and "2 Errors" (public documentation: published screenshots). While a scope, a column filter or a search hides
  some of them, it reads "2 of 7 Errors" (public documentation). A button that is off counts as a filter too: it reads
  "0 of 2 Warnings", and "0 Messages" when there are none (observed). Numbers of 10,000 and more have separators,
  "12,345 Warnings" (decision). The word goes by the number in total: "0 of 1 Error" (decision, 2026-12-19).
- **ERRORLIST-012** (stage 1) — The choice is remembered for the IDE, as the settings `error-list.show-errors`,
  `error-list.show-warnings` and `error-list.show-messages` (ADR 0004). When a build fails while errors are switched
  off, they stay off; the count shows them (decision).

### Order, columns, filters and search

- **ERRORLIST-015** (stage 1) — **Order at first**: errors, then warnings, then messages; inside each by project, file
  and line (decision). Entries that arrive during a build take their place in this order.
- **ERRORLIST-016** (stage 2) — Clicking a heading sorts by that column, clicking it again turns the order around; with
  Shift held, the column is added as a further one (public documentation). A small arrow in the heading shows the
  direction (observed). Lines sort as numbers, text ignoring case, and what is equal keeps the order of ERRORLIST-015
  (decision). The glyph column sorts by severity. A third click gives back the order of ERRORLIST-015, as in the Task
  List, and with Shift held it takes the column out again. The order is no filter: Clear All Filters leaves it, and it is
  not kept when Rustide ends (decision, 2026-12-28).
- **ERRORLIST-017** (stage 2) — Dragging the line between two headings changes a column's width (inferred), and dragging
  a heading moves its column (public documentation; both asked for by the operator, 2026-12-24). Both work as
  [../shell/list-columns.md](../shell/list-columns.md) says (LISTCOL-001 to LISTCOL-012). The column of the glyph can be
  dragged down to the width that it has at first (decision). Widths and order are remembered in the setting
  `error-list.columns`.
- **ERRORLIST-018** (stage 3) — **Choosing columns**: right-clicking a heading or an entry offers "Show Columns", a
  submenu with a check mark for each column shown: Severity, Code, Description, Project, Project Rank, Path, File, Line,
  Column, Source (observed, in this order). Project Rank is the place of the project in the solution, Path the file's
  full path. The documentation also names Category, and Tool, the program or task the entry comes from; they come last
  (public documentation; their place is a decision). The row "Lock column widths" of the same menu is not listed until
  somebody asks for it (observed; decision). Which columns are shown is remembered for the IDE (inferred), with their
  widths and order, which came earlier (ERRORLIST-017). Path, Column, Source and Tool are hidden at first; they are
  300 px, 60 px, 100 px and 100 px wide. Until the user moves one, the columns stand in the order of the menu. Project
  Rank waits for the references between the projects (TASKLIST-003), and no source names a category, so the rows of
  these two are in the red. Hiding a column changes nothing but what is drawn, searched and copied: the entries stay
  sorted, grouped and filtered by it (decision, 2026-12-29).
- **ERRORLIST-019** (stage 3) — **Scope** (public documentation): "Entire Solution", "Open Documents", "Current
  Project", the project of the active document or of the item selected in Solution Explorer, whichever was used last,
  and "Current Document". The product also has "Changed Documents", before "Open Documents", and lists Entire
  Solution, Current Project, Current Document, Changed Documents, Open Documents in this order (observed); Rustide has
  the five rows in that order. With any but the first, the title reads, for example, "Error List - Current Project
  (Shop.Core)" (public documentation: published screenshot), and the list follows when the document or the selection
  changes. An item of no project, such as the solution, leaves the active document as what counts. The scope is the
  entire solution each time Rustide starts, and the tab keeps the plain title, both as in the Task List (TASKLIST-006,
  TASKLIST-035). Entries without a file are in the entire solution, and in the current project when they name it
  (decision, 2026-12-28). A live entry whose file is in several projects names none (DIAG-052) and is in the current
  project when that is one of them (decision, 2026-12-28).
- **ERRORLIST-020** (stage 3) — **Column filters** (observed on Code): with the pointer over a heading of Code, Project,
  File, Category or Tool, the heading gets a lighter fill and a small funnel of three lines at its right. The funnel
  opens a list: "Clear Filter", dimmed while nothing is filtered, a line, "(Select All)" with a check box, and a check
  box for every value with the number of its entries in parentheses, such as "CS0029 (1)". A filtered column keeps a
  small mark in the upper right corner of its heading; the severity column has it while one of the buttons is off.
  Clear All Filters resets scope, column filters, search and severity buttons, and is disabled when there is nothing to
  reset. The numbers count every entry, shown or not. A value that only comes later is shown, the mark is the funnel
  itself, and the list looks and works like that of Find Results (FINDFILES-086, FINDFILES-089) (decision, 2026-12-28).
  The filter of Category waits for its column (ERRORLIST-018).
- **ERRORLIST-021** (stage 3) — **Grouping**: the context menu offers "Grouping" with Severity, Code, Project, Path,
  File and Source (observed). Choosing the checked row again ends the grouping (decision). A group has a row with its
  name and its number of entries, and can be collapsed as a tree node (SETREE-009). There is one level of groups, in
  the order of the severities or of the alphabet, those without a value last, and two files with the same name are two
  groups. The row looks and works as in the Task List (TASKLIST-038): a double-click or Enter collapses it. The setting
  `error-list.grouping` keeps the column; which groups are collapsed is not kept. Entries in collapsed groups are
  counted and stay in the state, but Next Error passes them over (decision, 2026-12-28).
- **ERRORLIST-022** (stage 2) — **Search**: the box finds text in every visible column, ignoring case, while the user
  types (public documentation for the columns; "ignoring case" and "while typing" inferred). The order stays (public
  documentation). Esc with the focus in the window, or the box's cross, clears it (public documentation). The box looks
  and works like Solution Explorer's (SESEARCH) as far as it applies, and found letters are highlighted the same way
  (THEMEDARK-118) (decision). The glyph is no text. Esc in the list clears a search first, and the next Esc leaves the
  window. What an agent searches for is not looked for in a description that it is not told (MCPOPTIONS-054; decision,
  2026-12-28).
- **ERRORLIST-023** (stage 1) — Filters and search never delete entries and never change what a build reports
  (decision).

### Using an entry

- **ERRORLIST-025** (stage 1) — **Select**: a click, Up, Down, Page Up, Page Down, Home and End; Ctrl and Shift select
  several, Ctrl+A all that are shown (inferred). A row under the pointer does not change its look (observed). The look
  is that of a selected row in Solution Explorer, with and without the focus (THEMEDARK-217). Shift selects from the entry
  that was last selected without it; with nothing selected, Down, Up and the page keys select the first entry (Down
  inferred, the others decision, 2026-12-19). A right click on an entry that
  is not selected selects only it, on one of several selected ones it keeps them (decision, 2026-12-19).
- **ERRORLIST-026** (stage 1) — **Open**: a double-click (public documentation) or Enter (inferred) opens the file with
  the line in view and the caret at the column, and the editor gets the focus. If the message names a range it is not
  selected (decision). An entry without a file does nothing more than stay selected; one whose file no longer exists
  opens its document, which says why the file could not be read, as OUTPUT-052 does (decision, revised 2026-12-18). Where the navigation history comes in is BUILDBASE-005.
- **ERRORLIST-027** (stage 2) — **Next and previous**: F8 and Shift+F8 (OUTPUT-055), and Ctrl+Shift+F12 for the next one
  (public documentation), go to the next or previous shown entry that has a place, select it, scroll it into view and
  open it. From the last one they stop, and the status bar says so (decision). F8 and Shift+F8 are for the list that was
  used last, as in FINDFILES-035, and for this one until another is used; they have commands of their own,
  `error-list.next-location` and `error-list.previous-location`, so that Ctrl+Shift+F12 is always for the Error List
  (decision, 2026-12-28).
  **When the entry goes:** when an entry that was found while typing is the selected one and goes, because it was mended,
  the entry that takes its place in the list is selected at once, or the last one when there is none below; the caret
  stays (observed 2026-12-29). The next F8 goes **to that entry**, which nobody has been shown yet, and only the one after
  it goes on (decision; the product passes it over). Shift+F8 goes to the one before it, and choosing an entry by hand
  makes the keys go on from there as ever. While other entries are still selected, and when only a filter hides the
  entry, nothing is selected in its place. Entries that a new build replaces leave no selection, as ERRORLIST-031 says
  (decision).
- **ERRORLIST-028** (stage 1) — **Tooltip**: resting the pointer on a description or file that is cut off shows the
  whole text, or the full path, wrapped at 600 px (decision; the product cuts nothing off, so it shows none, observed).
  The text is passed through unchanged, but a row shows at most its first 1,000 characters and the tooltip 10,000
  (decision, 2026-12-19).
- **ERRORLIST-029** (stage 3) — **Details**: a triangle before the glyph opens, under the row, the explanation that
  belongs to the rule which found the entry (observed 2026-12-29). Only entries that came with an explanation have the
  triangle: those of code analyzers can, those of the compilers and a message of several lines have none (observed). The
  text begins left of the glyph and goes across all columns. It is not wrapped (observed): it stands on one line, or on
  as many as it has itself, each as tall as a row, and one that does not fit ends with "..." and has a tooltip with all
  of it (decision; the product lets the list be scrolled sideways). The limits of ERRORLIST-004 hold here too. A click on
  the details selects the entry, whose fill covers them (observed); they are not copied, and the keys go over them. A
  click on the triangle selects nothing; Right shows and Left hides the details of the entry selected last (observed),
  also while the column of the glyph is hidden. Several entries can show their details. They stay while the entry does,
  through sorting, filters and groups, and are not kept when Rustide ends (decision, 2026-12-29). Nothing that Rustide
  runs gives an explanation yet, because the language host runs no code analyzers; until it does, no entry has the
  triangle.
- **ERRORLIST-030** (stage 2) — **Code link**: clicking a code, or F1 with an entry selected, opens its documentation
  page in the operating system's browser, when the entry came with an address or the code is one of the .NET compilers',
  SDK's or package manager's (public documentation for both ways). Other codes are plain text (decision). Nothing is
  sent anywhere but the address with the code in it; searching the web for the description is left out (decision).
  Only addresses that start with `https://` or `http://` are opened; any other is shown as plain text, since a package
  can choose it (decision). The pages of codes without an address are those of Microsoft's public documentation for CS,
  FS, NETSDK, NU and MSB with a number; Visual Basic's codes have no pages of their own there (decision, 2026-12-28).

### Entries from builds

- **ERRORLIST-031** (stage 1) — **Replacing old entries.** A new build does not empty the list at once: a project's old
  entries stay until the project is done and are then replaced by the new ones; those of a project that was compiled
  successfully without warnings disappear. If the project was up to date, or its code was not compiled again, its old
  warnings stay, since they still hold (decision, open question 2). Entries without a project are removed when a build
  starts. Clean removes the entries of the projects it cleans. Old errors go in any case when a project is done; those of
  a skipped project stay as they are, because it was not looked at (decision, 2026-12-18).
- **ERRORLIST-032** (stage 1) — **While a build runs**, new entries appear as they arrive, at most four times a second
  (decision). The selected entry stays selected and the list does not scroll by itself: what is on screen keeps its
  place, unless the view is at the very top (decision).
- **ERRORLIST-033** (stage 1) — **After an edit**, an entry keeps pointing at its code: its place follows the edits made
  in the document since the file was read by the build, and the Line column shows the line it is at now (AGENTS.md rule
  25; inferred for the column). An edit that changes several places at once, such as one of several carets, of Replace
  All, or a file read again from the disk, moves what lies between them as the text there moves (decision, 2026-12-28). When its text was deleted, it points to where that was. Editing never removes an entry
  of a build; only the next build does (decision). When a document is closed without saving, its edits are gone, so the
  entries point to where the build had them. Columns count UTF-16 units, as the build reports them (decision,
  2026-12-18).
- **ERRORLIST-034** (stage 1) — The same error reported several times, with equal severity, code, text, file and place,
  is one entry, such as a project that is built for several target frameworks or a file that is compiled twice
  (decision). Two projects reporting it are two entries. The Output window shows every line.
- **ERRORLIST-035** (stage 1) — Warnings that the project treats as errors are errors here, as MSBuild reports them.
  Entries come only from what the host delivers as data (shared-behavior.md, item 6), never from reading output text
  (decision).
- **ERRORLIST-036** (stage 1) — Closing the solution empties the list (inferred), but for the live entries of documents that stay open (DIAG-051). Entries are not kept across a restart
  (decision).

### Many entries

- **ERRORLIST-040** (stage 1) — With tens of thousands of entries, scrolling, selecting and typing in the editor stay as
  quick as with ten (BUILDBASE-030, BUILDBASE-031). While a new order, filter or search is worked out, the old list
  stays and can be used; a newer request drops the one under way (decision).
- **ERRORLIST-041** (stage 1) — At most 100,000 entries are kept, errors before warnings before messages. The counts go
  on, and a line above the headings says in our own words that not all entries are shown and how many there are
  (AGENTS.md rule 30; decision).

### Copying

- **ERRORLIST-045** (stage 2) — **Copy** (Ctrl+C) copies the selected entries as text, one line each, with the visible
  columns separated by tabs, so that a spreadsheet puts them into columns (public documentation). The first line holds
  the headings when several entries are copied (inferred). **Copy Row** (Ctrl+Shift+C) does the same for the entry under
  the pointer or the focus, with all its fields, the full path included (public documentation for the command; "all its
  fields" inferred). These are severity, code, description, project, path, line, column, source and tool, without a line
  of headings. A tab or a line break in a text becomes a space (decision, 2026-12-28).
- **ERRORLIST-046** (stage 1) — **Context menu** of an entry and, the same, of a heading (observed; rows of a later
  stage in the red, stages in brackets): Show Columns ▸ (3), Grouping ▸ (3), a separator, Copy "Ctrl+C" (2), Copy Row
  "Ctrl+Shift+C" (2), Show Error Help "F1" (2), a separator, Next Error "Ctrl+Shift+F12" (2), Previous Error (2). In the
  product Show Error Help was missing for entries of a build and is known from the documentation; its row "Search the
  web for help" with Ctrl+F1 is left out (ERRORLIST-030). Suppressing an error in the code or in a file is not listed
  until live analysis brings it (decision). Shift+F10 and the menu key open the menu too (CTXMENU-010).

### Live analysis

- **ERRORLIST-050** (stage A) — Errors found while typing are entries of this same list, from a second source next
  to the build (public documentation: the product has both):
  - every entry names its source, "Build" for all entries of this spec and "Live Analysis" for the others;
  - features add entries through one extension point of the core, each source replacing only its own (AGENTS.md rules 57
    and 58);
  - the Source box offers "Build + Live Analysis", "Build Only" and "Live Analysis Only".

  When the same error comes from both, what is shown, and when entries of the build give way to newer ones, is in
  DIAG-050 to DIAG-056 in [diagnostics.md](../editor/diagnostics.md).

### Automation

- **ERRORLIST-060** (stage 1) — **State `error-list.entries`**, a long state (LONGSTATE-001) whose list is the entries
  shown, in the order shown: each with an id, severity, code, description, project, full path of the file, line, column,
  end line and end column, tool, source, address of its documentation, and whether it is selected; an entry that has
  details (ERRORLIST-029) also says in `isShowingDetails` whether they are shown. Other fields: the
  number of entries shown, the position of the first one returned, the counts for each severity (shown and in total),
  the severity buttons, scope, order, filters, grouping and search, the number of the build the list is of, and whether
  entries were left out (ERRORLIST-041). `isArranging` says that another choice of what is shown is still being worked
  out (ERRORLIST-040), until which the entries are those from before (decision, 2026-12-28).
- **ERRORLIST-061** (stage 1) — Commands: `error-list.open-entry` and `error-list.select-entry` with an `entry` id; the
  latter takes `selection` too: `only`, which is meant when it is left out, `toggle` as with Ctrl, or `range` as with
  Shift; `error-list.select-all`, which Edit > Select All runs while the list is in use (MENUBAR-030);
  `error-list.toggle-errors`, `error-list.toggle-warnings`, `error-list.toggle-messages`. From stage 2:
  `error-list.sort`, `error-list.search`, `error-list.clear-search`, `error-list.next-entry`,
  `error-list.previous-entry`, `error-list.copy`, `error-list.copy-row`, `error-list.show-help`,
  `error-list.move-column` and `error-list.set-column-width` (LISTCOL-011). An id stays valid until the entry is
  replaced; an unknown one is refused with a message (AGENTS.md rule 22). From stage 3: `error-list.set-scope`,
  `error-list.set-column-filter`, `error-list.clear-all-filters`, `error-list.group-by`, `error-list.toggle-column`,
  `error-list.toggle-details`. `error-list.show-project-rank` and `error-list.show-category` do nothing yet and say so
  (ERRORLIST-018). From stage A: `error-list.select-source`.
- **ERRORLIST-064** (stage 1) — **State `error-list.window`**: what a person sees of the window besides the entries: the
  toolbar, the columns, the rows on the screen with the text of each cell, the text of an empty list, the line about
  entries that were left out, and the context menu. The scope, order, filters, grouping and search of ERRORLIST-060 join
  the entries' state with the stage that brings them (decision, 2026-12-19). The row of a group has its text as `group`
  and a line of details has it as `details`, whichever columns are shown. A further line of a message (ERRORLIST-004) has
  its text as the description and says `isFurtherLine`. An agent that is not told a description
  (MCPOPTIONS-054) is not told its details either: a line that a person has open has the reason in their place, and
  `error-list.toggle-details` refuses such an entry (decision, 2026-12-29).
- **ERRORLIST-062** (stage 1) — The toolbar's controls are listed with command, tooltip, whether each is enabled and
  `isImplemented` (NOTDONE-006). Tooltips: "Scope of the list", "Show or hide errors", "Show or hide warnings", "Show or
  hide messages", "Clear All Filters", "Source of the entries" (decision, our words).
- **ERRORLIST-063** (stage 1) — **Permissions for agents**: reading the list and all its commands are harmless, opening
  an entry included, except `error-list.show-help`. That one starts the browser, so it needs Run Programs (ADR 0006,
  BUILDBASE-055). An agent can read the address in the entry's state instead.

## Icons

Rustide draws its own (AGENTS.md rule 16). Colors: THEMEDARK-216.

| Glyph | What the published screenshots show (for metaphor and color only) | Rustide's drawing |
|---|---|---|
| Error | A red disc with a white cross. | Our own disc and cross, for example with a thinner cross and an outlined disc. |
| Warning | A yellow triangle with a dark exclamation mark. | Our own triangle with rounded corners. |
| Message | A blue disc with a white "i". | Our own disc and letter. |
| Clear All Filters | A dark funnel with a small red cross. | Our own funnel and cross, the funnel light gray. |
| Error List (View menu, tab) | A clipboard with a red disc at its lower right (MENUBAR-024). | Our own clipboard and disc. |

## Measurements

Observed at 100% display scaling in a window 1907 px wide: scope box 150 × 22 px, 8 px from the left border; the buttons
22 px tall and 70 px ("3 Errors") and 90 px ("2 Warnings") wide, 8 px apart with a separator between them; source box
150 px; search box 195 px with a magnifier and an arrow at its right end; heading row 20 px with a 1 px line under it
and 1 px lines between the headings; rows with one line 20 px, with two lines 34 px, its lines 15 px apart; two empty
columns of 22 px each before the glyph column, which is 26 px wide; Code 50 px, Project 150 px, File 150 px, Line 36 px,
and the description takes what is left. Sizes of the columns in ERRORLIST-003 stay decisions. Tooltips on the toolbar
are the short labels "Show items contained by", the text of each severity button, "Clear All Filters", "Show issues
generated" and "Type words to search for"; Rustide has its own (ERRORLIST-062). While a build runs, the window's title
and tab read "Error List ..." (observed, open question 5).

From the published screenshot of the complete toolbar, which appears to be at 100% display scaling (its capitals are as
tall as those in our captures; inferred). Colors were not taken from it.

| Item | Value | How measured |
|---|---|---|
| Toolbar | 26 px tall, controls 20 px | pixel column |
| Scope box | 150 px wide, 8 px from the left border | pixel row |
| Error button | 70 px wide for "0 Errors": 4 px, a 16 px glyph, 4 px, the text, 6 px | pixel row |
| Source box and search box | 150 px and 200 px wide | pixel row |
| Heading row | 20 px tall | pixel column |
| Row with two lines of text | 34 px, so 15 px for a line and 4 px of padding; the single-line rows of two other published screenshots are 19 px, Rustide's are 20 px | pixel column |

## Edge cases

- **A message without a file or project**: those columns are empty, and it sorts before the others.
- **A file outside the solution**, such as a file of the SDK: it opens like any other, for a person (BUILDBASE-053 for
  agents).
- **A file that was never saved or is open with unsaved changes**: builds save first (BUILD-020), so places belong to
  the saved text and follow the edits from there.
- **A line past the end of the file**, because another program changed it: the last line.
- **The list is closed during a build**: entries are collected all the same.

## Out of scope

- Finding errors while typing, squiggles in the editor, fixing and suppressing errors (stage A).
- Assistant features that explain or fix errors.
- The Task List ([../task-list/task-list.md](../task-list/task-list.md)).

## Open questions

The operator confirmed all defaults of the questions below on 2026-12-18. What asks for a capture or a try in the
product is still open.

1. *Answered (observed, 2026-12-18):* ERRORLIST-002 to ERRORLIST-004 and ERRORLIST-028.
2. *Answered (observed, 2026-12-18):* in the product every entry of the last build goes at once when a new build starts;
   only those of live analysis for open files stay. Rustide keeps them until their project is done, as the operator
   confirmed (ERRORLIST-031).
3. *Answered (observed, 2026-12-18):* both have the same menu (ERRORLIST-018, ERRORLIST-021, ERRORLIST-046).
4. *Answered (observed, 2026-12-18):* in the product they wrap. Rustide keeps one line, with the whole text in the
   tooltip, as the operator confirmed (ERRORLIST-004).
5. While a build runs, the product adds three dots to the window's title and tab, "Error List ...". Should Rustide?
   Default: no; the status bar shows the build.
6. How do the details of an entry look, and which entries have them (ERRORLIST-029)?
   **Observed 2026-12-29** (dark theme, 100%; captures in `plan/inspiration/observer-2026-12-29/`), with five errors of
   the compiler, a warning of the compiler, a warning of a code analyzer (CA1822) and a warning of the build with three
   lines:
   - **Which have a triangle:** only the warning of the analyzer. Its details are the longer explanation that belongs to
     the rule, not the text of the row. The compiler's entries have none. The message with three lines has none either:
     its row shows all three lines and is 49 px high, 15 px from line to line, the other cells centered
     (2026-12-29-18-09-12.png).
   - **The triangle** stands in the first, narrow column, left of the glyph of the severity: closed an outline pointing
     right, about 5 × 8 px from x = 27 (the window begins at x = 7); open a filled one of 6 × 6 px whose right angle is
     at the lower right, #D6D6D6 (2026-12-29-18-09-34.png, 2026-12-29-18-09-33.png).
   - **The details** stand under the row and belong to it: row and details are one block of 49 px, 20 px for the row and
     29 for the one line of details. The text begins at x = 48, left of the glyph, in the ordinary font and color, and
     goes across all columns. It does not wrap: in a narrower window it is cut off at the edge, and the list can be
     scrolled sideways (2026-12-29-18-09-59.png).
   - **Selection:** a click on the triangle opens the details and selects nothing (2026-12-29-18-09-19.png). Left and
     Right then did nothing, and the first Down selected the first entry. A click on the row or on the details selects
     the entry, and the fill #3D3D3D covers both (2026-12-29-18-09-38.png). The pointer stays an arrow over the details.
   - **Keys:** with the entry selected Left hides the details and Right shows them again; Down goes over them to the
     next entry (2026-12-29-18-09-34.png, 2026-12-29-18-09-35.png, 2026-12-29-18-09-37.png).
   - *Settled 2026-12-29:* ERRORLIST-004 and ERRORLIST-029 follow this. Before, a message of several lines or of more
     than 120 characters had the triangle, and the details repeated the message.
   - Not looked at: what copying an entry with its details open gives, and an entry with a very long text of one line.
