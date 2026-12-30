# Solution Explorer search

Observed in: Visual Studio 2022 (version not recorded), Windows, Dark theme
Observer: agent session, 2026-12-17 (SESEARCH-001 to SESEARCH-006, from captures); agent session, 2026-12-18, which
operated the product on our own sample solution, with the operator's permission; agent session, 2026-12-18, which only
read that session's captures and public documentation (SESEARCH-071, SESEARCH-074 and SESEARCH-090 to SESEARCH-099)
Sources: our own captures of our own sample solution, and operator-provided captures, among them one of the open option
list (none kept in the repository);
https://learn.microsoft.com/en-us/visualstudio/ide/use-solution-explorer (page dated 2026-10-08: the two options; Back
and Forward move between search results, Home returns to the default view);
https://learn.microsoft.com/en-us/visualstudio/ide/default-keyboard-shortcuts-in-visual-studio (page dated
2026-10-15: Ctrl+; is a global shortcut);
https://devblogs.microsoft.com/visualstudio/visual-studio-11-developer-preview-search-everywhere (2011-10-11: matches
anywhere in a name; capital letters only);
https://learn.microsoft.com/en-us/archive/blogs/zainnab/visual-studio-2012-new-features-solution-explorer (2012:
"within file contents" is about code elements, not text; what Back remembers, with and without Home between searches);
https://learn.microsoft.com/en-us/previous-versions/visualstudio/visual-studio-2013/hh267022(v=vs.120) (2013, the
product's common search box: pause, progress delay, button tooltips);
https://blog.ndepend.com/10-visual-studio-solution-explorer-productivity-tips/ (2020-06-17: what the external items
option covers, and that Ctrl+; shows a hidden window);
https://learn.microsoft.com/en-us/visualstudio/ide/find-in-files (external items are files a C++ project uses without
containing them, such as system headers; said there of another search)

## Summary

The search box sits between Solution Explorer's toolbar and its tree. A user presses Ctrl+;, types part of a name, and
the tree shrinks to the items whose names match, each under its parents, with the matching letters highlighted. Enter
opens the first match, Down Arrow moves into the results, and Esc brings the full tree back with the chosen item still
selected. It is the fastest way to find a file in a large solution without knowing where it is.

Each requirement names its source: **observed** (seen in the product), **documented** (a source above), **operator**, or
**inferred** (a choice for Rustide where the sources are silent, or where it departs from the product on purpose).

Words used below. The *search text* is what is typed in the box, without white space at its ends. The *full tree* is
the tree as it is with no search. The *searched tree* is the tree while a search is shown. A *match* is an item whose
own name matches. Names in the examples belong to the sample solution of [tree.md](tree.md), extended with a few files.

## Requirements

### The box at rest

- **SESEARCH-001** — The search box spans the full width of the tool window, directly below the toolbar and directly
  above the tree.
- **SESEARCH-002** — When empty, the box shows the placeholder text "Search Solution Explorer (Ctrl+;)", left-aligned.
  *Revised (2026-12-18):* only while the box does not have the keyboard focus (observed, SESEARCH-007).
- **SESEARCH-003** — A magnifying glass glyph sits at the right end of the box, followed by a small downward-pointing
  triangle that opens the search options.
