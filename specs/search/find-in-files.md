# Find in Files

Observed in: Visual Studio 2022 (version not recorded), Windows 10, Dark theme, 100% display scaling
Observer: agent session, 2026-12-19, on a small solution of our own; a second one on the same day from seven
operator-provided captures of the window and its results (not kept in the repository); a third one, 2026-12-20, in the
product with our own sample files
Sources: https://learn.microsoft.com/en-us/visualstudio/ide/find-in-files (page dated 2026-10-08: scopes, file types,
results as they are found, kept results, cancelling); operator-provided captures of the options pages
([../options/pages/environment.md](../options/pages/environment.md))

## Summary

Find in Files searches the text of many files at once: those of the solution, of a project, of folders or of the open
documents. The matching lines are listed in a window of their own, from which the user goes to each place. The same
window replaces text in all of them. Users reach for it when they look for a text rather than for a class or a file by
name.

Requirements are marked **observed**, **public documentation**, **inferred** or **decision** (Rustide's own choice).
Examples use the solution `Shop`.

## Stages

| Stage | Name | What the user can do after it |
|---|---|---|
| 1 | Find | search the solution, see the matches as they come, go to each one, cancel |
| 2 | Narrow down | file types, folders, regular expressions with help, keep results, filter and group them |
| 3 | Replace | replace text in files, one by one or all, and take it back |

## Requirements

### The window

- **FINDFILES-001** (stage 1) — **Edit > Find and Replace > Find in Files** and Ctrl+Shift+F open a tool window titled
  "Find and Replace"; **Replace in Files** and Ctrl+Shift+H open the same window on its other page (observed). It floats
  by default, 538 × 569 px, and can be docked like any tool window (observed for the floating one).
- **FINDFILES-002** (stage 1; page 2 stage 3) — Below the title bar are two pages, "Find in Files" and "Replace in
  Files", with a line under the chosen one; both share text and settings (observed).
- **FINDFILES-003** (stage 1, or the stage in the table) — **The controls**, from top to bottom (observed):

  | Control | Kind | Default | Stage |
  |---|---|---|---|
  | the search text, hint "Find" | box with a list of earlier texts, the last 20 (public documentation) | | 1 |
  | the new text, hint "Replace", on the second page only | box with a list | | 3 |
  | Match case | check box | off | 1 |
  | Match whole word | check box | off | 1 |
  | Use regular expressions | check box | off | 1 |
  | Preserve case, on the second page only | check box | off | 3 |
  | Look in | box with a list, and a button "..." | Entire solution | 1; "..." 2 |
  | Include external items | check box, indented | off | 2 |
  | Include miscellaneous files | check box, indented | on | 2 |
  | File types | box with a list | `!*\bin\*;!*\obj\*;!*\.*\*` | 2 |
  | Append Results, with a list of the open result windows below it | check box | off | 2 |

  Values seen may be the operator's own choices, so the defaults are inferred.
- **FINDFILES-004** (stage 1) — **Buttons.** On the first page Find Previous, Find Next and Skip File, and below them
  Find All, the default button; on the second page Find Next is the default button and Replace Next and Replace All
  stand in the last row (observed). All are disabled while the search text is empty (observed).
- **FINDFILES-005** (stage 1) — **Opening.** The search text is the selected text or the word at the caret, if there is
  one, or else the last text, and it is selected, so that typing replaces it. The focus is in the box (observed,
  2026-12-20).
- **FINDFILES-006** (stage 1) — **Enter** does what the default button does (observed, 2026-12-20). **Esc** closes an open list
  first and the window the next time (decision; in the product Esc with an open list closed the window, observed). Find
  All closes the window too, unless it is docked (observed for the floating one).
- **FINDFILES-007** (stage 1) — All choices and the earlier texts are kept for the next time, also over a restart
  (ADR 0004; observed within a session).

### What is searched

- **FINDFILES-010** (stage 1) — **Look in** offers (observed):
  - Entire solution: every file of every project and solution folder;
  - Current project: the project of the active document;
  - Current directory, with the path in parentheses: the active document's folder and those below it;
  - All open documents;
  - Current document.

  With "..." the user chooses folders, also outside the solution; several are separated by ";" (public documentation).
  Under the box stand only the check boxes that fit the choice, and what follows moves up or down (observed, 2026-12-20):
  Include external items and Include miscellaneous files for Entire solution, the first one alone for Current project,
  **Include subfolders**, on by default, for Current directory and for folders, and none for All open documents. For
  **Current document** there are three round buttons instead, of which one is chosen: "Entire document", at first,
  "Current selection" and "Current block (...)" with the label of QUICKFIND-038; File types is not there then.
- **FINDFILES-011** (stage 1) — **Open documents are searched as they are in the editor**, with unsaved changes; others
  as they are on disk (inferred).
- **FINDFILES-012** (stage 1) — **Left out**: folders that are hidden or belong to the system (public documentation),
  binary files (inferred), and what File types excludes.
- **FINDFILES-013** (stage 2) — **File types** takes patterns such as `*.cs;*.razor`, separated by ";". A pattern with
  "!" before it leaves files out, and one with a folder in it is compared with the path (observed for the form of the
  default; public documentation; FINDFILES-070). An empty box means all files.
- **FINDFILES-019** (stage 2) — **The list of File types** held these three rows on one capture (observed): the default,
  a set for C# and web projects and one for C++:

  ```text
  !*\bin\*;!*\obj\*;!*\.*\*
  *.cs;*.vb;*.resx;*.xsd;*.wsdl;*.htm;*.html;*.aspx;*.ascx;*.asmx;*.svc;*.asax;*.config;*.asp;*.asa;*.cshtml;*.vbhtml;*.razor;*.css;*.xml
  *.ixx;*.cppm;*.c;*.cpp;*.cxx;*.cc;*.tli;*.tlh;*.h;*.hh;*.hpp;*.hxx;*.hh;*.inl;*.ipp;*.rc;*.resx;*.idl;*.asm;*.inc
  ```

  The row of the present choice is highlighted. Texts the user typed join the list as in the other boxes (inferred).
- **FINDFILES-014** (stage 2) — **Include external items** also searches files that C++ projects refer to
  outside the project; it waits for C++ (public documentation). **Include miscellaneous files** also searches open
  documents that belong to no project (public documentation).
- **FINDFILES-015** (stage 1) — **Regular expressions** follow .NET's syntax, which the product documents. A multi-line
  match counts at the line where it begins (inferred). An engine with a guaranteed run time may be used if it names what
  it does not support (decision).
- **FINDFILES-016** (stage 2) — While regular expressions are on, a button "(a)+" at the right of each box opens a list
  of useful expressions, each with a short explanation in our own words; choosing one inserts it at the caret (observed
  for the list and for text that replaces the selection, 2026-12-20).
- **FINDFILES-017** (stage 1) — **An expression that is not valid** gets the look of a wrong field, and a line under the
  box says what is wrong; the buttons are disabled (decision; the product shows a message box after Find All, observed).

- **FINDFILES-018** (stage 1) — **What counts as searched** (decision, 2026-12-19):
  - Project and solution files are not part of "Entire solution" and "Current project"; in "Current directory" they are
    searched like any other file.
  - The default file types are compared with the path below the searched folder, so a solution that lies in a folder
    named `bin` or `.work` is searched. Of a file that a project names outside that folder, only the name is compared.
  - Links to folders are not followed, so each file is found once.
  - A file that cannot be read, or whose text does not fit its encoding, counts as unread, with the reason; binary files
    are left out without a word. A file of any size is searched.
  - A file that a project names on another computer than the solution's is not touched and counts as unread. What counts
    is the path as it is written; it is looked at before anything is opened or a link is followed.

### Searching

- **FINDFILES-020** (stage 1) — **Find All** runs in the background. Results appear while it goes on, in the order of
  the files (public documentation). Typing and all other windows stay usable (AGENTS.md rules 24 and 46).
- **FINDFILES-021** (stage 1) — **Stop** is a red cross in the results window, enabled only during a search, with
  Alt+F3, S (observed); Ctrl+Break does the same (public documentation). What was found so far stays, and the last line
  says that the search was stopped (decision; the product puts one word for it before the numbers, observed, 2026-12-20).
  While a build runs too, Ctrl+Break stops the search if the focus is in
  the results or in the window "Find and Replace", and the build otherwise (decision, 2026-12-19).
- **FINDFILES-022** (stage 1) — A new search stops the one that writes into the same window (inferred).
- **FINDFILES-023** (stage 1) — **Find Next and Find Previous** go to the next match in the files that are searched, one
  at a time, opening them, with the match selected; Skip File goes to the first match in the next file (inferred). After
  the last match the search begins again, and the status bar says so (inferred).

### The results

- **FINDFILES-030** (stage 1) — Results show in a tool window at the bottom titled `Find "text"`, or
  `Replace "old" with "new"` (observed). The next search uses the same window unless its results are kept (observed).
- **FINDFILES-031** (stage 1) — From top to bottom (observed): a toolbar; a line that repeats the search with its
  options; the list; and a last line with the numbers, such as "Matching lines: 6  Matching files: 2  Total files
  searched: 9", after a replacement also the number of replacements. A search without matches has an empty list, zeros for
  the first two numbers, and no message (observed). After Find All the list has the focus (observed). The line that
  repeats the search is, for example, `Find all "Total", Match case, Entire solution`, with the options that are on; for
  folders it says "Subfolders" if they are included, and the folders in quotes (observed). Numbers have no separators
  (decision, 2026-12-19).

  **While a search runs** (observed, 2026-12-20) a thin line between the line that repeats the search and the headings has
  a part in the accent color that moves, and the last line is empty, as how long it takes is not known. In Rustide it goes
  from left to right and back, without a pause until the very end of the search, and the same line runs along the lower
  edge of the window "Find and Replace" (operator, 2026-12-20). The numbers come at the end. Results show as they are found. In the product they stand in one flat
  list until the end and are grouped then; Rustide groups them from the start, so that none moves (FINDFILES-041,
  decision). While results are appended, the last line keeps the numbers of the search before.
- **FINDFILES-032** (stage 1, or the stage in the table) — **Toolbar** (observed, names are the tooltips). "|" marks a
  separator after the row:

  | Control | Icon | Shortcut | Stage |
  |---|---|---|---|
  | All Files ▾: All Files, Current Document, Changed Documents, Open Documents \| | none | | 2 |
  | Copy \| | two pages | Ctrl+C | 1 |
  | Previous match | list with an arrow to the left | Shift+F8 | 1 |
  | Next match \| | list with an arrow to the right | F8 | 1 |
  | Clear All Filters \| | a filter list | | 2 |
  | Group by ▾: Path only, Path then File, No Grouping \| | none | | 2 |
  | Stop | red cross | Alt+F3, S | 1 |
  | Refresh | round arrow, blue | | 1 |
  | Keep Results | padlock, with its name | | 2 |
  | List View \| | list, with its name | | 2 |
  | Modify Find | pencil, with its name | | 1 |

  At the right end is a search box for the results, "Search Find Results" (observed), stage 2. Refresh and Modify Find
  are always there (decision, 2026-12-20; the product leaves them out after Find All of Quick Find and after appending,
  observed, but both are useful there too).
- **FINDFILES-033** (stage 1) — **The list** has the columns Code, File, Line and Col (observed). By default it is
  grouped by path and file: first the folder all matches share, then the folders below it, then the files, each in bold
  with its number of matching lines (observed). A row shows the matching line without the spaces at its beginning; all
  matches in it have a blue fill; Line and Col are those of the first one (observed). A line with two matches is one row
  (observed).
- **FINDFILES-034** (stage 1) — **Going to a match**: a click on a row, or moving the selection with the keyboard, shows
  the file with the caret at the match and leaves the focus in the list; a double click or Enter also moves the focus
  into the document (observed for the clicks). Files open in the preview tab, and a double click or Enter makes it an ordinary one
  (observed, 2026-12-20). A results window that is not
  pinned slides in again then, since it has lost the focus; after a single click it stays out (operator, 2026-12-19, for
  the double click).
  A group row opens nothing (decision, 2026-12-20; in the product it opens the first file below it).
  **Copy** writes one line for each selected row, in the form of FINDFILES-036, and is disabled while no row with a
  result is selected (decision, 2026-12-19). The results window is closed until the first search, and Reset Window
  Layout closes it again; the results stay (decision, 2026-12-19).
- **FINDFILES-035** (stage 1) — **F8 and Shift+F8** go to the next and previous row, wherever the focus is, and begin
  again at the other end (observed for F8). They belong to the list that was used last: results, Error List or Output
  (inferred).
- **FINDFILES-036** (stage 2) — **List View** shows the same as plain text in the Output window's font, one line each,
  as `C:\Projects\Shop\Cart.cs(16):public int Total()`; Group by is disabled then (observed). The line that repeats the
  search is the first line of that text. It scrolls to the side with a scroll bar, so no line is cut off, and the chosen
  row has the fill of a selection behind its text only. A click, the arrow keys and Enter do the same as in the list
  (FINDFILES-034; observed, 2026-12-20).
- **FINDFILES-037** (stage 2) — **Keep Results** makes the next search open a window of its own; up to five are kept
  (public documentation). With **Append Results** the matches are added to the chosen window (observed for the control).
- **FINDFILES-038** (stage 1) — **Refresh** runs the same search again; **Modify Find** opens the window with the
  search's text and options (observed for the text).
- **FINDFILES-039** (stage 1) — **After an edit** in an open document the rows of that document keep pointing at their
  line (inferred). The list is not searched again by itself. When lines with results are deleted and the deletion is
  undone, each row points at its own line again (decision, 2026-12-20).
- **FINDFILES-040** (stage 2) — **Context menu** of the list (observed): Show Columns ▸, Grouping ▸, Lock column widths;
  Copy (Ctrl+C); Go To Previous Location (Shift+F8), Go To Next Location (F8). Ctrl+C copies the selected rows. In List
  View the first two are not there, and Copy is not there while no row is selected. The headings have the same menu
  (observed, 2026-12-20). Shift+F10 and the menu key open it too (CTXMENU-010).

- **FINDFILES-041** (stage 1) — **Results in detail** (decision, 2026-12-19):
  - A result is one line of a file, however many matches it has; a match over several lines belongs to the first. An empty
    match counts too. Columns count as in the Error List.
  - The order is that of the paths, compared folder by folder without regard to upper and lower case, and a result that
    shows never moves. Where `Docs` and `docs` are two folders, all files of one come before those of the other. Two names
    are the same only if the disk takes them for the same: `ß` and `ẞ` are different letters (decision, 2026-12-20).
  - At most 100,000 results are kept; the search goes on counting, and the last line says that some are left out. At most
    1,000 unread files are named. Of a long line, the part around the first match is shown, up to 10,000 characters.
  - Closing the solution ends the search and empties the results.
  - Refresh searches the same place again: the document, its folder or its project, not those of the document that is
    active by then.

### Narrowing down in detail

All of this is decision, 2026-12-19, except where marked.

- **FINDFILES-070** (stage 2) — **File types** (FINDFILES-013).
  - `*` is any number of characters, also across folders, and `?` is one. Capitals do not matter, `/` is the same as `\`, and
    spaces around a pattern and empty pieces count for nothing. A file is searched if it fits one of the patterns without
    "!", or there are none, and none of those with "!". `*.*` means every file, also one without an extension (decision,
    2026-12-20).
  - A pattern is compared with the file's name, and one with a folder in it with the path from the searched folder on,
    with a `\` in front, so that `!*\bin\*` leaves out a `bin` right in that folder, but not a whole solution that lies in
    a folder called `bin`. One that begins with a drive or `\\` is compared with the whole path.
  - Current document ignores them; all other places follow them. Hidden and system folders stay left out (FINDFILES-012).
  - The list has the last 20 texts that were searched with, the latest first, and then always the three rows of
    FINDFILES-019. The line that repeats the search names them at its end when they are not the default, and an empty box
    as "All files".
  - For Current project the searched folder is the project's own, and for the other places of a solution the solution's.
- **FINDFILES-071** (stage 2) — **Include miscellaneous files** counts for Entire solution only and is not there for other
  places (observed, 2026-12-20). Include external items stays not implemented until C++ comes.
- **FINDFILES-072** (stage 2) — **Filters and grouping** change only what is shown; the last line keeps the numbers of the
  search. Group rows count what is shown, and F8 and Copy go by it. Changed documents are the open ones with unsaved
  changes, and the rows follow when that or the active document changes. The search box looks in the code and the path
  while one types, without regard to capitals, and Esc empties it. A new search begins without filters; the grouping
  stays, also over a restart. Clear All Filters is enabled while something is filtered and empties the search box too; a
  text in the search box alone does not enable it (observed, 2026-12-20).
  Refresh keeps the filters. An agent can go to a result that is hidden, because the state still has it. After Esc the
  search box keeps the focus, and a second Esc goes back to the list. Folders keep their rows as long as something below
  them is shown.
  The search box takes up to 1,000 characters and refuses more with the reason. When the filters hide the result that
  was selected last, F8 begins at the first one shown. The state `find-in-files.results-window` has `openList`:
  `filter`, `grouping` or null.
- **FINDFILES-073** (stage 2) — **Keeping and appending.** Keep Results belongs to one window; up to five are kept and the
  next search uses another one, in which the button is disabled while there are five. What is kept is never overwritten,
  and closing its window gives it up. The commands act on the results window that was used last. Append Results is
  disabled without a results window; its list then reads "New Window" (observed, 2026-12-20). New results come behind those
  that are there, a line that is there already with the same text is not listed twice, and Refresh runs all searches of that window again
  (decision, kept on 2026-12-20: the product sorts them in, lists such a line twice, and has no Refresh then).
  - Refresh in a kept window renews that window. Replace All uses another window too when the results are kept. A kept
    window can always be given up, also while there are five.
  - After appending, the title and the line that repeats the search are those of the latest one, the filters stay, and the
    last line counts what is listed, without duplicates (decision; in the product the first search stays named, observed,
    2026-12-20). Results can be appended to a window whose results are kept. Append Results stays on for the next search
    (observed) and is off again after a restart (decision).
  - The list below Append Results has one row for each results window, with the text that was searched for; the one used
    last is chosen (observed, 2026-12-20).
  - Kept windows keep their results when the window layout is reset. Closing a window gives its results up, also when they
    were not kept; when the navigation history shows it again, it is empty.
  - **The buttons of each window show what that window can do**, also while another one was used last, and one click on them
    is enough.
  - The numbers of searched and unread files are those of the latest search, also after appending. Results that are appended
    to those of a replacement leave the new texts in the list, but its number of replacements is not shown any more.
  - The window that was chosen for appending is forgotten when it is closed. Without `appendResults`, `appendWindow` has no
    effect.
  - Find All takes `appendResults` and `appendWindow`, the number of the window, by default the one that was used last.
    `find-in-files.results-windows` is `{ windows: [{ window, toolWindow, title, isKept, isUsedLast, toolbar }] }`, where
    `toolbar` is that of `find-in-files.results-window` for each window, since a person sees all of them at once (AGENTS.md
    rule 61). The other states of the results show the window that was used last.
- **FINDFILES-074** (stage 2) — **List View** shows the lines that Copy writes, and everything else works as in the list. It is
  kept over a restart. **Context menu** (observed, 2026-12-20, where nothing else is said): Show Columns has the columns
  Code, File, Line, Column, Path and Extension with check marks; the first four are on at first, and each can be hidden,
  Code too. Path has the folder of the file and stands behind Col. Grouping has Path, File and Extension with check
  marks. With Lock column widths they cannot be dragged; all of this is kept (decision). A right click selects the row
  under the pointer without going there.
  - List View is one setting for all results windows and has no headings. Its rows in the state have the whole line as
    `text`. While it is on, Show Columns is not in the menu, and a grouping that is chosen then shows
    afterwards.
  - The commands are `find-in-files.toggle-column` with `column` (`code`, `file`, `line`, `column`, `path` or `extension`) and
    `find-in-files.lock-column-widths`. Dragging a heading moves its column (asked for by the operator, 2026-12-24), as
    [../shell/list-columns.md](../shell/list-columns.md) says for every list (LISTCOL-002 to LISTCOL-012), with the commands
    `find-in-files.move-column` and `find-in-files.set-column-width`. Like the other two they cannot be used in List View.
    Widths that were dragged and the order are kept over a restart too. A right click on one of
    several selected rows keeps them all selected, as in the Error List. The line between two headings reacts 2 px beside
    it too. Dragging it changes only the column at its left; those at its right keep their widths and move along, and room may
    stay free behind the last one. File gets no narrower than 100 px and Line no narrower than its 35 px (observed,
    2026-12-20).
  - The right click selects through `find-in-files.go-to-result` with `onlySelect`, which opens nothing (decision).
  - A line that is too long for List View is reached by scrolling to the side (FINDFILES-036).
- **FINDFILES-075** (stage 2) — **The list of expressions** (FINDFILES-016), shown while regular expressions are on. A click
  puts the text at the caret or in place of the selection (the product puts it at the end when nothing is selected, and
  its button keeps the focus, observed, 2026-12-20; the caret is our decision):

  | Text | What it finds |
  |---|---|
  | `.` | any one character |
  | `.*` | any number of characters, as many as possible |
  | `.*?` | any number of characters, as few as possible |
  | `\w+` | a word |
  | `\d+` | a number |
  | `\s` | a space, a tab or a line end |
  | `^` | the beginning of a line |
  | `$` | the end of a line |
  | `\b` | the edge of a word |
  | `\r?\n` | a line end |
  | `[abc]` | one of these characters |
  | `[^abc]` | any character but these |
  | `a\|b` | the one or the other |
  | `(x)` | a group, which is `$1` in the new text |
  | `(?<name>x)` | a group with a name, which is `${name}` in the new text |
  | `\` | the next character as it is, as in `\.` |

  The list at the new text has `$1`, `${name}`, `$0` for the whole match, `$$` for a dollar sign, `\n` and `\t`.

  The product's list (observed, 2026-12-20) opens at the right of its button, with the text at the left and the explanation
  at the right of each row. Thin lines divide it into five parts: single characters and sets, repeating, places in a word
  and a line, groups and references to them, and three ready ones for a text in quotes, a hexadecimal number and a number
  with or without decimals; the last row opens a help page. At the new text it has five rows and the help page. Our rows
  are chosen by ourselves (decision).

  Each row also says in words what its text does. Afterwards the caret is behind the text that was put in, in the box, and
  one Undo takes it back. In the state the two buttons are the controls `textExpressions` and `newTextExpressions`,
  `openList` uses the same names, and `expressions` has the rows of the open list as `{ text, explanation }`, or null.
- **FINDFILES-081** (stage 2) — **Folders in the box, in detail** (decision, 2026-12-19):
  - The box takes whole paths, separated by ";"; spaces around them and empty pieces do not count. A path with a ";" in it
    stands in double quotes. Relative paths, and folders mixed with a place such as "Entire solution", are refused at
    once. A folder that is missing, or is a file, refuses the whole search and is named. The product refuses neither
    (observed, 2026-12-20): a missing folder finds nothing in zero files, beside another one it is left out, both without
    a word, and a relative path counts from a folder that the user does not see. Rustide says it (AGENTS.md rule 30).
  - A folder that was named is searched even if the file types of another one would leave it out, as in `A;A\bin`. Each file
    is searched once. Two names for one folder, through a link, count as two.
  - The dialog chooses one folder at a time. The first one takes the place of a place, the others are added; one that is
    in the box already changes nothing, and neither does Cancel.
  - The folders that were searched last stand after the five places, the latest first, at most 20, under the setting
    `find-in-files.earlier-folders`. Those that an agent names do not join them.
  - An agent that names a folder it may not search gets the same answer whether that folder exists or not.
- **FINDFILES-082** (stage 2) — **Typing into Look in** (the first three points observed, 2026-12-20; the rest decision):
  - Look in is a box with a text: paths can be typed, changed and deleted in it. When it shows a place, the text is the
    label of that place. A click into the box selects the text as a whole and opens the list at once.
  - While one types, the first row of the list that begins with the typed text completes it: the rest is put in and
    selected, with the capitals of that row, and the row is marked. The list stays open. It is as wide as its longest row.
  - The earlier folders stand in it as they were searched, several in one row with ";". A text that is no place is taken as
    folders, and Include subfolders shows at once. While the box is empty, all buttons that search are disabled and Enter
    does nothing.
  - The label of a place, in any case and without the path behind "Current directory", stands for that place. Everything
    else is taken as folders.
  - A text that is neither has the look and the line of FINDFILES-017, and the buttons are disabled. Whether a folder exists
    is not asked while typing, only when the search begins. An empty box is refused in the same way.
  - What is typed is the choice for the next search at once, as with File types. The state `find-in-files.window` keeps
    `lookIn` with the name of the place or the paths, and gets `lookInText` with the text in the box.
  - The typed part takes the capitals of the row as well. Enter with the list open and no row marked searches, as without
    the list (decision, 2026-12-20).
- **FINDFILES-083** (stage 2) — **A search that was refused before it began** says "Nothing was searched." behind the numbers,
  not that it was stopped; the status bar has the reason. The reason goes with the next search, step or replacement that
  begins, and the status bar is as it was before any message. What somebody else has written there since stays (decision,
  2026-12-20).
- **FINDFILES-084** (stage 2) — **Tab in an open list.** In the list of a box of the window Find and Replace, Tab takes the
  present row, closes the list and goes to the next control (observed for Look in, 2026-12-20). Shift+Tab does the same
  backwards (inferred). In a menu, in the list of expressions and in the lists of Quick Find both do nothing while it is
  open (decision, 2026-12-20).
- **FINDFILES-085** (stage 2) — **When the operating system's dialog cannot be opened**, for example because a Linux desktop has
  none for programs, the status bar says so and why. That holds for the dialog of "..." and for those of File > Open
  alike; nothing else changes (decision, 2026-12-20; AGENTS.md rule 30).
- **FINDFILES-076** (stage 2) — **Folders.** "..." opens the operating system's dialog for folders and adds the chosen one to
  those in the box, separated by ";"; the box shows them at once (observed, 2026-12-20). It is for the user only. Each is searched with
  everything below it, unless Include subfolders is off (FINDFILES-010). One that is
  named twice or lies in another is searched once, and one that does not exist is refused by name. Agents may name only
  folders that they were given. The folders used last are in the list of Look in.
- **FINDFILES-077** (stage 2) — **Messages and focus.** The settings of Quick Find for messages and for filling the search
  text hold here too (QUICKFIND-040). After Find All the list has the focus, also when it is empty, without a selected
  row; Down selects the first row, which is a folder in the grouped list. Refresh by the user does the same. An agent's search moves no focus.
- **FINDFILES-078** (stage 2) — **Names.** Choices, arguments and state: `fileTypes`, `includeMiscellaneousFiles`,
  `earlierFileTypes`. `find-in-files.filter-results` takes `filter` (`all-files`, `current-document`, `changed-documents`,
  `open-documents`), `find-in-files.group-by` takes `grouping` (`path`, `path-then-file`, `none`),
  `find-in-files.search-results` takes `text`, `find-in-files.show-results` takes `window` (1 to 6). The state
  `find-in-files.results-windows` lists the windows; that of a window has `filter`, `grouping` and `searchText`. Settings:
  `find-in-files.file-types`, `find-in-files.earlier-file-types`, `find-in-files.include-miscellaneous-files`,
  `find-in-files.group-by`, `find-in-files.list-view`, `find-in-files.keep-results-by-default`.
- **FINDFILES-079** (stage 2) — **The window with the keyboard.** Tab goes to the next control and Shift+Tab to the one before,
  in the order in which they are shown, and from the last to the first. Controls that are disabled or not implemented are
  passed over. The names of the two pages are controls too. Space switches a check box, presses a button and chooses a
  page. Enter presses the button or chooses the page that has the focus, and anywhere else it presses the default
  button, as in the options window. The state `find-in-files.window` has `focusedControl`, the `id` of the entry in
  `controls` that has the focus, or null. A click on a control that is disabled or not implemented leaves the focus where
  it is, and a box that is reached with Tab has its text selected. Arrow down in the search text, the new text, Look in
  and File types opens the list, as QUICKFIND-056 says, and so does Alt+Arrow down, in every box that has a list
  (decision, 2026-12-20). The control with the focus has the outline of THEMEDARK-245. A tab character is looked for with
  `\t` in a regular expression.
- **FINDFILES-087** (stage 2) — **Choices for each place, in detail** (decision, 2026-12-20):
  - Include subfolders is `includeSubfolders` as argument, choice and state, with the setting
    `find-in-files.include-subfolders`, and kept over a restart. The part of the document is `documentPart` with
    `entire-document`, `current-selection` and `current-block`; after a restart it is the entire document. In `controls` the
    three are of the kind `radioButton`. Agents may use all of them, since the argument only names a part of a document
    that they can read.
  - Without a selection, or without a block at the caret, that round button is disabled, the latter with the label "Current
    block", a command that names it is refused with the reason, and one that was chosen counts as the entire document.
  - The steps of Find Next stay in the selection that was there, as in QUICKFIND-034, until the user selects something else.
  - When a list closes because its box is gone, as that of the new text on the page Find in Files, the search text gets the
    focus.
  - The line that repeats the search has "Subfolders" before the folders, which are each in quotes with ";" between them,
    and before the name of the current directory. A part of the document is named by its label; the entire document is
    "Current document".
- **FINDFILES-088** (stage 2) — **The list, in detail** (decision, 2026-12-20):
  - The moving line and the empty last line are there for a running Replace All too. `summary` is "" meanwhile.
  - In List View the line that repeats the search is a row of the kind `search`, without an id. It cannot be selected or
    copied, and does not stand above the list as well.
  - **Grouping** (observed, 2026-12-20) can have the levels Path, File and Extension in every combination, also none
    (not seen with File as the outermost), each switched on and off by its row in the context menu. They stand inside
    each other in the order in which they were switched on, so a new one is always the innermost. The rows of the menu
    show that order: first the levels that are on, from the outermost to the innermost, and then the others.
  - The box of the toolbar shows every combination: "Extension only", "Extension then File", "Extension, File then Path",
    and "No Grouping". Its list begins with its three entries; each other combination that was used joins them at the end
    and stays until the results window is closed (observed, 2026-12-20).
  - The command is `find-in-files.toggle-grouping` with `level` (`path`, `extension`, `file`). `grouping` joins the names
    with "-then-" in the order of the levels, as in `path-then-file` or `extension-then-file-then-path`, and is `none`
    without one (decision). `find-in-files.group-by` and its setting take every such combination too, and refuse an
    unknown level, a level that is there twice, and no argument (decision, 2026-12-20).
  - A group row of extensions unites those that differ only in capitals. The row for files without an extension has no name,
    only its number, and stands first. Folders are written without a separator at their end. Path inside of another level names the whole folder (observed, 2026-12-20).
  - Extension shows ".cs" as the file has it, and nothing for a file without one (observed). Every column can be
    hidden, the last one too; the empty row of headings still has its menu. No column but File gets narrower than 35 px.
    When the columns do not fit, the list scrolls to the side.
- **FINDFILES-089** (stage 2) — **The filters of the columns, in detail** (decision, 2026-12-20):
  - `find-in-files.filter-column` has `column`, `value` (all values when left out) and `isShown`, for agents too.
    `find-in-files.show-column-filter` with `column` opens the list, for the user only. The state of the results window has
    `columnFilters`, the columns that are filtered, and `columnFilter`, the open list as `{ column, rows }` or null.
  - Only File, Path and Extension have a filter; Code, Line and Col have no icon (observed, 2026-12-20).
  - Only a click on the icon opens the list; a click on the rest of the heading sorts (FINDFILES-090). (Select All)
    unchecks all values while some or (inferred) all are checked, and checks all while none is; while some are, its box
    has a filled square. The list stays open after a check box (observed, 2026-12-20) and closes with Esc, a click
    elsewhere and Clear Filter. The icon of Clear Filter has a red part while the column is filtered, and so has Clear
    All Filters in the toolbar, which has a frame then (observed).
  - The values and their numbers are those of all results of the window, also while another column or the search box hides
    some (observed, 2026-12-20): by the alphabet, capitals aside, an empty one first; for File by the whole path. Extensions
    that differ only in capitals are one value. A value that comes later is shown, since only unchecked ones are hidden.
  - An empty Extension reads "<blank>" in the list (observed, 2026-12-20); as `value` it is "". The command needs
    `isShown`, and refuses a value that no result has and a column that does not exist. The list of a hidden column cannot
    be opened. After Esc the heading has the focus, with a dotted outline, and Down goes from it into the list of results
    (observed, 2026-12-20): to the first result that is shown when none was selected, and otherwise as Down does in the
    list (decision). After Clear Filter and a click on no other control the heading has it too (decision).
  - The filter of a column that is hidden stays. The icon stays visible while its column is filtered. Clear All Filters
    takes these filters back too.
- **FINDFILES-090** (stage 2) — **Sorting by a column** (observed, 2026-12-20). A click on a heading sorts by that column
  upwards, a second one downwards, and a third one puts the order of the search back. Behind the name stands a small
  triangle, which points up or down. Only one column sorts at a time. Texts are compared without regard to capitals and
  Line by number; equal rows keep their order. With groups, only the rows inside each group are sorted, and the group rows
  keep their places. The sorting stays for the next search in the same window.
  - The command is `find-in-files.sort-results` with `column` and `direction` (`up`, `down`, `none`), for agents too; a
    click on a heading runs it. The state of the results window has `sorting` as `{ column, direction }` or null
    (decision, 2026-12-20).
  - Every column can be sorted, Col by number like Line. F8, Shift+F8 and Copy go by the order that is shown. A new
    results window begins without sorting, the sorting of a hidden column goes on, and List View keeps the order of the
    search. Results that arrive while a sorted search runs go to their places, and the selected result stays selected
    (decision, 2026-12-20).
  - File sorts by the name that the column shows. `column` can be left out with `none`; an unknown column or direction is
    refused. A hidden column can be sorted too, and in List View the sorting shows once the table is back. Refresh and
    appending keep the sorting, and after a restart nothing is sorted (decision, 2026-12-20).
  - Sorting the most results that a window keeps (FINDFILES-041) never holds up typing or scrolling (decision).
- **FINDFILES-086** (stage 2) — **Filters of the columns** (observed for File, Path and Extension, 2026-12-20). A
  heading under the pointer is lighter and has a small icon of a filter at its right end. A click on it opens a list:
  "Clear Filter", disabled while there is none, a line, "(Select All)", and each value of that column with a check box
  and, in parentheses, its number of results; for File the values are the whole paths, for Path the folders. What is not
  checked is not shown. These filters count among those of FINDFILES-072.
- **FINDFILES-080** (stage 2) — **Modify Find after a replacement** opens the page for replacing, with the new text and the
  choices of that replacement.

### Replacing

- **FINDFILES-050** (stage 3) — **Replace Next** replaces the selected match and goes to the next one (inferred). Matches are
  counted from the start of the text, as everywhere: in "aaaa" the second "aa" begins at the third letter. A selection
  that is not exactly one of them is not replaced, and the next match is selected (decision).
- **FINDFILES-051** (stage 3) — **Replace All** replaces all matches in all files that are searched (observed; without a
  question before). While it runs the button reads "Stop Replace" (observed). Afterwards a message says how many were
  replaced (observed); in Rustide it is the last line of the results and the status bar, not a dialog (decision).
- **FINDFILES-052** (stage 3) — **Open documents** are changed in the editor and stay unsaved; **others** are changed on
  disk (decision; the product saved the open one too, observed). Encoding and line ends of the files are kept.
- **FINDFILES-053** (stage 3) — The whole replacement is one global action: Undo takes it back in all files
  ([../shell/undo-redo.md](../shell/undo-redo.md), UNDOREDO-045 to UNDOREDO-057; observed: the Edit menu offers it). Its
  description names both texts.
- **FINDFILES-054** (stage 3) — The results list the replaced lines as they are now, with the new text marked
  (observed).
- **FINDFILES-055** (stage 3) — **Files that cannot be written** are left as they are and named in the results
  (decision).
- **FINDFILES-056** (stage 3) — With regular expressions `$1` and `${name}` in the new text stand for what the groups
  matched (inferred). **Preserve case** gives the new text the capitals of the old one, as in `Total` and
  `total` (inferred).
- **FINDFILES-057** (stage 3) — **Replacing in detail** (decision, 2026-12-19):
  - **Stopped** by the user, by closing the solution or by a new search: what was replaced stays, each file wholly or not
    at all, and all of it is one action that Undo takes back.
  - **A file that changed on disk** between reading and writing it, also while the new text is on its way to the disk, is
    left as it is and named as not written. So is one that would be larger than 64 MB afterwards. The new text has at most 10,000 characters.
  - **An open document** that is reached by more than one path is changed once, in the editor, and not on disk.
  - **Only one file was changed**: if it is open, that is an ordinary step of its own (UNDOREDO-045), otherwise a global
    action all the same, since nothing else could take it back. A file that was closed then and is open when it is taken
    back is changed in the editor and stays unsaved. If one was changed since, by another program or by the user in
    Rustide, nothing is taken back anywhere, and the status bar names it.
  - **Refresh** after Replace All searches for the old text and replaces nothing.
  - The window stays open after Replace All. While it runs, its button is Stop with the text "Stop Replace". The last line
    ends with the number, as in "Replacements: 7", and the action is called `Replace 'old' with 'new'`.
- **FINDFILES-058** (stage 3) — **The new text** (public documentation for `$1` and `${name}`; the rest decision, after
  .NET). With regular expressions `$1` followed by letters is group 1, `$0` the whole match and `$$` a `$`; a group that
  does not exist stays as written, and one that took no part is empty. Groups without a name are numbered first, then
  those with one, each from left to right, so that in `(?<a>x)(y)` `$1` is the `y`. `\n` is a line break as the file has it, `\t` a tab
  and `\\` a backslash. Without regular expressions everything stands for itself; a line break in the new text becomes
  the file's own in both cases. **Preserve case**: a match in capitals gives capitals; otherwise the first letter
  follows that of the match, and the rest stays as typed.
- **FINDFILES-059** (stage 3) — **Replacing for agents** (FINDFILES-063; decision). Entire solution, Current project and
  Current directory always need the permission Change Closed Files; without it the command is refused before anything is
  read. A command whose argument for the new text is missing altogether is refused, since that is most likely a mistake; an
  empty text that is given is allowed, for agents too. All open documents and Current document need none, and a document that is closed meanwhile is then not written
  on disk. Taking back or repeating such an action needs the same permission if it writes a closed file, with plain Undo
  too, and is refused if a file lies outside the agent's folders.

### Settings and automation

- **FINDFILES-060** (stage 2) — The settings of Environment > Find and Replace and "Use indexing with Find in Files" in
  the options catalog are part of the work on the stage that can honor them (AGENTS.md rule 57).
- **FINDFILES-061** (stage 1) — Every command works headless and through MCP (AGENTS.md rules 22, 61 and 62): find with
  all options of FINDFILES-003, stop, refresh, go to a result, replace all, and replace one. The controls of the window
  run `find-in-files.set-choice` (`choice`, `value`), which changes one of them without searching. It is for the user
  only, because an agent's search takes its own options and leaves the user's alone (FINDFILES-064; decision, 2026-12-19).
- **FINDFILES-062** (stage 1) — **State**: the search with its options, whether it is still running, the numbers, and
  the matches with path, line, column and text, as a long state
  ([../shell/reading-long-state.md](../shell/reading-long-state.md)). Results that come from an output which is withheld
  from the agent that reads (OUTPUT-063) are left out with their numbers, and `withheld` says so.
- **FINDFILES-063** (stage 1) — **Permissions for agents**: finding is harmless, within the folders of AGENTS.md rule
  63. Replacing in open documents is harmless, since Undo takes it back. Replacing in closed files writes them at once,
  unseen, and can be taken back only until Rustide is closed, so it needs the permission Change Closed Files
  (operator, 2026-12-19). Without it nothing is replaced, in open documents neither, and the result says why.
- **FINDFILES-064** (stage 1) — **An agent's search stays in its folders** (AGENTS.md rule 63; decision, 2026-12-19). Files outside them are
  not read and count as unread, open documents too, and so are the files that are closed to agents (GITBASE-098,
  MCPOPTIONS-054), also while the user has them open; links are resolved before the check. When the folder
  to look in, such as the current directory, is itself outside, the search does not run and nobody looks which files are
  there: "This did not run. AI agents cannot search that folder." A place on another computer is told by its name, before
  anything is asked there (decision, 2026-12-19). That a folder's name is a link leading outside may only turn out in the
  background, because the UI thread does not ask the disk. The search has started then and ends as stopped, with that
  sentence and without names or numbers; it takes the place of the results before it (decision, 2026-12-19). An agent cannot go to a result
  outside its folders that a person's search found; the next and the previous result skip those. What an agent leaves out is as the user chose last, but what it
  chooses does not change the user's choices and earlier texts. For the same reason Cut, Paste, Delete, Undo and Redo in
  the boxes of the window are refused to an agent, with the reason, and change nothing (decision, 2026-12-24). A search text that a person
  took from a file in a closed folder is withheld from agents (MCPOPTIONS-054).

## Measurements

Sizes are screen pixels at 100%, measured on captures.

| Item | Value | How measured |
|---|---|---|
| Window | 538 × 569 px, 13 px margin at the left, 21 px at the right | capture |
| Search box | 506 × 25 px; 474 px with the "(a)+" button | capture |
| Check boxes | 15 px, 24 px from one to the next | capture |
| Look in and File types | labels at the left margin, boxes 62 px further right | capture |
| Buttons | 106 × 23 px, 8 px between them, rows 39 px apart | capture |
| Window, second measurement | inside 538 × 568 px, a border of 1 px around it | pixel runs |
| Page names | bold; below the chosen one a line of 2 px, 1 px wider than the name at each side; under it a line of 1 px over the whole width | pixel runs, text extent |
| Second page | the box for the new text 4 px below the search box and as large; what follows is 53 px further down, the buttons stay | pixel runs |
| Look in | 412 × 25 px; button "..." 24 × 25 px, 8 px after it | pixel runs |
| File types, Append Results: boxes | 444 × 25 px, right end as that of the search box | pixel runs |
| Indented check boxes | under the left edge of the box Look in, the first 13 px below it | pixel runs |
| Open list of Look in or File types | 1 px below its box, from its left edge, as wide as the longest entry and beyond the window if need be; rows 19 px, border 1 px; the highlight leaves 2 px free at both sides | pixel runs |
| Results: toolbar | boxes 21 px high, All Files 150 px, Group by 175 px | pixel runs |
| Results: headings | 19 px, with a line of 1 px below them and between the columns | pixel runs |
| Results: text of a row | begins 141 px from the window's left edge, whatever the level of its file | text extent |
| Results: rows | 19 px; group rows 20 px, 10 px further in for each level | row pitch |
| Results: columns | File 150, Line 35, Col 35 px; Code takes the rest | capture |
| Results: columns Path and Extension, when they are switched on | 200 px and 60 px | capture |
| Results: line while a search runs | 2 px, directly above the headings, over the whole width; its moving part 217 px of 1,452 px, so about 15% | pixel runs |
| Fill of a match in the list | #006CBE, text #FAFAFA | most common pixels |

Colors of the window, in the Dark theme, with letters and glyphs as the brightest sample:

| Item | Value | How measured |
|---|---|---|
| Window: fill, border while it is active | #1F1F1F, #7160E8 | pixel runs |
| Page names; the one under the pointer (inferred) | #FAFAFA; #999999 | brightest sample |
| Line under the chosen page; line over the width | #999999; #3D3D3D | pixel runs |
| Boxes: fill, border; border with the focus | #383838, #424242; #999999 | pixel runs |
| Text; hint; selected text; arrow | #FAFAFA; #D6D6D6; #FFFFFF on #006CBE; #D6D6D6 | brightest sample |
| Box that is disabled: border, text | #3D3D3D, #5C5C5C, the fill unchanged | pixel runs, brightest sample |
| Check box: outline, mark | #707070, #D6D6D6, no fill | pixel runs |
| Buttons and "..."; the default button | fill #3D3D3D; #403582; no border, text #FAFAFA | pixel runs |
| Open list: fill, border; highlighted row: fill, border | #2E2E2E, #424242; #3D3D3D, #707070; a shadow of 4 px at the right and the bottom | pixel runs |
| Results: title, line that repeats the search, last line | #FAFAFA | brightest sample |
| Results: headings, group rows, text, names on the toolbar | #D6D6D6 | brightest sample |
| Results: lines at the headings | #3D3D3D | pixel runs |
| Results: selected row while the window is active | 19 px high, fill #3D3D3D over the whole width, no border; its text #FAFAFA; the fill of a match in it stays #006CBE | pixel runs, brightest sample |
| Results: list without a row while the window is active | a dashed outline around headings and list, 1 px, #0F0F0F, 2 px on and 1 px off; not seen around a list with rows | pixel runs |
| In the document after a double click on a row | no selection and no mark of a match; the whole name that holds the match has the product's highlight of a declaration, fill #406F11, border #7D9369 | pixel runs, search for the known fills |
| Results: line while a search runs; its moving part | #707070; #7160E8 | pixel runs |
| Results: disabled Stop and Clear All Filters | #363636; #4E4E4E | brightest sample |

## Edge cases

- **No solution open**: Entire solution and Current project are not offered; Current directory is the last folder used
  (inferred).
- **Thousands of matches**: all are listed; only the rows in view are drawn (AGENTS.md rule 46).
- **Very long lines**: the row shows the part around the first match (decision).
- **A file that another program changes or removes during the search**: skipped, and counted as not searched
  (inferred). One that is edited in Rustide meanwhile is searched as it is then, and its results follow the edits.
- **An empty new text** deletes the matches, with Replace Next and Replace All, in every place that can be searched. The
  buttons are enabled as with any other text, and nothing asks first (operator, 2026-12-19). Undo takes it back.

## Out of scope

- Finding in the current document with its small box (Ctrl+F, Ctrl+H): [quick-find.md](quick-find.md).
- Finding classes, files and commands by name.
- An index that makes searches faster, beyond what the targets of AGENTS.md rule 46 need.

## Open questions

1. For the operator: may an agent replace text in files that are not open without a permission? *Answered (operator, 2026-12-19):*
   it needs the permission Change Closed Files (FINDFILES-063).
2. What does the results window look like while a long search runs? *Answered (observed, 2026-12-20):* FINDFILES-031.
3. What fills the search text when text is selected in the editor, or only the caret stands in a word? *Answered (observed,
   2026-12-20):* that text or that word, FINDFILES-005.
