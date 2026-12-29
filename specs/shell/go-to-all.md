# Go To All

Observed in: Visual Studio 2022 (version not recorded), Windows 10, Dark theme, 100% display scale, editor zoom 90%
Observer: agent session, 2026-12-25
Sources: a sample solution of our own with two projects; public documentation of the search
(https://learn.microsoft.com/en-us/visualstudio/ide/visual-studio-search, "documented" below) and of its predecessor
(https://learn.microsoft.com/en-us/visualstudio/ide/go-to). The captures named are kept in
`plan/inspiration/observer-2026-12-25/`

## Summary

One box finds files, types, members and lines of text in the open solution by a part of their name, shows the place while
the user walks through the results, and goes there with Enter. It is the fastest way from anywhere to anywhere.

Each requirement names its source: **observed**, **documented**, **inferred** or **decision**.

## Requirements

### Opening

- **GOTOALL-001** — **Commands** (observed for the marked ones, documented for the shortcuts of the others). All open the
  same box; they differ in the filter that is on (GOTOALL-006):

  | Command | Menu row (MENUBAR-031) | Shortcut | Filter |
  |---|---|---|---|
  | `edit.go-to-all` | Go To All... | Ctrl+T and Ctrl+, (both observed) | none |
  | `edit.go-to-file` | Go To File... | Ctrl+Shift+T (observed); none in Rustide for now, see below | files |
  | `edit.go-to-type` | Go To Type... | Ctrl+1, Ctrl+T (observed) | types |
  | `edit.go-to-member` | Go To Member... | Alt+\\ | members |
  | `edit.go-to-text` | Go To Text... | Shift+Alt+F | text |
  | `edit.go-to-recent-file` | Go To Recent File... | Ctrl+1, Ctrl+R | recent-files (GOTOALL-024) |
  | `edit.go-to-symbol` | Go To Symbol... | Ctrl+1, Ctrl+S | symbols (GOTOALL-025) |

  Without a solution the commands are disabled (decision). Ctrl+Shift+T swaps words in the editor (EDITOR-111), and one
  key cannot do both, so Go To File shows no shortcut (decision, 2026-12-29).
- **GOTOALL-002** — **The box** (observed, 2026-12-25-03-20-35.png) is a window of its own over the main window, without a
  system title bar, 790 × 495 px, in the middle of the main window. It can be moved by its upper edge and resized, and
  keeps its size and place (inferred). It has the keyboard focus, in its text field, as soon as it opens. From top to
  bottom:
  1. the heading "Code Search", and at the right three buttons: preview on and off (an eye), dock as a tool window, close
     (a cross). The product has a second heading beside the first for searching its own commands; Rustide has a command
     search of its own and leaves the heading out (decision);
  2. the text field, with the button of the scope at its right end (GOTOALL-007);
  3. the filter buttons (GOTOALL-006);
  4. the results (GOTOALL-010);
  5. the preview (GOTOALL-013).
- **GOTOALL-003** — **Dock as a tool window** (documented) is a later step; until then the button is left out (decision).
- **GOTOALL-004** — **What stands in the field at the start** (observed). The word at the caret of the editor, if there is
  one (also a keyword: `void`, 2026-12-25-03-23-51.png); else what was searched last (2026-12-25-03-23-35.png). It is
  selected, so that typing replaces it, and its results are shown at once. A filter prefix that the command puts before it
  is not part of the selection. When the last search is shown again for the same word, the row that was chosen then is
  selected again (2026-12-25-03-22-32.png).
- **GOTOALL-005** — **With an empty field** (observed, 2026-12-25-03-24-24.png) the box lists "Recent files": the files of
  this solution that were open or are open, the last one first, without the active document, each with a clock as its
  icon, its name and its path; the first is selected. When there are none, a text in the middle says what can be searched.
  With a filter and nothing else, the middle says what that filter finds, in our own words (observed that there is a text
  for each filter, 2026-12-25-03-21-47.png).

### Limiting the search

- **GOTOALL-006** — **Filters** (observed). Four buttons, each with an icon, its name and its prefix: "files (f:)", "types
  (t:)", "members (m:)", "text (x:)". At most one is on; it has a border in the accent color #7160E8
  (2026-12-25-03-21-16.png).
  - A click on a button puts its prefix before the text, in place of another one, keeps the text and selects it, and
    searches again; a second click takes the prefix away (2026-12-25-03-23-25.png, 2026-12-25-03-23-28.png).
  - Typing the prefix at the start of the field does the same as the button.
  - **Ctrl+A in the field selects only what follows the prefix**, so that a new word can be typed under the same filter.
    Backspace removes the prefix like other characters (2026-12-25-03-21-47.png, 2026-12-25-03-21-51.png).
  - Without a filter all four kinds are searched.
- **GOTOALL-007** — **Scope** (observed, 2026-12-25-03-22-21.png). The button at the right end of the field shows the icon
  of the scope and opens a menu: Entire solution, Current project, Current document; a separator; Search in external
  items, which can be switched on beside them. The scope is remembered, for each filter by itself (documented). By default
  it is Entire solution without external items (observed). Rustide leaves the external items out at first (decision).
- **GOTOALL-008** — **Options for text** (observed for the buttons and their place; documented for the meaning). Only with
  the filter text, the field has three small buttons left of the scope: regular expression, whole word, match case, all
  off at the start (2026-12-25-03-22-03.png).

- **GOTOALL-024** — **The filter recent-files** (documented on the page about the predecessor: the letter r and the
  shortcut; the rest is a decision, 2026-12-29). Its prefix is `r:`. With nothing behind the prefix the box lists the
  recent files as GOTOALL-005 says; a text leaves those whose name or path matches it (GOTOALL-009), the best match first
  and of equal ones the one opened last. Nothing else is searched, and a line behind the name is not understood. The
  command starts with an empty text instead of the word at the caret, so that the list is there at once.
- **GOTOALL-025** — **The filter symbols** (documented: it finds types and members; the rest is a decision, 2026-12-29).
  Its prefix is `s:`, because the documented # begins lines that people look for, such as #region. It finds what the
  filters types and members find together, in the order of GOTOALL-010.
- **GOTOALL-026** — **No buttons for these two** (decision, 2026-12-29). The box keeps the four buttons that were observed
  (GOTOALL-006); the two filters are turned on by their commands, by typing the prefix, or by an agent. Each remembers a
  scope of its own like the others (GOTOALL-007).

### Finding

- **GOTOALL-009** — **What matches** (observed). Upper and lower case make no difference. The parts that match are bold in
  the row.

  | Typed | Finds | How |
  |---|---|---|
  | `basket` | `Basket`, its constructor, `Basket.cs`, lines with the word | the whole name, or a part of it |
  | `crop` | `Crop`, `CropRowPlanner`, `Crops.cs`, `ICrop` | the start of a name first, then a part within it |
  | `CRP` | `CropRowPlanner` | the capital letters of its words |
  | `row plan` | `PlanRows`, `CropRowPlanner` | several words: each must match, in any order |
  | `Basket.Add` | the methods `Add` of `Basket` | the part before the dot is matched with what contains the member |
  | `baskte` | `Basket` | letters that are swapped, or one that is wrong; nothing is bold then |
  | `harvest.core` | `Harvest.Core.csproj`, then the files in the folder `Harvest.Core` | a file's path; the bold part is in the path |
  | `:20` | line 20 of the active document | |
  | `program:20` | line 20 of `Program.cs` | a part of the file's name and a line |
  | `basket(12,5)` | line 12, column 5 of `Basket.cs` | as error messages write it; `file(line)` too (documented) |

  Types and members are those that the solution declares, also in files that are not open. Types of libraries are not
  found: `list` found only lines of text. Lines of text are found when they contain the text as it is typed; swapped
  letters are not looked for there (observed for `CRP`, `row plan` and `baskte`, which found no lines).
- **GOTOALL-010** — **Order** (observed). The best match first over all kinds. For the same quality of match: types, then
  members, then files, then lines of text; a name that equals the text comes before one that begins with it, and that one
  before one that contains it (2026-12-25-03-20-46.png, 2026-12-25-03-20-55.png). Lines of text always come after the rest,
  ordered by path and line. A line in which the text occurs twice has two rows, each with another occurrence in bold.
- **GOTOALL-011** — **A row** (observed) has two lines and is 42 px high:

  | Kind | First line | At the right end | Second line |
  |---|---|---|---|
  | type | icon of its kind, name | file name | "project Harvest.Core" |
  | member | icon of its kind, name with the types of its parameters, `Add(string, int)` | file name | "in Basket (project Harvest.Core)" |
  | file | icon of the file's type, name | nothing, or "ln 20", "ln 12, ch 5" | path in the solution |
  | line of text | an icon with letters, the line without its indentation | "ln 13" | path in the solution |

  Overloads have a row each. The selected row has the fill #3D3D3D and a border of 1 px, #999999; the row under the pointer
  has the fill without the border.
- **GOTOALL-012** — **While typing** (observed, and decision for the bounds). Every change searches again, and the first row
  is selected. Rows are shown as they come in, without taking the selection away from a row that the user has chosen
  (decision). The search is cancelled by the next change and when the box closes (decision; AGENTS.md rules 24 to 26).
  With no match the middle says "No results found"; when a filter is on, it says that the filter limits the results
  (observed, 2026-12-25-03-21-00.png, 2026-12-25-03-21-19.png; our own words). While the solution is still loading the box
  works with what is known and says that more may follow (decision).

### Walking through the results

- **GOTOALL-013** — **Preview** (observed). The lower part of the box, 230 px high, shows the place of the selected row: a
  heading with the icon and the name, below it an editor view with line numbers, colors, outlining, scroll bars, and the
  caret's line and column. The name is marked and its line is near the middle. **The documents behind the box do not
  change**: nothing is opened, and the active document keeps its caret. A file without a text view says that it has no
  preview (project files in the product, 2026-12-25-03-24-33.png; Rustide shows the text of every text file, decision).
  The eye switches the preview off and on; that is remembered (documented for the switch, inferred for the memory). When
  there are no results, the preview is gone and the results have the whole height.
- **GOTOALL-014** — **Keys** (observed). The keyboard stays in the text field while Down and Up move the selection by a row
  and Page Down by the rows that are in view (after Page Down the field had lost its focus border; Rustide keeps the focus
  in the field, decision). Up on the first row does nothing. The selection does not go around at the ends (observed at the
  upper end, inferred at the lower).
- **GOTOALL-015** — **Mouse** (observed). A click on a row selects it and shows its preview, and the box stays. A double
  click goes to it (2026-12-25-03-23-23.png, 2026-12-25-03-23-58.png).
- **GOTOALL-016** — **Enter** goes to the selected row (observed). The box closes and the editor has the keyboard focus. The
  file is opened in a **normal tab**, not in the preview tab (2026-12-25-03-23-00.png). The caret stands directly before the
  name, or before the matched text of a line, or at the start of the line for `:20`; nothing is selected. The line is
  brought into view as GODEF-019 says (inferred), and the jump is recorded in the navigation history (NAVHIST; inferred).
- **GOTOALL-017** — **Esc**, or the cross, closes the box; the editor has the focus again, with its caret where it was
  (observed, 2026-12-25-03-22-33.png). A click outside the box closes it too (decision).

### Settings, automation

- **GOTOALL-018** — **Settings** (decision). What the box remembers is kept as settings of the user: preview on or off, the
  scope of each filter, the three options for text. The product has no page of options for them that we know of; its older
  form had three (preview tab, details, place of the window; https://learn.microsoft.com/en-us/visualstudio/ide/go-to),
  which this box does not need.
- **GOTOALL-019** — **State and commands** (decision). The state gives the text, the filter, the scope, the rows with kind,
  name, place and which is selected, long lists in parts
  ([reading-long-state.md](reading-long-state.md)), and whether the search is still going on. The commands of GOTOALL-001
  take the text as an argument; others choose a row and go to it. An agent can so find a type by name without the box being
  drawn.
- **GOTOALL-020** — **One box, used by one at a time** (decision, 2026-12-29). A person and the agents share one box. While a
  person has it open, a command of an agent that would change it is refused, so that nobody's typing is disturbed; reading
  its state is always possible. A command of an agent works without a window being drawn, and what it left is replaced when a
  person opens the box.
- **GOTOALL-021** — **What an agent may read** (decision, 2026-12-29; AGENTS.md rule 63). Files outside the folders that are open
  to an agent are not among the rows, their number, the names of projects or the preview that it reads, whoever searched. Where
  something was held back, the state says so, and does not say whether there are more rows. A word that was taken from a
  document which the agent may not read is not told either.
- **GOTOALL-022** — **Where the names come from** (decision, 2026-12-29). The language host lists the types and members that the
  source files of the solution declare, by their syntax alone, so without waiting for a build or for the meaning of the code. It
  tells them in batches, holds back while the frontend has not taken those before, and can be cancelled. The list has a
  revision: who names the revision it has is told only the files that changed since. Rustide keeps the list, brings it up
  to date when the box opens and when the code changes while it is open, and searches in it itself, so that no key waits
  for the language host.
- **GOTOALL-023** — **Closed files and open ones** (decision, 2026-12-29). Lines of text are searched in the open documents as
  they are, saved or not, and in the other files as they are on disk. Binary files, hidden files and files on another
  computer are passed over, as in [../search/find-in-files.md](../search/find-in-files.md).

## Measurements

Screen pixels at 100%, from 2026-12-25-03-20-46.png.

| Item | Value |
|---|---|
| Box | 790 × 495 px with a border of 1 px, #3D3D3D; fill #242424 |
| Heading row | 30 px, fill #2E2E2E |
| Text field | 776 × 22 px, fill #1F1F1F, border #999999 while it has the focus |
| Row of a result | 42 px |
| Results with the preview on | 4 rows, from y 93 to 264 of the box |
| Preview | text from y 290, fill #1E1E1E; bottom bar 15 px, #2E2E2E |

## Edge cases

- **A file that was deleted or renamed** since the search: going to it says so in the status bar, and the box stays open
  (decision).
- **Very many results**: at most 1,000 rows are kept, and the last row says that there are more (decision).
- **Generated files** below `obj` are not found (inferred: none appeared).

## Out of scope

- Searching commands, options and menus.
- Suggestions made by an assistant service.
- Searching and replacing in files with a list that stays: [../search/find-in-files.md](../search/find-in-files.md).

## Open questions

1. Is the word at the caret taken when the caret stands in it only, or also directly behind it? Default: both.
   **Observed 2026-12-27:** also directly behind it: with the caret at the end of the line `namespace Orchard` the field
   held "Orchard", selected, with its results (2026-12-27-09-31-36.png, kept in
   `plan/inspiration/observer-2026-12-27/`).
2. Does Go To Line... (Ctrl+G) lead here too? No: it has its own small dialog
   ([../editor/go-to-line.md](../editor/go-to-line.md)); `:20` is a second way.
3. Does the box remember its size and place? Default: yes.
4. What does the box say while the solution is still being read?
   **Observed 2026-12-27:** some seconds after the solution was opened, "Incomplete results" with a blue information
   icon stood at the right end of the row of filters, over results that were already usable (2026-12-27-09-24-08.png).
   Some minutes later it was gone. A file without a preview, here a project file, has its name and one sentence in the
   middle of the preview (2026-12-27-09-31-36.png).