- **SESEARCH-004** — Pressing Ctrl+; anywhere in the IDE moves keyboard focus to the search box (public documentation
  and the placeholder's shortcut text). *Revised (2026-12-18):* details in SESEARCH-020.
- **SESEARCH-005** — The search options dropdown offers two options, "Search within file contents" and "Search within
  external items" (public documentation). *Revised (2026-12-18):* both are check boxes (SESEARCH-012).
- **SESEARCH-006** — The box has a one-pixel border and a fill slightly lighter than the tool window background (see
  Measurements). *Revised (2026-12-18):* this is its look empty, without focus and without the pointer; the other
  states are SESEARCH-007.

### The box in use

- **SESEARCH-007** — **States** of the box (observed; colors THEMEDARK-114 and THEMEDARK-115). Where several apply, the
  last row that applies wins:

  | State | Look |
  |---|---|
  | Empty, not focused | SESEARCH-002, SESEARCH-006 |
  | With text, not focused | dark fill, the same as the tool window; usual border; the text stays readable |
  | Focused | dark fill; light border; a blinking caret; no placeholder, even when empty |
  | Pointer over it, or its option list open | lighter fill; usual border, also while focused |

- **SESEARCH-008** — The box is a one-line text field. Typing, the caret, selecting, Home, End, Backspace, Delete,
  Ctrl+A, cut, copy, paste and undo work as in any text field (inferred, apart from what SESEARCH-020 to SESEARCH-026
  say). Text longer than the box scrolls sideways to keep the caret in view (observed). Pasted line breaks become
  spaces (inferred).
- **SESEARCH-009** — **The button at the right end** is a magnifier until a search starts, and a cross from then until
  the search is cleared (observed). The magnifier stays while the user types the first text, and the cross stays while
  the text is changed (observed).
  - Clicking the magnifier starts the search, whatever the length of the text (observed; SESEARCH-030). With an empty box
    it only focuses the box (inferred).
  - Clicking the cross clears the search (SESEARCH-060) and leaves the focus in the box (observed). During a running
    search it does the same: the search stops and the full tree returns (inferred).
- **SESEARCH-010** — **Tooltips**, after the usual delay (MAINWIN-042): the box, "Type part of a name to search" (our
  own words); the button, "Search" as a magnifier, "Stop search" while a search runs and "Clear search" afterwards
  (documented; the last one observed); the triangle, "Show search options" (our own words). As in the toolbar, a press
  takes a tooltip away and keeps it away until the pointer has left the box and rested there again, and none shows while
  the option list is open or while the user types. Typing and closing the list count like a press: the pointer has to
  leave the box and rest there again before a tooltip shows (MAINWIN-042; inferred).

### The option list

- **SESEARCH-011** — Clicking the triangle opens the option list right under the box (observed). It is a panel in the
  menu colors, with a border and a shadow on its right and bottom sides. Its left border is in line with the box's; its
  right border ends 5 px before the box's (observed; Measurements). It covers the top of the tree, which does not move
  (observed). Opening it puts the focus in the box (observed) and changes neither the text nor the results.
- **SESEARCH-012** — The list holds exactly three lines (observed): the heading "Search options", which cannot be
  chosen, and two check boxes with their labels, "Search within file contents" and "Search within external items".
  There are no icons, no separators and no list of earlier searches (observed).
- **SESEARCH-013** — The check box or its label can be clicked anywhere on the row. A click turns the option on or off
  and **leaves the list open** (observed). If a search is shown, it runs again at once, with the list still open (observed, after a pause
  in the product).
- **SESEARCH-014** — The row under the pointer is highlighted and stays so after the pointer leaves the list (observed).
  When the list opens, no row is highlighted (observed).
- **SESEARCH-015** — **Keyboard.** Alt+Down Arrow in the box opens the list (observed). While it is open, Down and Up
  Arrow move the highlight, and Space or Enter turns the highlighted option on or off (observed). The highlight
  stops at the first and the last option (inferred). With no row
  highlighted, Space is typed into the text and Enter starts the search (inferred).
- **SESEARCH-016** — The list closes on Esc, which leaves the text and the results alone (observed), on Tab (observed),
  on a click anywhere outside it, in the box included (public animation), on a second click on the triangle (inferred)
  and when the user types in the box (inferred).
- **SESEARCH-017** — Both options are remembered for the whole IDE and kept after a restart (observed). In Rustide both
  are off until the user turns them on (inferred: both are off in the documentation's pictures and in the operator's
  capture, while a 2020 article says they start on). "Search within file contents" cannot be turned on yet
  (SESEARCH-072).

### Keyboard

- **SESEARCH-020** — **Ctrl+;** works wherever the focus is. It shows Solution Explorer if it is hidden or behind
  another tool window (documented), activates it, focuses the box and selects all of its text, so that typing replaces
  the old search (observed). If the box already has the focus, it changes nothing: the caret and selection stay
  (observed).
- **SESEARCH-021** — **Enter** in the box:
  - if the text has changed since the last search, starts the search without waiting (observed; SESEARCH-030);
  - if the search for this text has finished, does to the selected item what Enter does in the tree (SETREE-033): opens
    a file, which gets the focus, or expands or collapses a folder (observed for a file and a folder), or opens a
    project's project file (SETREE-034). So typing six or more characters of a name and pressing Enter opens the first
    match, and with a shorter text Enter is pressed twice;
  - while the search is still running, or with no results, does nothing (inferred).
- **SESEARCH-022** — **Esc** in the box with text clears the search at once and leaves the focus in the box (observed).
  With the box empty, it moves the focus to the active document, or to the tree when no document is open (observed;
  once, right after clearing a search, the product kept the focus in the box instead, which Rustide does not copy).
- **SESEARCH-023** — **Esc in the searched tree** clears the search too, and moves the focus to the active document
  (observed) or, when none is open, leaves it in the tree (inferred).
- **SESEARCH-024** — **Down Arrow** in the box moves the focus to the tree without moving the selection, so the first
  match is selected and focused, and the next Down Arrow goes to the row below it (observed). It does this with an
  empty box too (observed). With no results it does nothing (inferred).
- **SESEARCH-025** — **Tab** and Shift+Tab leave the box and keep the search. In the product Tab goes to the first
  enabled toolbar button (observed). In Rustide both keys move the focus to the tree as long as the toolbar cannot take
  the keyboard focus (inferred).
- **SESEARCH-026** — In the searched tree every key works as in the full tree (observed for the arrow keys and Enter).

### When it searches

- **SESEARCH-030** — *Revised (operator, 2026-12-18):* when a changed text is searched depends on its length:

  | Characters in the search text | The search starts |
  |---|---|
  | one to three | only on Enter, or a click on the magnifier while there is one |
  | four or five | by itself, one second after the last change; Enter or the magnifier skips the wait |
  | six or more | at once, at every change |

  Each change starts the second again, and the length after the change decides. Until the search starts the tree does not
  change: it goes on showing the full tree or the previous results. Characters are counted in the search text, so white
  space at its ends does not count and white space inside does (inferred). This departs from the product, which waits about one second
  whatever the length (observed).
- **SESEARCH-031** — Deleting all the text clears the search at once (*revised, 2026-12-18:* the product waits one second
  here too). Text that is only white space counts as empty (observed). White space at the ends is ignored, but stays in
  the box (observed).
- **SESEARCH-032** — If a change leaves the search text the same as that of the shown or running search, such as a space
  typed at its end, nothing is searched again and the searched tree stays as it is (inferred).

### What matches

- **SESEARCH-035** — An item matches when its **name as the tree shows it** contains the search text anywhere, at the
  start, in the middle or at the end (observed: `customer` finds `CustomerOrder.cs`, `MyCustomerHelper.cs` and
  `Big Customer Notes.txt`). So:
  - a file's extension is part of its name, and `.json` finds every JSON file (observed);
  - a project is matched without its file extension, so `csproj` finds nothing (observed);
  - the solution is matched by its whole row text (observed);
  - folder paths are not matched: `models\cust` and `models customer` find nothing, although `Customer.cs` is in
    `Models` (observed);
  - `*`, `?` and `;` have no special meaning: `*.json` finds nothing (observed for `*` and `;`).
- **SESEARCH-036** — **Every kind of item is searched** (observed): the solution, solution folders and their files,
  projects, folders, files, nested files, and the Dependencies node with its groups and entries (observed for analyzers,
  frameworks and project references; packages inferred). Whether an item is visible or inside a collapsed node makes no
  difference (observed). What the tree itself does not show, such as files outside the project while Show All Files is
  off, is not searched (inferred). While it is on, what was read of the disk is searched (SETOOL-024).
- **SESEARCH-037** — **Letter case** (observed). Text without a capital letter matches in any case: `customer` finds
  `Customer.cs`, `customer.json` and `CUSTOMERUPPER.txt`. Text with at least one capital letter must match exactly:
  `Customer` finds `Customer.cs` but neither of the other two, and `cUstomer` finds nothing. One capital letter makes
  the whole text exact: `customer Order` does not find `CustomerOrder.cs`.
- **SESEARCH-038** — **Several words**, separated by white space, must all be in the name, in any order (observed:
  `customer order` and `order customer` both find `CustomerOrder.cs`; `notes big` finds `Big Customer Notes.txt`). Text
  in double quotes is one word, spaces included: `"big customer"` finds that file and `"customer big"` does not
  (observed). A quotation mark opens such a phrase only at the start of a word; one inside a word, one
  without a partner, and an empty pair `""` are ordinary characters (inferred).
- **SESEARCH-039** — **Capital letters only.** Text of two or more letters that are all capitals also matches a name
  whose capital letters contain them in the same order, with or without other capitals between or before them
  (observed: `CO` finds `CustomerOrder.cs`; `MCH`, `MH` and `CH` find `MyCustomerHelper.cs`; `SL` finds
  `Sample.Library`; `OS` finds `OrderService.cs`). This is in addition to SESEARCH-035. With any other character in the
  text it does not apply (observed: `COr` and `SLibrary` find nothing).

### What the tree shows

- **SESEARCH-040** — The searched tree shows the matches and, above each, its parents up to the solution, and nothing
  else (observed). Rows look as they do in the full tree, in the same order and with the same indentation (observed).
  It starts scrolled to the top (observed from a tree that was not scrolled; otherwise inferred).
- **SESEARCH-041** — All parents of matches are expanded (observed). A matching folder, project or file does **not**
  bring its other children along: it shows only those that match or lead to a match. With none it has no chevron and
  cannot be expanded (observed: a matching folder whose files do not match is a single row).
- **SESEARCH-042** — A nested file that matches is shown under the file it is nested in, even if that one does not match
  (observed; [file-nesting.md](file-nesting.md)).
- **SESEARCH-043** — In each match, the matching letters are highlighted: a blue box behind them, as tall as the text
  line, with the letters in their usual color and weight (observed; THEMEDARK-118). Every occurrence in the name is
  highlighted (observed: each `e` of a name when searching for `e`); occurrences that would overlap are taken from the
  left, so `aa` highlights the first two letters of `aaa` (inferred). Parents shown only for their children have no
  highlight (observed).
- **SESEARCH-044** — Only the search text as a whole is highlighted. A name found in another way, by separate words, by
  a quoted phrase or by its capital letters, is shown without a highlight (observed: `customer order` highlights nothing
  in `CustomerOrder.cs`, while `big cust` highlights `Big Cust` in `Big Customer Notes.txt`).
- **SESEARCH-045** — **No matches**: the tree is empty, without the solution row, and shows one centered line of text
  near its top (observed). Rustide's text is "No matching items" (our own words).
- **SESEARCH-046** — When a search finishes, its **first match** from the top becomes the selected item, while the
  keyboard focus stays where it was (observed). It is drawn as a selected row without focus (THEMEDARK-122). If the user
  has already selected a row of these results, that selection stays (inferred). Being selected this way does not open
  the file and records no place in the navigation history (inferred).

### Working in the searched tree

- **SESEARCH-050** — Everything that can be done with a row works as in the full tree (observed for selecting, opening
  by double-click and by Enter, the context menu, and chevrons). Opening a file keeps the search: text, results and
  selection are still there afterwards (observed).
- **SESEARCH-051** — Nodes can be collapsed and expanded again, which shows the same matches as before (observed).
  **Collapse All** collapses the searched tree to the solution and its direct children (observed). Collapse All
  Descendants works on the searched tree's rows in the same way (inferred). None of this changes what is expanded in the
  full tree (observed). Every new search starts fully expanded (inferred).
- **SESEARCH-052** — A command on a folder, project or the solution acts on all of it, not only on the rows shown:
  saving a selected project (FILECMD-022) also saves its files that do not match (inferred).
- **SESEARCH-053** — While the box has the focus, Solution Explorer is the active tool window, so commands such as Save
  Selected Items apply to its selected item (FILECMD-020), except for keys the text field uses itself, such as Ctrl+C
  and Delete (inferred).
- **SESEARCH-054** — The search stays when another tool window or document is activated and is there on return
  (observed).
- **SESEARCH-055** — Going to a place of the navigation history whose item is not among the results (NAVHIST-024) clears
  the search first, so that the item can be selected (inferred).

### Changes during a search

- **SESEARCH-056** — When the solution changes, the results follow without the user searching again: items that are
  removed disappear (observed), and items that are added or renamed are matched anew (inferred; the product leaves
  added files out until the next search). The text, the selection, the collapsed nodes and the scroll position stay,
  as far as their rows still exist (inferred).
- **SESEARCH-057** — **While projects load**, a search covers what is already loaded, and the matches of each project
  appear when it has loaded, by SESEARCH-056 (inferred). "No matching items" is shown only when nothing matches and no
  project is still loading (inferred). A project that is unloaded or failed to load is matched by its row's text, and
  its files, which are not known, are not searched (inferred).
- **SESEARCH-058** — Closing the solution or opening another clears the search (inferred). The search text is not kept
  after a restart (observed). With no solution open the box can be typed in but searches nothing (inferred).

### Clearing

- **SESEARCH-060** — A search ends through the cross (SESEARCH-009), Esc (SESEARCH-022, SESEARCH-023) or by deleting the
  text (SESEARCH-031). The box is then empty, with the magnifier, and the full tree is back with the nodes expanded that
  were expanded before the search (observed).
- **SESEARCH-061** — The item selected in the results **stays selected** in the full tree. Its parents are expanded as
  needed to show it, and they stay expanded (observed); the item itself is expanded only if it was before (observed).
  The tree scrolls so that the row is in view, no further than needed (observed for Back). If the search had no results,
  the item selected before the search is selected again (observed).

### Speed and progress

- **SESEARCH-065** — Searching runs in the background. Typing, the caret, scrolling and every other part of the window
  never wait for it, whatever the size of the solution (AGENTS.md rules 24 and 46; not an observation).
- **SESEARCH-066** — A new search stops the one before it, and results of a stopped or cleared search are never shown
  (inferred; AGENTS.md rule 25). Changing the text alone does not stop a running search; starting the next one does
  (inferred).
- **SESEARCH-067** — The rows on screen stay until the new search has its first matches or has finished, and are then
  replaced in one step (inferred). This departs from the product on purpose: it empties the tree as soon as a search
  starts and fills it as matches come in (observed), which makes the tree flash on every search. Later matches of a
  long search are added at their places in the tree as they are found (observed).
- **SESEARCH-068** — A search that takes longer than 0.2 s shows a **progress line** (documented for the delay): a short
  line in the accent color over the bottom edge of the box, which runs from left to right again and again until the
  search has finished (observed; Measurements). It says nothing about how much is done.
- **SESEARCH-069** — There is no limit on the number of matches, and a searched tree with very many rows opens and
  scrolls as fast as the full tree (inferred; AGENTS.md rule 46).

### The two options

- **SESEARCH-070** — **"Search within file contents"** does *not* search the text of files. It adds the **names of the
  code elements** in code files, that is types and their members (documented and observed: with it on, `street` finds
  the property `CustomerStreet` in `Address.cs`, while `hello`, which is in the code only as a string, and `namespace`
  find nothing). A matching element is shown as a row below its file, with its own icon and highlight, and the file and
  its parents are shown above it (observed). The matching rules are those of SESEARCH-035 to SESEARCH-039. With it off,
  files are matched by name only.
- **SESEARCH-071** — **"Search within external items"** adds the files that C and C++ projects list as external
  dependencies; it changes nothing for C# projects (documented 2020; observed: with it on, two searches in our C# sample
  for names from the .NET libraries found nothing). The entries under Dependencies are found whether it is on or off
  (observed). *Revised (operator, 2026-12-18):* the option works in Rustide and is not red:
  - it is turned on and off as SESEARCH-013 and SESEARCH-015 say, and a shown search runs again at once, with the same
    text;
  - it is remembered as SESEARCH-017 says;
  - with it on, a search also covers the external files of the loaded projects (SESEARCH-074). Where no loaded project
    has any, which is so for every C# solution, the results are the same with it on and off, as in the product, and
    nothing is reported about it (inferred).
