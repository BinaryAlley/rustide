# Menu bar

Observed in: Visual Studio 2022 (version not recorded), Windows, Dark theme as captured
Observer: agent session, 2026-12-17; the Edit menu (MENUBAR-028 to MENUBAR-032) by an agent session, 2026-12-18, from
an operator-provided capture; the Tools menu (MENUBAR-033 and MENUBAR-034) by an agent session, 2026-12-18, from an
operator-provided capture
Sources: operator-provided captures of the product (not kept in the repository);
https://learn.microsoft.com/en-us/visualstudio/ide/default-keyboard-shortcuts-in-visual-studio;
https://learn.microsoft.com/en-us/visualstudio/ide/customizing-window-layouts-in-visual-studio;
for the Edit menu's submenus, https://learn.microsoft.com/en-us/visualstudio/ide/outlining,
https://learn.microsoft.com/en-us/visualstudio/ide/using-intellisense,
https://learn.microsoft.com/en-us/visualstudio/ide/finding-and-replacing-text and
https://learn.microsoft.com/en-us/visualstudio/ide/writing-code-in-the-code-and-text-editor;
for the clipboard history (MENUBAR-057 to MENUBAR-064, first written by the implementing session and then observed,
2026-12-29), the page of keyboard shortcuts above,
https://learn.microsoft.com/en-us/visualstudio/releases/2019/release-notes-v16.0 and
https://devblogs.microsoft.com/visualstudio/tips-and-tricks-clipboard-ring-and-toolbox-snippets/

## Summary

The menu bar is the strip of top-level menus at the top of the main window (File, Edit, View and so on). Clicking a menu
name, or pressing Alt and its access key, opens a drop-down menu of commands; items with an arrow open a submenu to the
side. This spec records the strip, its item states, the File menu with its Open submenu, the Edit menu, the View menu
and the Tools menu, exactly as captured. The View menu is where a user goes to show a tool window again after closing
it, such as Solution Explorer. Where the menu bar sits in the window is in [main-window.md](main-window.md). Context
menus elsewhere share the same drop-down look ([context-menu.md](context-menu.md)). How tool windows dock, close and
come back is in [docking.md](docking.md).

The File menu names the active document in some items; this spec writes it as Customer.cs.

## Requirements

### Strip

- **MENUBAR-001** — The strip shows these top-level menus, left to right: "File", "Edit", "View", "Git", "Project",
  "Build", "Debug", "Test", "Analyze", "Tools", "Extensions", "Window", "Help". Whether the strip writes them like this
  or in capitals is a setting: OPTENV-021.
- **MENUBAR-002** — Each top-level item is its label with 10 px of space on each side; items sit directly next to each
  other with no gap or separator. The first item starts 34 px from the window's left edge in the capture, after the
  product logo. Rustide omits the logo from this row (MAINWIN-006), so its first item starts 6 px from the row's left
  edge, in line with the dock area (inferred).
- **MENUBAR-003** — Each top-level menu has an access key. When the strip is activated from the keyboard (Alt), the
  access key letter of every label is underlined with a 1 px line two rows below the baseline, and the first item
  ("File") is highlighted. The access keys are: File F, Edit E, View V, Git G, Project P, Build B, Debug D, Test s,
  Analyze n, Tools T, Extensions x, Window W, Help H. When a menu is opened with the mouse, no underlines are shown.
- **MENUBAR-004** — At rest, an item is just its label in light gray, with no box.
- **MENUBAR-005** — A highlighted item (keyboard focus, or under the mouse pointer; that hover looks the same is
  inferred) is drawn as a box 18 px tall, vertically centered on the label, as wide as the item: filled with a
  lighter gray, with a 1 px lighter border, and its label in near-white.
- **MENUBAR-006** — While an item's menu is open, the item's box takes the drop-down's own fill and border color. The
  box has a border on its top, left and right sides but none at the bottom: it flows straight into the drop-down,
  whose top border starts at the item's right edge. The label stays light gray.
- **MENUBAR-007** — While a menu is open, moving the pointer to another top-level item closes the open menu, with its
  submenus, and opens that item's menu in one step (confirmed by the operator, 2026-12-24). Pressing the mouse on
  another item opens its menu at once (decision). Clicking the open item again, pressing Esc, or clicking outside
  closes it (inferred). Moving over the empty part of the strip, or down into the menu, changes nothing. An item whose
  menu has no rows in Rustide yet says so in the status bar, and no menu is open then (decision). When the last menu
  closes, the focus goes back to what had it before the first one opened, and the tool window in use stays the same
  all along (decision). While no menu is open, the pointer opens none.

### Drop-down menu

- **MENUBAR-008** — The drop-down opens directly below its top-level item, its left border aligned with the item's
  left edge, its top border on the item box's bottom row. It has the same fill, border and shadow as a context menu
  (THEMEDARK-020, THEMEDARK-021, THEMEDARK-025): a 4 px shadow along the right and bottom sides only.
- **MENUBAR-009** — Inside the border there are 2 px of space above the first row and below the last row. Each item row
  is 22 px tall.
- **MENUBAR-010** — Each row has, left to right: an icon column 30 px wide with an optional 16 px icon centered in it;
  the label, starting 4 px after the icon column; the shortcut text, all shortcuts starting at the same x; and, for
  items that open a submenu, a submenu arrow near the right edge.
- **MENUBAR-011** — The shortcut column starts 38 px after the end of the longest label in the menu. The menu's right
  border is 20 px after the end of the longest shortcut text. So the menu's width follows its content: 315 px for
  the File menu and 280 px for the Open submenu in the capture.
- **MENUBAR-012** — The submenu arrow is a filled triangle pointing right, 4 px wide and 7 px tall, vertically centered
  in the row, its right edge 11 px inside the menu's right border. Items with a submenu show no shortcut text.
- **MENUBAR-013** — A separator is a slot 5 px tall with a 1 px line in its middle. The line starts at the end of the
  icon column (4 px before the labels) and ends 4 px before the right border; it does not cross the icon column.
- **MENUBAR-014** — A highlighted row (under the pointer, or the parent of the open submenu) is drawn as a box the full
  height of the row, inset 3 px from the menu's left and right borders, with a lighter fill and a 1 px lighter border
  (THEMEDARK-048). Its label and shortcut text turn near-white; the submenu arrow keeps its color.
- **MENUBAR-015** — Labels, shortcuts and arrows are light gray (THEMEDARK-023). Disabled items use the disabled text
  color (THEMEDARK-024); no item in the captured File menu is disabled.
- **MENUBAR-016** — Labels that open a dialog end with "...". Shortcut texts are written with "+" between keys, for
  example "Ctrl+Shift+S".

### Submenus

- **MENUBAR-017** — A submenu opens to the right of its parent row. Its top border is level with the top of the
  parent row's highlight box, so its first row sits 3 px lower than the parent row. Its left border lies 2 px inside
  the parent menu's right border, drawn over it.