- **SESEARCH-072** — **"Search within file contents" comes later** (operator, 2026-12-18; open question 1). It needs the
  types and members of every code file in the solution, and rows for code elements in the tree, which the tree does not
  have yet (see Out of scope in [tree.md](tree.md)). Until then its row is in the list, with its label in the
  not-implemented red (NOTDONE-004). Choosing it reports that it is not implemented, leaves it unchecked and does not
  run the search again (AGENTS.md rule 30). *Revised (2026-12-18):* this no longer holds for "Search within external
  items" (SESEARCH-071).
- **SESEARCH-073** — The box, its placeholder, its buttons and the option list itself are no longer marked red once the
  search of names works (NOTDONE-005).
- **SESEARCH-074** — An **external file** is a file that a project uses but does not contain, such as a system header of
  a C++ project (documented, for another search). With "Search within external items" on, external files are matched by
  name, by the same rules as other files (SESEARCH-035 to SESEARCH-039); with it off they are not matched (documented
  2020). **This comes with the first kind of project that has external files** (C and C++): no project Rustide loads
  today has any, so until then there is nothing to show or to test here, and how the tree shows such files is specified
  with those projects.

### Search history

The Back, Forward and Home buttons of the toolbar ([toolbar.md](toolbar.md), SETOOL-015 to SETOOL-020) move through the
**search history** of Solution Explorer. It is separate from the navigation history of the editor
([navigation-history.md](../shell/navigation-history.md)): Navigate Backward and Navigate Forward in the main toolbar,
with Ctrl+- and Ctrl+Shift+-, never move through it, and using Back, Forward or Home records no place in that one
(inferred).

- **SESEARCH-090** — The history is a list of **places**, one of which is the current one, the one Solution Explorer
  shows. A place is either the full tree or a search, which is remembered by its search text (documented 2012;
  observed). With a newly opened solution the list holds one place, the full tree (inferred; observed: nothing to go
  back to before the first search).
- **SESEARCH-091** — **Starting a search** (SESEARCH-030) records it (observed):
  - from the full tree, every place ahead is dropped, the search is added after the full tree and becomes the current
    place. Back is then enabled and Forward disabled (observed);
  - from a search, the new search **replaces** the current one, so Back goes to the full tree and not to the earlier
    text (observed; documented 2012: searches are remembered one by one only with Home between them). Places ahead are
    dropped (observed for a search started after Back).

  So typing on from `custom` to `customer` leaves one place, `customer`. The place is recorded in the moment the search
  starts, not when it finishes (inferred). A search without matches is a place like any other (inferred).
- **SESEARCH-092** — **These record nothing** (inferred): text that has not been searched for yet; running the same
  search again because an option was turned on or off (SESEARCH-013) or the solution changed (SESEARCH-056); collapsing,
  selecting and opening items; and moving with Back and Forward.
- **SESEARCH-093** — **Back** makes the place before the current one current and shows it; **Forward** does the same
  with the place after it (documented; observed). Each is possible only when there is such a place.