- **MENUBAR-051** — **Menus near the edge of the window** (operator, 2026-12-19: the submenu of Add lay far below its
  row). A menu that does not fit below its place moves up, and one that does not fit to the right moves left, so that all
  of it can be seen. A submenu goes by where its parent menu really is, not by where it was asked to open: level with its
  parent row and right beside the parent menu, as MENUBAR-017 says. If there is no room at the right, it opens at the
  left of the parent menu in the same way, its right border 2 px inside the parent menu's left border. If it is too tall
  below its row, it moves up only as far as needed. Only if neither side has room may it cover the parent menu. The same
  holds for submenus of submenus and for every menu: menu bar, context menus and drop-down buttons (decision).
- **MENUBAR-018** — The parent row stays highlighted while its submenu is open. In the capture the first submenu row
  is highlighted as well, the pointer being on it.
- **MENUBAR-019** — A submenu opens when the pointer rests on its parent row, or when the row is clicked (inferred:
  standard menu behavior; the delay was not observed).
- **MENUBAR-056** — **A row that opens a submenu can have an icon** (operator's captures, 2026-12-24: New Profile ▸ in the
  Debug menu, DEBUGRUN-013). It is drawn in the icon column as that of a command's row (MENUBAR-010), beside the submenu
  arrow, and marked as not implemented together with its row (NOTDONE-002, NOTDONE-003). This holds for every menu: menu
  bar, context menus and drop-down buttons (decision). The state `shell.menus` tells of no icons, for these rows as for
  the others (decision).

### Rows that come and go

- **MENUBAR-052** — **Rows that are left out.** Some rows are there only in some situations (observed 2026-12-24);
  MENUBAR-021, MENUBAR-024, MENUBAR-030, MENUBAR-055 and RECOVER-047 say which. All others stay and are disabled when
  they cannot be used.
  - The rows about a file or a project go by what is selected in the window that has the focus, not only by the active
    document (observed). With the focus in Solution Explorer they go by its selection, also while a document is open
    behind it (inferred).
  - A submenu row that is left out takes its submenu with it.
  - A separator stands only between two rows that are there: a menu never begins or ends with one, and never has two
    next to each other (decision).
  - The command of a row that is left out still exists (AGENTS.md rule 22). Run by its shortcut or by an agent where it
    cannot do anything, it does nothing and fails with the reason; one that is not implemented says so (decision).
  - The state `shell.menus` has the same rows as the drawn menu: a row that is left out is not in it (decision).

### File menu