- **SESEARCH-094** — **Home** shows the full tree. From a search, it drops every place ahead, adds the full tree after
  the search and makes it current, so that Back returns to the search (documented 2012; observed: Back enabled and
  Forward disabled after Home). With the full tree already shown it records nothing and leaves the tree as it is
  (inferred). It changes neither which nodes are expanded nor the toolbar's filters (inferred).
- **SESEARCH-095** — **Clearing a search** in any way (SESEARCH-060, SESEARCH-055) is the same as Back: the full tree
  before the search becomes current and the search stays ahead of it, so that Forward shows it again (observed: after
  the cross, Esc and deleting the text, Back was disabled and Forward enabled).
- **SESEARCH-096** — **Showing a search again** (SESEARCH-093) puts its text in the box, with the cross (observed), and
  starts the search at once, whatever the length of the text (inferred, as for a command, SESEARCH-080). It searches the
  solution as it is now, with the options as they are now (inferred). The item that was selected in the results when the
  search was left is selected again if it is still among the rows, as a match or as a parent of one, and otherwise the
  first match is (decision; the product always selects the first match, observed for Back and Forward). The same holds
  when a shown search runs again because an option was turned on or off (SESEARCH-013; inferred). All parents of matches
  are expanded (SESEARCH-051).
- **SESEARCH-097** — **Showing the full tree** by Back, Forward or Home empties the box, stops a running search and
  otherwise does what clearing does: the nodes expanded before are expanded, and the item selected in the results stays
  selected, with its parents expanded (SESEARCH-060, SESEARCH-061; observed for Home). The full tree is always the tree
  of now: the history does not remember an earlier selection or earlier expanded nodes for it (decision; in the product
  Back collapsed a project that had been expanded after the first search and did not hold the selected item, observed).
- **SESEARCH-098** — **Text that was not searched for yet** (SESEARCH-030) is dropped by Back, Forward and Home: the box
  takes the text of the place they show, and the wait ends (inferred). If Home is used with such text over the full
  tree, or with no solution open, it empties the box (inferred).
- **SESEARCH-099** — **Closing the solution** or opening another empties the history (observed). It is not kept after a
  restart (observed). It has no limit on its number of places (inferred, as NAVHIST-035; in the 2012 product twelve
  searches were remembered).

### Automation

- **SESEARCH-080** — These are commands that also work headless and through MCP (AGENTS.md rules 22, 61 and 62; not an
  observation): focusing the box (Ctrl+;), searching for a given text, clearing the search, turning each option on or
  off, opening and closing the option list, and Back, Forward and Home (SETOOL-020). Their ids are Rustide's own.
  Searching by command starts at once, whatever the length of the text, puts the text in the box as typing would, and
  returns before the search has finished. Searching for empty text clears the search.
- **SESEARCH-081** — Solution Explorer's state includes the search (AGENTS.md rule 61; not an observation): the text in
  the box; the text the shown results belong to, if any; whether a search is waiting for the second to pass, waiting for Enter, running or finished (a changed text
  that was not searched for yet is waiting, whatever else runs or is shown);
  the number of matches; both options with their label, whether they are on and `isImplemented` (NOTDONE-006); and
  whether the option list is open, with its highlighted row. It also says, for Back and for Forward, whether there is a
  place to go to and which one: the full tree, or a search with its text (SESEARCH-093).