- **MENUBAR-020** — The File menu contains, in this order (icon described in brackets; "▸" marks a submenu arrow;
  "—" a separator):

  | Row | Label | Shortcut | Icon |
  |---|---|---|---|
  | 1 | New ▸ | | none |
  | 2 | Open ▸ | | none |
  | 3 | Clone Repository... | | arrow pointing down into a tray, gray with a blue arrow |
  | 4 | Start Window | | small window outline, light gray |
  | — | | | |
  | 5 | Add ▸ | | none |
  | — | | | |
  | 6 | Close | | none |
  | 7 | Close Solution | | window outline with a dark inner area, light gray |
  | — | | | |
  | 8 | Save Customer.cs | Ctrl+S | floppy disk, blue |
  | 9 | Save Customer.cs As... | | none |
  | 10 | Save All | Ctrl+Shift+S | two stacked floppy disks, blue |
  | 10a | Recover Unsaved Work... (Rustide's own, RECOVER-047; only while there is some) | | none |
  | — | | | |
  | 11 | Page Setup... | | page outline, gray |
  | 12 | Print... | Ctrl+P | printer, gray |
  | — | | | |
  | 13 | Account Settings... | | none |
  | — | | | |
  | 14 | Recent Files ▸ | | none |
  | 15 | Recent Projects and Solutions ▸ (recent-solutions.md) | | none |
  | — | | | |
  | 16 | Move Customer.cs into ▸ | | none |
  | — | | | |
  | 17 | Exit | Alt+F4 | none |

- **MENUBAR-021** — Items 8, 9 and 16 name the active document. With no document active, these items name nothing
  and are disabled (inferred). *Revised (2026-12-18):* item 8's label and when it is enabled are FILECMD-023 and
  FILECMD-025 in [file-commands.md](file-commands.md): it can also name an item selected in Solution Explorer, and reads
  "Save Selected Items" for several items or none. It is enabled for an unchanged active document too. Item 10, Save
  All, is enabled as FILECMD-031 says. *Revised (observed 2026-12-24)*: the other rows go by what is open:
  - row 5, Add ▸, is there only while a solution is open;
  - row 6, Close, row 9, Save ... As, row 11, Page Setup, and row 12, Print, are always there, and disabled while no
    document is active;
  - row 7, Close Solution, is always there, and disabled while no solution is open;
  - all other rows stay as they are, whatever is open.
- **MENUBAR-022** — The Open submenu contains, in this order:

  | Row | Label | Shortcut | Icon |
  |---|---|---|---|
  | 1 | Project/Solution... | Ctrl+Shift+O | small window outline with a dark inner area, light gray |
  | 2 | Folder... | Ctrl+Shift+Alt+O | open folder, gold |
  | 3 | Workspace... | | open folder, gold |
  | 4 | Web Site... | Shift+Alt+O | globe, blue |
  | — | | | |
  | 5 | File... | Ctrl+O | open folder, gold |

- **MENUBAR-023** — Menu icons are Rustide's own drawings (AGENTS.md rule 16) in the colors of THEMEDARK-049; the
  descriptions above give the metaphor only.

### View menu

- **MENUBAR-024** — The View menu contains, in this order (same notation as MENUBAR-020; "(disabled)" marks a row
  drawn disabled in the capture). The capture was taken with the pointer on Solution Explorer, so that row is
  highlighted (MENUBAR-014). Labels in brackets stand for a product name that Rustide must not use (AGENTS.md rule 19;
  see open question 3); the row's place and purpose are recorded instead. **Rows 6 and 10 of the capture are left out**:
  Team Explorer and the chat window of a coding assistant belong to Microsoft's services; Rustide has the Git windows
  and works with agents through MCP (operator, 2026-12-18). The other rows keep their numbers. *Revised (observed
  2026-12-24)*:
  - **Row 8 is left out too**: Rustide has no database tools (decision). It stays in the table as a record of the
    capture.
  - Rows 1 and 2, Open and Open With, are there only while a document is active or, with the focus in Solution Explorer,
    while a file is selected there (observed for a document; inferred for a selected file). With the focus in Solution
    Explorer and a project selected they are not there.
  - Row 22, Find Results ▸, is there only once there are results (inferred): MENUBAR-055.
  - Row 27, Navigate Backward, is disabled without a solution and without a document (observed): the navigation history
    is empty then.
  - Row 32, Property Pages, is enabled only while a project is selected in Solution Explorer and the focus is there
    (observed; that the focus counts is inferred).
  - Row 26, All Windows, is disabled in every situation that was observed.
  - All other rows are the same in every situation.

  | Row | Label | Shortcut | Icon |
  |---|---|---|---|
  | 1 | Open | | curved arrow bending over to the right, blue (as Open in the Solution Explorer context menus) |
  | 2 | Open With... | | none |
  | — | | | |
  | 3 | Solution Explorer | Ctrl+W, S | small window outline, light gray, with the violet solution emblem in its lower right corner (as the Solution node icon) |
  | 4 | Git Changes | Ctrl+0, Ctrl+G | small window outline, light gray, with a red-orange diamond source control mark over its lower left corner |
  | 5 | Git Repository | Ctrl+0, Ctrl+R | small archive box outline, light gray, with the same red-orange diamond over its lower left corner |
  | 7 | Server Explorer | Ctrl+W, L | three stacked server units, light gray outlines, each with a small green light at the right |
  | 8 | [database object explorer: browses database servers and their objects] | Ctrl+\, Ctrl+S | a gray vertical bar beside three small violet boxes joined like a tree |
  | 9 | Test Explorer | Ctrl+E, T | a teal laboratory flask in front of a small window showing a green check and a red cross |
  | — | | | |
  | 11 | Bookmark Window | Ctrl+W, B | small window outline with a bookmark ribbon hanging at its lower left, light gray |
  | 12 | Call Hierarchy | Ctrl+W, K | a telephone handset above a small triangle of dots, light gray |
  | 13 | Class View | Ctrl+W, C | a gold branching structure of small nodes, with a light gray round badge at its lower left |
  | 14 | Code Definition Window | Ctrl+W, D | small window outline, light gray, with blue angle brackets inside |
  | 15 | Object Browser | Ctrl+W, J | small window outline, light gray, with a gold branching connector over its lower left corner |
  | — | | | |
  | 16 | Error List | Ctrl+W, E | clipboard outline, light gray, with a red disc badge at its lower right |
  | 17 | Output | Ctrl+W, O | box outline, light gray, with a blue arrow pointing right out of it |
  | 18 | Task List | Ctrl+W, T | clipboard with gold text lines |
  | 19 | Toolbox | Ctrl+W, X | toolbox with a handle, red outline |
  | 20 | Notifications | Ctrl+\, Ctrl+N | bell, gold outline with a dark fill |
  | 21 | Terminal | Ctrl+` | small window outline, light gray, with a command prompt mark (">_") inside |
  | 22 | Find Results ▸ | | none |
  | 23 | Other Windows ▸ | | none |
  | — | | | |
  | 24 | Toolbars ▸ | | none |
  | 25 | Full Screen | Shift+Alt+Enter | four small arrows pointing out to the corners, near-white |
  | 26 | All Windows (disabled) | Shift+Alt+M | a stack of overlapping windows |
  | — | | | |
  | 27 | Navigate Backward | Ctrl+- | circle with an arrow pointing left, blue |
  | 28 | Navigate Forward (disabled) | Ctrl+Shift+- | circle with an arrow pointing right |
  | 29 | Next Task | | none |
  | 30 | Previous Task | | none |
  | — | | | |
  | 31 | Properties Window | Ctrl+W, P | wrench, diagonal, light gray (as Properties in the context menus) |
  | 32 | Property Pages (disabled) | Shift+F4 | none |

  In row 4 and row 5 the shortcut's first key is the digit zero, not the letter O. The View menu has the same row
  height, separators, padding, columns and highlight as the File menu (MENUBAR-009 to MENUBAR-014).
- **MENUBAR-025** — A disabled row draws its label and shortcut in the disabled text color (THEMEDARK-024), and its
  icon, if any, in a single dim gray instead of its colors: the blue arrow of Navigate Forward turns as dim as the
  gray stack of All Windows.
- **MENUBAR-026** — Each row from 3 to 21 and row 31 names one tool window. Choosing the row, or pressing its
  shortcut, shows that tool window, also after the user has closed it (public documentation; see DOCK-025).
- **MENUBAR-027** — Row 3, **Solution Explorer** (Ctrl+W, S), shows Solution Explorer. It is the way back to Solution
  Explorer after it has been closed with its close button, its window position menu or Shift+Esc (DOCK-025).
- **MENUBAR-053** — **Other Windows** holds one row for each further tool window that Rustide has or plans, in the order
  observed on 2026-12-24, in one group:

  | Row | Label | Shortcut | Icon | Command |
  |---|---|---|---|---|
  | 1 | Containers | Ctrl+K, Ctrl+O | the window's (CONTAINERS-001) | `view.containers` |
  | 2 | Code Coverage | | the window's (MENUBAR-050) | `view.code-coverage` |

  Code Coverage is listed and red until its window exists (NOTDONE-001). The product's other rows are left out: they
  belong to a vendor, a cloud service, an extension, or a language or tool that Rustide does not have (decision).
- **MENUBAR-054** — **Toolbars** holds one row for each toolbar, in alphabetical order, then a separator and
  "Customize...". The rows have no icons and no shortcuts. A toolbar that is shown has a check mark in the icon column
  (observed 2026-12-24):

  | Row | Label | Toolbar | Command |
  |---|---|---|---|
  | 1 | Debug | the controls of a debug session (DEBUGRUN-010) | `view.toolbar-debug` |
  | 2 | Standard | all other controls of the toolbar row that Rustide has (MAINWIN-012) | `view.toolbar-standard` |
  | 3 | Text Editor | the buttons for the editor (MAINWIN-013), not implemented yet and so red | `view.toolbar-text-editor` |
  | — | | | |
  | 4 | Customize... | the same row as in the Tools menu (MENUBAR-033), red | `tools.customize` |

  - Standard is shown at first (observed). Choosing its row hides the toolbar and takes the check mark away, choosing it
    again brings both back (inferred). While it is hidden, the state `shell.toolbar` does not list its controls
    (decision).
  - Debug is there only during a debug session (DEBUGRUN-010). Outside one its row has no check mark (observed) and is
    disabled (decision). During one it has a check mark, and choosing it hides and shows the controls as for Standard
    (inferred).
  - Toolbars of the product for tools that Rustide does not have are left out (decision).
  - A right click on the toolbar row opens the same menu at the pointer (observed).
- **MENUBAR-055** — **Find Results** holds one row for each window with results that is open (FINDFILES-073), in the
  order of their numbers, with the window's title as its label. Choosing a row shows that window: it runs
  `find-in-files.show-results` with the window's number (decision; the submenu was not observed). Before the first
  search, and after the last of these windows was closed, the submenu row is not in the View menu (inferred).

### Edit menu

- **MENUBAR-028** — The Edit menu contains, in this order (same notation as MENUBAR-020 and MENUBAR-024; labels in
  brackets are MENUBAR-032's). The capture was taken with an edited C# document active and the pointer on no row.
  "Command" is the command of Rustide that the row runs; "none yet" means that Rustide has no command for it:

  | Row | Label | Shortcut | Icon | Command |
  |---|---|---|---|---|
  | 1 | Go To ▸ | | none | submenu, MENUBAR-031 |
  | 2 | Find and Replace ▸ | | none | submenu, MENUBAR-031 |
  | 3 | Go To Base | Alt+Home | none | `edit.go-to-base` |
  | — | | | | |
  | 4 | Undo | Ctrl+Z | arrow curving over to the left, light gray | `edit.undo` |
  | 5 | Redo (disabled) | Ctrl+Y | arrow curving over to the right | `edit.redo` |
  | 6 | Undo Last Global Action (disabled) | | as Undo | none yet |
  | 7 | Redo Last Global Action (disabled) | | as Redo | none yet |
  | — | | | | |
  | 8 | Cut | Ctrl+X | scissors, light gray | `edit.cut` |
  | 9 | Copy | Ctrl+C | two overlapping pages, light gray | `edit.copy` |
  | 10 | Paste (disabled) | Ctrl+V | clipboard with a page in front of it | `edit.paste` |
  | 11 | Show Clipboard History | Ctrl+Shift+V | as Paste, light gray | `edit.show-clipboard-history` |
  | 12 | Duplicate | Ctrl+E, V | as Copy | `edit.duplicate` |
  | 13 | Delete | Del | diagonal cross, red | `edit.delete` |
  | — | | | | |
  | 14 | Select All | Ctrl+A | blue mouse pointer under an arc of light gray dots | `edit.select-all` |
  | — | | | | |
  | 15 | Insert File As Text... | | none | `edit.insert-file-as-text` |
  | 16 | Advanced ▸ | | none | submenu, MENUBAR-031 |
  | 17 | Bookmarks ▸ | | none | submenu, MENUBAR-031 |
  | 18 | Outlining ▸ | | none | submenu, MENUBAR-031 |
  | 19 | [Completion List] ▸ | | none | submenu, MENUBAR-031 |
  | 20 | Multiple Carets ▸ | | none | submenu, MENUBAR-031 |
  | 21 | Refactor ▸ | | none | submenu, MENUBAR-031 |
  | 22 | [Repeated Edit Suggestions] ▸ | | none | none yet |
  | — | | | | |
  | 23 | Next Method | | none | `edit.next-method` |
  | 24 | Previous Method | | none | `edit.previous-method` |

  The menu has the same row height, separators, padding, columns and arrows as the File menu (MENUBAR-009 to
  MENUBAR-014). Its icons for Cut, Copy, Paste and Delete show the same things as those of the Solution Explorer context
  menus, so Rustide uses one drawing for both.
- **MENUBAR-029** — **What the rows do**:
  - Every row marked "none yet" is listed, registered as not implemented and drawn in red (NOTDONE-001; a submenu with
    nothing implemented, NOTDONE-002). What they do is not specified here. Rows 6 and 7 are in
    [undo-redo.md](undo-redo.md) (UNDOREDO-045 to UNDOREDO-057, UNDOREDO-071).
  - A row with a command shows the shortcut the command has in Rustide. That of Duplicate is Ctrl+E, V, as in the capture.
    Ctrl+D, which public documentation names for it, begins the shortcuts of the debugger instead (DEBUGRUN-013; decided,
    open question 6).
- **MENUBAR-030** — **When the rows are enabled.** Opening the menu does not count as moving the focus: the rows go by
  where it was before (inferred).
  - Undo and Redo: UNDOREDO-010 and UNDOREDO-013.
  - Cut, Copy, Paste, Duplicate, Delete and Select All act on the document or text field that has the keyboard focus.
    With the focus nowhere in particular, as when Rustide runs headless, they act on the active document (inferred).
    With the focus elsewhere in a tool window they would mean the items selected there, which Rustide cannot do yet, so
    there they are disabled rather than change a document the user is not working in (inferred). *Revised (2026-12-18):*
    with the focus in the tree of Solution Explorer, Cut, Copy, Paste and Delete act on the items selected there as soon
    as those commands exist (FILEOP-006). Duplicate is disabled in a text field as well (inferred). *Revised
    (2026-12-19):* every tool window can offer a command of its own for any of these rows, as a built-in window does for
    its list: Copy and Select All in Output, Select All in the Error List. The row and its shortcut run it while the
    window is in use; a row for which the window offers nothing is disabled (decision).
  - Delete is disabled in a text field while nothing is selected and nothing stands behind the caret, since it would do
    nothing (AGENTS.md rule 30; decision, 2026-12-24).
  - Paste is also disabled when the clipboard holds no text (inferred; the capture shows it disabled, and what was on
    the clipboard is not known). Cut and Copy are enabled with nothing selected, since they take the whole line
    (EDITOR-071; capture: enabled, the selection is not visible). In a text field they need a selection (inferred).
    Delete needs no selection, since it then takes the character after the caret; in a text field it is disabled while
    the field is empty (inferred).
  - The rows of MENUBAR-031 are enabled while the active document is one the text editor shows (inferred).
  - With no document open and no text field focused, all rows with a command are disabled (inferred). *Revised (observed
    2026-12-24)*: this holds for the rows that stay, except where the focused window offers a command as said above.
    While no document is active these rows are left out (MENUBAR-052): row 3, Go To Base; row 11, Show Clipboard
    History; row 12, Duplicate; row 15, Insert File As Text; and rows 18 to 24, from Outlining on. What is left is Go To
    and Find and Replace; the four rows of Undo and Redo; Cut, Copy, Paste and Delete; Select All; Advanced and
    Bookmarks.
  - *Revised (observed 2026-12-24)*: while a document is active those rows stay, also with the focus in a tool window
    (inferred).
  - *Revised (observed 2026-12-24)*: with the focus in Solution Explorer and only projects selected, there is no row Copy,
    and row 13 reads "Remove" and does what Remove does there (FILEOP-006, FILEOP-008). For any other selection the four
    rows stay, and those that the selected items do not have are disabled (inferred).

  An agent that names a document by its path runs these commands on that document, wherever the focus is.
- **MENUBAR-031** — **Submenus.** They hold these rows, in this order, with "—" for a separator (observed, with a C#
  document active and nothing selected). A name in code style is the command of Rustide that the row runs; a row without
  one is listed and red (MENUBAR-029). A row shows the shortcut its command has in Rustide; for the rows without a
  command the product's shortcut is in parentheses:

  | Submenu | Rows |
  |---|---|
  | Go To | Go To Line... (Ctrl+G) `edit.go-to-line`, Go To Text... (Shift+Alt+F), Go To All... (Ctrl+T), Go To File... (Ctrl+Shift+T), Go To Recent File... (Ctrl+1, Ctrl+R) `edit.go-to-recent-file`, Go To Type... (Ctrl+1, Ctrl+T), Go To Member... (Alt+\\), Go To Symbol... (Ctrl+1, Ctrl+S) `edit.go-to-symbol` — Go To Next Issue in File (Alt+PgDn), Go To Previous Issue in File (Alt+PgUp), Go To Last Edit Location (Ctrl+Shift+Bkspce) `edit.go-to-last-edit-location` |
  | Find and Replace | Quick Find (Ctrl+F), Quick Replace (Ctrl+H), Find in Files (Ctrl+Shift+F), Replace in Files (Ctrl+Shift+H) |
  | Advanced | Format Document `edit.format-document`, Format Selection `edit.format-selection`, Tabify Selected Lines, Untabify Selected Lines, Make Uppercase `edit.make-uppercase`, Make Lowercase `edit.make-lowercase`, Move Selected Lines Up `edit.move-selected-lines-up`, Move Selected Lines Down `edit.move-selected-lines-down`, Delete Horizontal White Space `edit.delete-horizontal-white-space`, Expand Selection to Containing Block `edit.expand-selection-to-containing-block`, Expand Selection `edit.expand-selection`, Contract Selection `edit.contract-selection`, View White Space `edit.view-white-space`, Word Wrap (Ctrl+E, W), Incremental Search (Ctrl+I), Toggle Line Comment `edit.toggle-line-comment`, Toggle Block Comment (Ctrl+Shift+/), Sort Lines (Shift+Alt+L, Shift+Alt+S), Join Lines (Shift+Alt+L, Shift+Alt+J), Next subword (Ctrl+Alt+Right Arrow), Previous subword (Ctrl+Alt+Left Arrow), Expand Selection to Line (Shift+Alt+E), Comment Selection `edit.comment-selection`, Uncomment Selection `edit.uncomment-selection`, Increase Line Indent, Decrease Line Indent, Set End of Line Sequence ▸, Set Indentation ▸ |
  | Bookmarks | Toggle Bookmark `edit.toggle-bookmark`, Enable All Bookmarks `edit.enable-all-bookmarks`, Enable Bookmark `edit.enable-bookmark`, Previous Bookmark `edit.previous-bookmark`, Next Bookmark `edit.next-bookmark`, Clear Bookmarks `edit.clear-bookmarks` — Previous Bookmark In Folder `edit.previous-bookmark-in-folder`, Next Bookmark In Folder `edit.next-bookmark-in-folder` — Previous Bookmark In Document `edit.previous-bookmark-in-document`, Next Bookmark In Document `edit.next-bookmark-in-document`, Clear All Bookmarks In Document `edit.clear-all-bookmarks-in-document` — Add Task List Shortcut (Ctrl+K, H) |
  | Outlining | Toggle Outlining Expansion `edit.toggle-outlining-expansion`, Toggle All Outlining `edit.toggle-all-outlining`, Stop Outlining `edit.stop-outlining`, Stop Hiding Current (Ctrl+M, Ctrl+U), Collapse to Definitions `edit.collapse-to-definitions` |
  | [Completion List] | Sort Usings `edit.sort-usings`, Remove and Sort Usings `edit.remove-and-sort-usings` — List Members `edit.list-members`, Parameter Info (Ctrl+K, P), Quick Info `edit.quick-info`, Complete Word `edit.complete-word`, Toggle Completion Mode `edit.toggle-completion-mode` — Surround With... (Ctrl+K, S), Insert Snippet... (Ctrl+K, X) |
  | Multiple Carets | Insert Next Matching Caret `edit.insert-next-matching-caret`, Insert Carets at All Matching `edit.insert-carets-at-all-matching`, Remove Last Caret (Shift+Alt+,), Move Last Caret Down (Shift+Alt+/), Rotate Primary Caret Down, Rotate Primary Caret Up |
  | Refactor | Rename... (F2) — Encapsulate Field... (Ctrl+R, E), Extract Interface... (Ctrl+R, I), Remove Parameters... (Ctrl+R, V), Reorder Parameters... (Ctrl+R, O) |

  Where Rustide and the product differ, or the menu depends on what is open:
  - Go To File shows no shortcut, because Ctrl+Shift+T is Word Transpose in the editor (EDITOR-111; decision, 2026-12-29).
    Next subword and Previous subword show none until they work, because EDITOR-115 leaves their keys free until then
    (decision, 2026-12-19). A shortcut shown on a red row is never one that does something else where the row can be used.
  - Set End of Line Sequence and Set Indentation have no rows yet, so they are red.
  - Rows the product did not show, from the documentation: Hide Selection, first in Outlining, with a selection
    (inferred), and Start Automatic Outlining `edit.start-automatic-outlining`, in place of Stop Outlining while
    outlining is off (inferred).
  - What Rustide calls Skip Next Matching Caret, `edit.skip-next-matching-caret`, does what the product's Move Last Caret
    Down is for (inferred); it stands in that row's place, with the shortcut it has in Rustide.
  - The product's Advanced begins with a row for a spelling checker, which Rustide does not have, and its Edit menu has a
    submenu "Paste Special" after Show Clipboard History, with "Paste JSON As Classes" and "Paste XML As Classes"
    (observed).
  - What the rows of Bookmarks do, and when they are enabled, is in [../editor/bookmarks.md](../editor/bookmarks.md).
    The label of Enable Bookmark and of Enable All Bookmarks follows what they would do (BOOKMARK-003, BOOKMARK-004).
  - The four last rows of Multiple Carets are disabled with a single caret, Contract Selection until something was
    expanded (observed).
- **MENUBAR-032** — **Names** (AGENTS.md rule 19). Two captured labels hold trademarks, which Rustide must not use:
  - row 19, the submenu of the commands that open and steer the completion list and the code information boxes. Rustide
    calls it "Completion List", the name recorded in `docs/feature-names.md`;
  - row 22, the submenu of a feature that notices an edit the user repeats and offers it at the other places. It has no
    recorded name. Until the operator chooses one, the row reads "Repeated Edit Suggestions" (inferred).

### Clipboard history

Row 11 of the Edit menu. "Documented" means one of the pages named at the top; the rest is a decision (2026-12-29).

- **MENUBAR-057** — **What is in it.** The history holds the texts that were copied or cut in Rustide, the newest first:
  in the editor, in text fields and in every tool window (documented for the editor; that the rest counts too is a
  decision). What another program put on the clipboard is not in it (observed 2026-12-29). A text that is copied again is
  there twice (observed). An empty text is not recorded (decision). Every copy in Rustide goes through one function, which
  writes the clipboard and records, so none is forgotten.
- **MENUBAR-058** — **It is small and does not last.** It holds the nine newest texts (observed 2026-12-29), which have at
  most 8 MiB together; the oldest go first (decision, as the rest). A text of more than 1 MiB is copied as ever and is not recorded. The history is only in memory: it
  is written to no file, and it is empty when Rustide starts.
- **MENUBAR-059** — **Secrets** (decision). What is copied from a field whose text agents may not read, such as one for a
  password, goes to the clipboard and is never recorded. No log and no message shows a text of the history.
- **MENUBAR-060** — **The list** (observed 2026-12-29). Show Clipboard History opens a list at the caret, below its line, or
  above it where only that has room (decision; the product lets it reach out of the window). A tab with the title
  "Clipboard" stands on its upper left corner. The newest text is selected. A row has its number from 1 to 9, underlined,
  a colon, and the text on one line: white space as raised dots, line breaks left out, and " ..." after 44 characters; a
  text of line breaks only shows as "(white space)" (decision). The whole selected text stands in a box beside the list,
  level with its row, at the right or, where only that has room, at the left: each line in its own, white space as raised
  dots, at most 28 lines, and " ..." after 90 characters; "..." below them says that there are more (decision). Opening the
  list never changes the clipboard, unlike the product, where looking at it replaces what another program put there
  (decision). With an empty history nothing opens, and the status bar says that nothing was copied in Rustide yet
  (decision). Sizes and colors: THEMEDARK-811.
- **MENUBAR-061** — **Going through it** (observed 2026-12-29). Up and Down select the rows, and go on at the other end.
  Pressing Ctrl+Shift+V again leaves the list as it is.
- **MENUBAR-062** — **Choosing.** Enter, a click or the digit of a row pastes the text and closes the list (observed
  2026-12-29). It is pasted as Paste does it: in place of the selection, at several carets, a whole line above the line of
  the caret and a box as a box (EDITOR-071, EDITOR-101, EDITOR-144), as one step of Undo with the name "Paste", and
  formatted as pasted code is. The text is on the clipboard then, and the history is turned round so that it begins with
  it: the entries that were above it stand at the end, in their old order (observed). Esc closes the list and changes
  nothing; a click in the text closes it and puts the caret there (observed). Any other character does nothing, also a
  digit without a row (observed for a letter). Edits, another document or the other pane coming to the front close it too.
- **MENUBAR-063** — **When it is enabled.** While a document that the text editor shows is in use, also with an empty
  history (captured: enabled while Paste is disabled). In a text field and in a tool window it is disabled, as is Duplicate
  (decision). In a text that cannot be changed, and in a document that is not on the screen, it says so and opens nothing.
- **MENUBAR-064** — **Agents and headless.** `edit.show-clipboard-history` opens the list,
  `edit.paste-from-clipboard-history` pastes the text with the number `entry`, open list or not, and
  `edit.close-clipboard-history` closes the list. All three need Read the Clipboard, because the history can hold secrets
  (MCPOPTIONS-060). The state `edit.clipboard-history` lists the texts with their numbers, each cut after 2,000 characters
  and saying so, and which one is selected in the open list. Without the permission an agent gets nothing of it, not even
  how many there are.

### Insert File As Text

Row 15 of the Edit menu. No capture shows more than the row, and no public page describes it, so all of this is a decision
(2026-12-29).

- **MENUBAR-065** — **Choosing the file.** Insert File As Text... opens the system's box for opening a file. Canceling it
  changes nothing. Where there is no such box, as headless, the command fails and says that the argument `file` is needed;
  with that argument no box opens. It is enabled as MENUBAR-063 says.
- **MENUBAR-066** — **What is inserted.** The text of the file goes in at the caret, or in place of the selection; with
  several carets, only at the primary one. The encoding is found as when the file is opened (file-encodings.md), and a byte
  order mark is no part of the text. Its line endings become those of the document. It is one step of Undo with the name
  "Insert File As Text", and the caret stands behind it. An empty file replaces the selection with nothing.
- **MENUBAR-067** — **While it is read** the user can go on working. The place is the one that was selected when reading
  began, and it stays with the text around it when the document is edited meanwhile. When the user has moved the caret, the
  caret stays where it is. When the document has closed, or can no longer be changed, nothing is inserted and the status bar
  says why.
- **MENUBAR-068** — **What is refused.** A file that is not text, that has more than 10 MiB, that cannot be read, or that is
  no file but a folder or a device: nothing changes, and the status bar names the file and the reason.
- **MENUBAR-069** — **Agents** must give `file`, a full path, since the box is for the user. The file must be in a folder
  that the agent may use, by its name and by where links lead (AGENTS.md rule 63). The command is harmless otherwise: it
  changes a document as typing does and can be undone. Its result is the number of an operation, whose end
  `editor.agent-commands` tells.

### Tools menu

- **MENUBAR-033** — The Tools menu contains, in this order (same notation as MENUBAR-020 and MENUBAR-028; capture). The
  pointer was on Options..., so that row is highlighted (MENUBAR-014):

  | Row | Label | Shortcut | Icon | Command |
  |---|---|---|---|---|
  | 1 | Get Tools and Features... | | none | none yet |
  | 2 | Manage Preview Features | | none | none yet |
  | — | | | | |
  | 3 | Connect to Database... | | plug in front of a database cylinder, light gray and blue | none yet |
  | 4 | Connect to Server... | | plug in front of stacked server units, light gray and blue | none yet |
  | — | | | | |
  | 5 | [Database Server] ▸ | | none | none yet |
  | — | | | | |
  | 6 | Code Snippets Manager... | Ctrl+K, Ctrl+B | dotted square outline, light gray | none yet |
  | — | | | | |
  | 7 | Choose Toolbox Items... | | none | none yet |
  | — | | | | |
  | 8 | NuGet Package Manager ▸ | | none | Manage NuGet Packages for Solution... `packages.manage-solution` (NUGET-093) |
  | — | | | | |
  | 9 | Create GUID | | none | none yet |
  | 10 | Error Lookup | | none | none yet |
  | 11 | External Tools... | | none | none yet |
  | — | | | | |
  | 12 | Theme ▸ | | none | none yet |
  | 13 | Command Line ▸ | | none | none yet |
  | 14 | Import and Export Settings... | | none | none yet |
  | 15 | Customize... | | none | none yet |
  | 16 | Options... | | gear, light gray | `tools.options` |

  Rows that installed extensions and the user's own external tools added to the captured menu are left out; extensions'
  rows stood in groups of their own between rows 2 and 3, external tools before row 11. Row 5 carries the name of a
  database product in the capture; Rustide shows "Database Server" (AGENTS.md rule 19; open question 9).
  On Linux, Rustide's own row Show in Application Menu (MAINWIN-050) stands in a group of its own between rows 11 and 12
  (decision, 2026-12-24).
- **MENUBAR-034** — **Options...** opens the options window
  ([../options/options-window.md](../options/options-window.md), OPTIONS-001). It is always enabled (inferred). An agent
  cannot run it (OPTIONS-080). All other rows are listed, registered as not implemented and drawn in red (NOTDONE-001,
  NOTDONE-002); what they do is not specified here.

### Test menu

- **MENUBAR-035** — The rows of the Test menu, their groups, shortcuts and icons are TESTEXP-071 of
  [../test/test-explorer.md](../test/test-explorer.md) (operator's capture of 2026-12-22, 2026-12-22-15-25-26.png). The
  Test Explorer adds them; without it the menu holds only what other features add, and its title is drawn in red while
  none of its rows works (NOTDONE-002).

### Rows for code coverage

- **MENUBAR-050** — Code coverage ([../test/code-coverage.md](../test/code-coverage.md)), which the product gets from an
  extension, adds these rows:

  | Menu | Label | Shortcut | Icon | Command |
  |---|---|---|---|---|
  | View > Other Windows | Code Coverage | | as in that spec | `view.code-coverage` |
  | Test | Toggle Coverage Marks, with a check mark while they are on | | as in that spec | `code-coverage.toggle-marks` |
  | Test | Clear Coverage Results | | as in that spec | `code-coverage.clear` |

  The first stands in its alphabetical place among the rows of that submenu (decision). *Revised (observed 2026-12-24)*:
  that submenu is not alphabetical; the row stands after Containers (MENUBAR-053). The other two are a group of
  their own at the end of the Test menu (decision, operator asked; the extension has them in the Tools menu, capture).
  The other rows of both menus are not captured.

## Measurements

The captures are at the same scale as the main window capture (1920 × 1040, likely 100% display scaling, inferred);
sizes are image pixels. Colors are single-pixel samples (System.Drawing GetPixel).

| Item | Value | How measured |
|---|---|---|
| Top-level item padding | 10 px each side of the label | label extents against the highlight box |
| Top-level highlight box | x 34–71 for "File", y 7–24 (18 px) | pixel row and column |
| Label cap height | 9 px (y 11–19) | glyph rows |
| Access key underline | 1 px at y 21, under the letter only | pixel row |
| Label positions in the strip | File 44, Edit 82, View 122, Git 167, Project 202, Build 259, Debug 306, Test 361, Analyze 401, Tools 462, Extensions 509, Window 585, Help 649 (left edge of the text, x) | pixel extents |
| File drop-down | x 34–348, y 24–443 including the border (315 × 420 px) | pixel row and column |
| Shadow | 4 px right and bottom: #151515, #171717, #1A1A1A, #1D1D1D outward | pixel row and column |
| Padding above first and below last row | 2 px | pixel column |
| Row height | 22 px | row pitch |
| Separator slot | 5 px, line in the middle | row pitch around separators |
| Icon | 16 px box centered in a 30 px column, x 41–56 in the File menu | glyph extents |
| Label start | 35 px from the menu's left border (x 69 in File, x 381 in Open) | glyph extents |
| Shortcut column | x 263 in File, x 514 in Open; 38 px after the longest label | glyph extents |
| Right padding | 20 px from the end of the longest shortcut to the right border | glyph extents |
| Submenu arrow | 4 × 7 px, x 334–337, right edge 11 px inside the border | pixel columns |
| Separator line | from 31 px to 4 px inside the borders (x 65–344 in File) | pixel row |
| Row highlight box | inset 3 px from the side borders, full row height (x 37–345, y 49–70 for Open) | pixel row and column |
| Open submenu | x 346–625, y 49–169 including the border (280 × 121 px) | pixel row and column |
| Strip label, rest | brightest sample #D6D6D6 | pixel sample |
| Strip item highlighted | fill #3D3D3D, border #707070, label #FAFAFA | pixel sample |
| Strip item open | fill #2E2E2E, border #424242, label #D6D6D6 | pixel sample |
| Row highlighted | fill #3D3D3D, border #707070, label and shortcut #FAFAFA, arrow #D6D6D6 | pixel sample |
| View drop-down | 316 × 740 px including the border (separate capture, same scale assumed); 32 rows, 6 separators | pixel row and column; rows × 22 + separators × 5 + 2 × 2 padding + 2 border = 740 |
| View menu shortcut column | 40 px after the end of the longest label ("[database object explorer]" row), within a pixel or two of the File menu's 38 px given glyph edge sampling | glyph extents |
| Disabled row label and shortcut | brightest sample #5C5C5C (same as THEMEDARK-024) | pixel sample |
| Disabled row icon | brightest samples #5B5B5B (All Windows) and #4C4C4C (Navigate Forward), against #E4E4E4 for the enabled Full Screen icon and #5DB9FF for the enabled Navigate Backward icon | pixel sample |
| View menu separator line | #3D3D3D (THEMEDARK-022) | pixel sample |
| Edit drop-down | 288 × 559 px including the border (a crop of the window's left end, same scale); 24 rows, 5 separators | pixel row and column; 24 × 22 + 5 × 5 + 2 × 2 padding + 2 border = 559 |
| Edit menu columns | label 35 px from the left border; shortcuts 38 px after the longest label (Undo Last Global Action); right border 20 px after the longest shortcut (Ctrl+Shift+V); submenu arrow 4 × 7 px, right edge 11 px inside the border; all as in the File menu | glyph extents |
| Edit menu icons | Undo and Redo 12 × 14 px, 9 px from the left border; Cut 10 × 14, Copy 14 × 14, Paste 13 × 16, Delete 13 × 13, Select All 9 × 13 px | pixel extents |
| Edit menu disabled rows | label and shortcut #5C5C5C, icon #5B5B5B (THEMEDARK-024, THEMEDARK-141) | pixel sample |
| Edit item box, menu open | 40 × 17 px above the menu, its left border the menu's left border | pixel row and column |
| Tools drop-down | 330 × 584 px including the border, with the rows of extensions and external tools; row height, separators and highlight as in the File menu | pixel row and column |

## Edge cases

- A command Rustide does not support yet is shown disabled, never as a working item (AGENTS.md rule 30).
- A menu taller than the screen, or a submenu with no room on the right: not observed.
- Long document names in "Save Customer.cs" and "Move Customer.cs into": not observed; the menu widens to fit
  (follows from MENUBAR-011).
- View menu rows for tool windows Rustide does not have yet are shown disabled or marked unsupported, never as working
  items (AGENTS.md rule 30).
- Which View menu rows are disabled depends on context: in the capture All Windows, Navigate Forward and Property
  Pages were disabled. Property Pages is enabled for a selected project (MENUBAR-024); when All Windows is enabled was
  not observed.
- Going from one situation to another while a menu is open: not observed. The menu that is open stays as it was opened
  (decision).

## Out of scope

- The contents of every other top-level menu and of the New, Add, Recent Files and Move into submenus, and of the Edit
  menu's submenu with the repeated edit.
- What each File menu command does, what each View menu command does beyond showing a tool window (MENUBAR-026), and
  what the Edit menu rows without a command do.
- Menu customization.

Not visible in the captures: the other menus' contents; mouse hover on a top-level item while no menu is open;
access key underlines inside a drop-down; the submenu of Find Results open.

## Open questions

1. The captured shortcuts (for example Ctrl+W, S for Solution Explorer and Ctrl+W, E for Error List) differ from the
   defaults that the public keyboard shortcut list gives for its General profile (Solution Explorer Ctrl+Alt+L,
   Error List Ctrl+\, E, Output Ctrl+Alt+O, Properties Window F4, Toolbox Ctrl+Alt+X, Class View Ctrl+Shift+C, Object
   Browser Ctrl+Alt+J, Server Explorer Ctrl+Alt+S, Call Hierarchy Ctrl+Alt+K, Bookmark Window Ctrl+K, Ctrl+W, Task
   List Ctrl+\, T, Code Definition Window Ctrl+\, D, Notifications Ctrl+W, N; Navigate Backward, Navigate Forward,
   Full Screen, All Windows, Property Pages, Test Explorer and rows 6 and 8 match). The same page says that in the C# profile Ctrl+W
   does not close a document, which fits the captured Ctrl+W chords. Answered by the operator (2026-12-17): Rustide
   uses the shortcuts the capture shows.
2. Row 10 is a third-party AI assistant's chat window. Does Rustide have a row here at all? *Answered (operator,
   2026-12-18):* no (MENUBAR-024).
3. Row 8's label contains a database product name (rule 19); rows 4, 5 and the "Git" menu use the name of the Git
   version control tool, which the strip already uses (MENUBAR-001). Please confirm which of these labels Rustide may
   use and record our names in docs/feature-names.md. *Answered for row 6, Team Explorer (operator, 2026-12-18):* it is
   left out (MENUBAR-024). *Row 8 needs no name any more (2026-12-24):* it is left out (MENUBAR-024).
4. Please capture the Find Results, Other Windows and Toolbars submenus open.
   **Observed 2026-12-24:** Two of the three, opened from the View menu with a C# document active.
   - **Other Windows:** Command Window (Ctrl+W, A), Data Sources (Shift+Alt+D); separator; Load Test Runs; separator; a
     window for database operations, Containers (Ctrl+K, Ctrl+O), a search window of a cloud monitoring service, Resource
     Explorer, Endpoints Explorer, Web Publish Activity, Task Runner Explorer (Ctrl+Alt+Bkspce), Package Manager Console,
     Stack Trace Explorer (Ctrl+E, Ctrl+S), the window of a code coverage extension, Browser Link Dashboard, Document
     Outline (Ctrl+W, U), a window for tunnels to a cloud service, Resource View (Ctrl+W, R), F# Interactive (Ctrl+Alt+F),
     C# Interactive; separator; Code Metrics Results. Every row but C# Interactive has an icon. Which rows are there depends
     on what is installed. Capture 2026-12-24-00-42-33.png.
   - **Toolbars:** one row for each toolbar, in alphabetical order, without icons and shortcuts, a check mark in the icon
     column of each toolbar that is shown (Standard and Text Editor): a cloud monitoring service, Build, Compare Files,
     Debug, Debug Location, tunnels, Dialog Editor, Formatting, HTML Source Editing, Image Editor, Layout, Query Designer,
     Ribbon Editor, Source Control, a second source control service, Standard, Table Designer, Text Editor, View Designer,
     Web One Click Publish, XML Editor; separator; "Customize...". The same menu opens by a right click on the toolbar.
     Captures 2026-12-24-00-42-36.png and 2026-12-24-00-38-56.png (right click, with its end).
   - **Find Results** was not in the View menu at all. No search had been run in this session, so the row probably comes
     with the first results (inferred); a search was not run, because it would change what the operator's search window
     remembers. That submenu stays open.
   *Differs from MENUBAR-024*, where row 22 is always there. *Now in* MENUBAR-024 and MENUBAR-053 to MENUBAR-055.
5. (Observed, 2026-12-18: with no solution open the product's menu strip has no Build and no Test menu.) The capture
   shows the View menu with a code document active. Which rows change with no solution or no document open (for example
   Open and Open With...)?
   **Observed 2026-12-24:** Rows go away, others stay and are disabled.

   | Menu | Document active | No document, project selected in Solution Explorer | No solution |
   |---|---|---|---|
   | View: Open, Open With... | there | not there | not there |
   | View: Navigate Backward | enabled | enabled | disabled |
   | View: Property Pages | disabled | enabled | disabled |
   | View: all other rows | as MENUBAR-024 | the same | the same |
   | Edit: Go To Base, Show Clipboard History, Duplicate, and the rows after Select All but Advanced and Bookmarks | not looked at here | not there | not there |
   | Edit: Undo, Redo, both global rows, Select All | not looked at here | disabled | disabled |
   | Edit: clipboard rows | not looked at here | Cut, Paste, Remove; no Copy | Cut, Copy, Paste, Delete, all disabled |
   | File: Add | not looked at here | there | not there |
   | File: Close | not looked at here | disabled | disabled |
   | File: Close Solution | not looked at here | enabled | disabled |
   | File: Save | not looked at here | names the project, enabled | "Save Selected Items", disabled |
   | File: Save ... As, Page Setup, Print | not looked at here | disabled | disabled |
   | File: Save All | not looked at here | enabled | enabled |

   So the rows about a file go by what is selected in the window with the focus, not only by the active document. Without a
   solution the menu strip has no Build and no Test menu, as seen before. Captures 2026-12-24-00-42-19.png (document),
   2026-12-24-00-43-17.png, 2026-12-24-00-43-21.png and 2026-12-24-00-43-25.png (no document), 2026-12-24-00-43-55.png,
   2026-12-24-00-43-59.png and 2026-12-24-00-44-03.png (no solution).
   *Differs from MENUBAR-021* only in the wording for a selected project, which FILECMD-023 already covers. *Now in*
   MENUBAR-021, MENUBAR-024, MENUBAR-030 and MENUBAR-052. Two things are not taken over yet: the menu strip without Build
   and Test (MENUBAR-001), and that Save was enabled for a selected project, while FILECMD-023 asks for unsaved changes
   (whether the project had any was not noted).
6. The Edit menu capture shows Ctrl+E, V for Duplicate; Rustide has Ctrl+D, from the public list of default shortcuts
   (EDITOR-106). Which one should Rustide have, or both? *Decided (operator, 2026-12-24):* Ctrl+E, V alone, since Ctrl+D
   begins the shortcuts of the debugger (MENUBAR-029, DEBUGRUN-013).
7. Please capture the Edit menu's submenus open, one by one: Advanced, Outlining, the completion submenu and Multiple
   Carets first, since Rustide has commands for them (MENUBAR-031). *Answered (observed, 2026-12-19):* MENUBAR-031.
8. Which name should the submenu of row 22 have? Default: "Repeated Edit Suggestions" (MENUBAR-032).
9. Which name should row 5 of the Tools menu have? Default: "Database Server" (MENUBAR-033).
10. Does a toolbar that was hidden stay hidden after a restart? *Answered (decision, 2026-12-24):* yes. Which toolbars are
    shown is kept with the window layout, and Reset Window Layout shows Standard again. Not observed in the product.
11. How does the list of Show Clipboard History look and work (row 15 of the menu Edit, Ctrl+Shift+V)?
    **Observed 2026-12-29** (dark theme, 100%, editor at 90%; captures in `plan/inspiration/observer-2026-12-29/`):
    - **Place and look:** a list directly below the line of the caret, its left edge at the caret; it is not moved when
      it does not fit and may reach beyond the lower edge of the main window (2026-12-29-18-13-34.png). At its top left
      stands a small tab with the word "Clipboard", 78 × 22 px; below it the list, 358 px wide, with rows of 22 px and 5
      px of room above and below them. Fill #2E2E2E, border 1 px #ACACAC, the chosen row #3D3D3D
      (2026-12-29-18-13-51.png).
    - **A row** has its number, with an underline and a colon, 40 px from the border, then the text on one line: spaces
      as raised dots, the breaks between lines left out, and after about 40 characters three dots
      (2026-12-29-18-12-19.png). The font is that of the user interface.
    - **The whole text** of the chosen row stands in a box beside the list, level with the row: 2 px right of it, or
      left of it, also where there was room at the right (2026-12-29-18-15-10.png), fill #424242, all lines below each
      other, up to 28 lines seen. A single long line is cut off there too, after about 90 characters.
    - **How many:** nine, the newest first; older ones drop out. The same text copied twice is there twice
      (2026-12-29-18-14-33.png).
    - **Keys:** the first row is chosen at first. Down and Up move, and Up on the first row goes to the last
      (2026-12-29-18-13-52.png). Enter puts the chosen text in at the caret; a digit does so at once
      (2026-12-29-18-13-39.png); so does a click (2026-12-29-18-14-35.png). A letter does nothing
      (2026-12-29-18-13-54.png). Pressing Ctrl+Shift+V again leaves the list as it is and does not go to the next row
      (2026-12-29-18-12-42.png). Esc closes it, and so does a click into the text (2026-12-29-18-12-43.png,
      2026-12-29-18-13-42.png).
    - **After choosing,** the text put in is on the clipboard, and the list begins with it the next time: it is turned
      round, so that the entries which stood above the chosen one stand at its end in their old order
      (2026-12-29-18-15-00.png, 2026-12-29-18-15-10.png).
    - **Other programs:** what another program put on the clipboard is not in the list (2026-12-29-18-12-40.png); tried
      with a script, not with Notepad. Opening the list already replaces it: the clipboard then holds the first entry,
      also when the list is closed by Esc and nothing was chosen. So the other program's text is lost by looking.
    - Not looked at: the row and the key while nothing was copied yet, and what is offered after the program was started
      again.
    - *Settled 2026-12-29:* MENUBAR-057 to MENUBAR-062 follow this. Different on purpose: opening the list never changes the
      clipboard, and the list opens above the line where it has no room below.