- **SESEARCH-082** — While a search is shown, the tree in the state is the searched tree, as a person sees it, and each
  row says whether it is a match and which parts of its name are highlighted. The message of SESEARCH-045 is in the
  state when it is on screen. Commands on nodes work on the rows shown; one that names an item that is not among them
  gets a result saying so and changes nothing (inferred).

## Icons

Rustide draws its own icons (AGENTS.md rule 16).

| Glyph | Metaphor and dominant colors |
|---|---|
| Search | A light gray magnifying glass, handle to the lower left. |
| Clear | A light gray diagonal cross, 8 × 8 px, in the place of the magnifier. |
| Options | A small light gray filled triangle pointing down. |
| Check mark | A dark tick inside the white check box. |

## Measurements

Sizes are image pixels at 100% display scaling (inferred, as in [main-window.md](../shell/main-window.md)). Colors are
single-pixel samples. *x* counts from the box's left border, *y* from its top border, both starting at 0. The box was
442 px wide in both sets of captures.

| Item | Value | How measured |
|---|---|---|
| Box height | 21 px including the border | pixel column, all captures |
| Box inset from the tool window's sides | about 2 px | pixel row |
| Placeholder and typed text | starts about 6 px after the box's left edge | glyph extents |
| Box fill, at rest, Dark | #383838 | pixel sample |
| Box border, Dark | #424242, 1 px | pixel sample |
| Box focused, Dark | fill #1F1F1F, border #999999 | pixel sample |
| Box with text, not focused, Dark | fill #1F1F1F, border #424242 | pixel sample |
| Box with pointer or open list, Dark | fill #3D3D3D, border #424242 | pixel sample |
| Placeholder text, Dark | brightest sample #D6D6D6 | pixel sample |
| Typed text, caret, Dark | #FAFAFA; caret 1 px wide, 15 px tall (y 3–17), at x 6 in the empty box | pixel sample |
| Selected text, Dark | fill #006CBE, text #FAFAFA | pixel sample |
| Magnifier glyph, Dark | #D6D6D6, 13 × 13 px, 15 px before the box's right edge | pixel extents |
| Cross, Dark | #D6D6D6, 8 × 8 px, centered where the magnifier is | pixel extents |
| Options triangle, Dark | #D6D6D6, 6 × 3 px, 4 px before the box's right edge (first measured as #919191, a half-covered pixel) | pixel extents |
| Option list | 437 px wide, 60 px tall including its border, starting at y 21, directly under the box | pixel row and column |
| Option list heading | text starts 4 px from the list's left border, its capitals at y 30 | glyph extents |
| Option rows | 17 px tall, directly under each other: y 45–61 and y 62–78 | pixel column of the highlight |
| Option row highlight | fill #3D3D3D, border #707070, filling the row between the list's borders | pixel row |
| Check box | 14 × 13 px, starting 6 px from the list's left border, centered in the row | pixel extents |
| Option label | starts 25 px from the list's left border | glyph extents |
| Option list shadow | right and bottom, from #161616 outward, as for menus (THEMEDARK-025) | pixel row and column |
| Match highlight | 16 px tall in the 19 px row, as wide as the matching letters | pixel row and column |
| Message for no matches | centered across the tree, its capitals about 20 px below the box | glyph extents |
| Progress line | 2 px tall (the box's bottom two rows), 66 px long, about 15% of the box's width | pixel row |
| Pause before searching, in the product | 1 s, measured as 0.9 to 1.1 s after the last key; the same after turning an option on or off and after deleting the text; not copied (SESEARCH-030) | timed captures |
| Delay of the progress line | 0.2 s | documented |

## Edge cases

- **A match inside a match**: a matching folder with matching files shows both, each highlighted (observed).
- **The same entry under the Dependencies of several projects** is a match at every place (observed).
- **The first match is a folder**: a second Enter expands or collapses it and opens nothing (observed).
- **Very long text** in the box is searched as it is (inferred).
- **An item is deleted while it is selected in the results**: the selection follows the rule of the full tree
  (inferred).
- **Solution Explorer is closed during a search**: the search is still there when it is shown again (inferred).

## Out of scope

- "Search within file contents" (SESEARCH-072): its row is shown in red.
- Places of the search history other than the full tree and searches: in the product, Scope to This makes one too
  (public articles); it is specified with that command.
- Searching the text of files: that is Find in Files, a separate feature.
- The pending changes and open files filters of the toolbar.
- Search in additional Solution Explorer windows (New Solution Explorer View).

## Open questions

1. "Search within file contents" finds classes, methods and properties by name (it does not search the text in files).
   It is a larger piece of work than searching names. Should it come right after the search works, or later? *Answered
   (operator, 2026-12-18):* it is in the backlog; until then its row is red (SESEARCH-072).
2. After a search, Visual Studio shows three more buttons at the left of the Solution Explorer toolbar: Back, Forward
   and Home. Back and Forward switch between the last search and the full tree. Do you want them? *Answered (operator,
   2026-12-18):* yes (SETOOL-015 to SETOOL-020, SESEARCH-090 to SESEARCH-099).
3. *Answered (operator, 2026-12-18):* it depends on the length: Enter for one to three characters, one second for four or
   five, at once from six on (SESEARCH-030).
4. In the product, does a search typed over another one still replace it in the history, as a 2012 article says, and
   does typing it after Back drop the places ahead? *Answered (observed, 2026-12-19):* both are so (SESEARCH-091).
5. In the product, does Back to a search select the item chosen there before, or the first match? *Answered (observed,
   2026-12-19):* the first match. Rustide selects the item chosen before (SESEARCH-096).

The ten questions of the first version are answered: how the focused box looks (SESEARCH-007), when it filters
(SESEARCH-030), what matches (SESEARCH-035 to SESEARCH-039), how matches look (SESEARCH-040 to SESEARCH-044), no matches
(SESEARCH-045), clearing (SESEARCH-022, SESEARCH-060), what clearing restores (SESEARCH-061), the options
(SESEARCH-013, SESEARCH-017), progress (SESEARCH-068) and Down Arrow (SESEARCH-024).
