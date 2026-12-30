# Solution Explorer toolbar

Observed in: Visual Studio 2022 (version not recorded), Windows, Dark theme as captured
Observer: agent session, 2026-12-17; Back, Forward and Home (SETOOL-015 to SETOOL-020) by an agent session, 2026-12-18,
from the captures of our own sample solution that the Observer of [search.md](search.md) took
Sources: operator-provided captures of the product (not kept in the repository) and the operator's reading of the
toolbar tooltips; our own captures of our own sample solution (not kept in the repository);
https://learn.microsoft.com/en-us/visualstudio/ide/use-solution-explorer ;
https://learn.microsoft.com/en-us/visualstudio/ide/file-nesting-solution-explorer ;
https://learn.microsoft.com/en-us/visualstudio/ide/default-keyboard-shortcuts-in-visual-studio

## Summary

The toolbar is the row of small icon buttons between Solution Explorer's title bar and its search box. It holds the
commands that change what the tree shows (views, filters, collapse, show all files, file nesting) and quick access to
properties and preview. A user reaches for it to tidy the tree, find the file being edited, or see files the project
does not include.

## Requirements

### Layout

- **SETOOL-001** — The toolbar is one row of icon buttons, left-aligned, directly below the title bar and above the
  search box, on the tool window's background.
- **SETOOL-002** — By default (captured with a project selected, and with no visible selection), the buttons are, from
  left to right, in four groups separated by thin vertical separator lines:
  1. Switch Views
  2. Pending Changes Filter (with a dropdown arrow), Sync with Active Document, Collapse All, Show All Files
  3. File Nesting (with a dropdown arrow)
  4. Properties, Preview Selected Items

  Show All Files is only there while something in a project, or the project or solution, is selected: with a solution
  folder or a file in one selected, the button is missing and the others move up. Without a solution only Properties is
  there (observed, 2026-12-19).

  *Revised (2026-12-18):* these are the buttons until the first search; from then on three more stand before Switch
  Views (SETOOL-015).
- **SETOOL-003** — A button with a dropdown shows a small downward-pointing filled triangle directly to the right of
  its icon, as part of the same button.
- **SETOOL-004** — Buttons show only an icon, no text.
- **SETOOL-005** — Each button has a tooltip. Where the command has a shortcut, the tooltip shows it in parentheses
  after the label. The tooltips are:

  | Button | Tooltip |
  |---|---|
  | Back | "Back to the previous view" (our own words) |
  | Forward | "Forward to the next view" (our own words) |
  | Home | "Show the whole solution" (our own words) |
  | Switch Views | Our own wording, saying that it switches between the solution view and the other available views. |
  | Pending Changes Filter | "Pending Changes Filter (Ctrl+[, P)" |
  | Sync with Active Document | "Sync with Active Document (Ctrl+[, S)" |
  | Refresh | "Refresh" (decision) |
  | Collapse All | "Collapse All" |
  | Show All Files | "Show All Files" |
  | File Nesting | Our own wording that says whether file nesting is on and names the active nesting settings, for example "File nesting: on. Settings: Default". While it is off, the wording says only that, and names no settings (observed 2026-12-23). |
  | Properties | "Properties (Alt+Enter)" |
  | Preview Selected Items | "Preview Selected Items" |

- **SETOOL-006** — The set of buttons depends on the selected node. With a node from a source-hosting integration
  selected (out of scope, see `tree.md`), a **Refresh** button (a blue circular arrow) appears between Sync with
  Active Document and Collapse All, and Show All Files is not shown. Public documentation says Refresh appears only
  when a node that can be refreshed, such as a dependency, is selected.
  *Revised (observed 2026-12-23, question 8):* Refresh is there while a project of the older format or something in its
  References node is selected, and Show All Files stays beside it. For a project of the .NET SDK style, its Dependencies and
  packages there is no Refresh. What it does was not observed: it is not implemented yet and marked so (AGENTS.md rule 30).
- **SETOOL-023** — **Show All Files** is there when nothing is selected (SETOOL-002) and missing while the selected project is
  still being loaded, as for one that could not be loaded (decision). For an unloaded one SETOOL-027 holds.

- **SETOOL-022** — **When the window is too narrow** for all buttons, those that do not fit are left out from the right, and a
  small mark of two light gray triangles pointing right stands at the right end. A click on it opens a bar below, at the
  right edge, with the missing buttons in one row, looking and working as they do in the toolbar (observed 2026-12-23,
  question 9). The bar closes after a button in it was used, with Escape and with a click elsewhere (decision). A separator
  never stands at the end of what is left (decision).
  - The bar also closes when the window becomes wide enough for all buttons. While a list opened from it is open, it
    stays, and closes with the list. A click on a disabled button leaves it open. The focus goes back to where it was
    (decision).
  - The mark has the tooltip "More buttons". It is marked as not implemented while one of the buttons behind it is, so
    that this shows without opening the bar (NOTDONE-003, decision).
  - Opening and closing the bar are the commands `solution-explorer.toolbar-overflow`, which fails while every button is
    shown, and `solution-explorer.close-toolbar-overflow`. The state `solution-explorer.tree` lists every button in
    `toolbar` as before, and has `toolbarOverflow` with `leftOut`, the commands of the buttons that were left out when
    the window was drawn last, and `isOpen` (decision).
  - Toolbars of other tool windows that do the same refer to this requirement. A search box at the end of a toolbar gets
    narrower first, down to a least width, and is left out last (decision).

### Buttons

- **SETOOL-007** — **Collapse All** collapses the nodes of the tree (public documentation: it collapses the file view).
  *Revised (observed 2026-12-23, question 5):* the solution stays expanded with its direct children, all of them collapsed,
  and so are the nodes inside them when they are expanded again. When the selected row is hidden by this, the nearest row
  above it in the tree that is still shown is selected (observed that the selection stays on a shown row; which one is a
  decision).
- **SETOOL-008** — **Show All Files** is a toggle. When on, the tree also shows files and folders on disk that the
  project does not include (public documentation; SETOOL-024).
- **SETOOL-024** — **What Show All Files shows** (observed 2026-12-30). It is on or off for each project by itself, and the
  button shows the state of the project the selection is in. For a project where it is on, the tree also has:
  - every file and folder below the project's folder that the project does not include: `bin` and `obj`, excluded files
    (FILEOP-220) and empty folders, the last without a chevron. The project file itself is not among them;
  - an **Imports** node after Dependencies, in a .NET SDK-style project, with the files that the project file imports. *Waits:* the language host does not say yet which files these are.

  They stand in the alphabetical order of the other folders and files, with an outline of light gray dots as their icon,
  whatever their type, and the usual near-white text. A status glyph of source control stands before them as before other
  rows. Their menus are those of SECTX-041.

  In detail (decision, 2026-12-30):
  - With the solution selected, the button is there and disabled. With several projects in the selection it turns all of them on, unless all
    are on already: then it turns them off.
  - The disk is read in the background, and only the folders that are open in the tree, so a `bin` with 100,000 files costs nothing
    until it is opened. The search finds only what was read.
  - These folders are followed (OUTSIDE-001): what another program makes or deletes there appears and goes.
  - A link to a folder has no chevron and is not opened, since it can lead back to a folder above it.
  - What the project does not include is no part of it for anything else: Save and a search in the files of the project leave it out.
  - An agent can switch it for projects in the folders it may use. `solution-explorer.tree` says of each row whether it is outside the
    project (`isExcluded`). A row whose file an agent may not use has no key and no text for it, only `isWithheld` (FILEOP-217).
- **SETOOL-025** — **Turning it off** takes these rows away again; if one of them was selected, the row above it is selected
  (observed 2026-12-30).
- **SETOOL-026** — **It is remembered** for each project: after opening the solution again the same projects show all their
  files (observed 2026-12-30). SOLSTATE-015 says where.
- **SETOOL-027** — **An unloaded project has no Show All Files** (decision, 2026-12-30). The button is disabled while the selection is in
  one, nothing of its folder is shown, read or followed, and the choice is neither lost nor forgotten on the disk: once the project is loaded
  again, all its files are shown again, as they are then.
- **SETOOL-028** — **What other programs make and delete** while all files are shown (decision, 2026-12-30) belongs to the project at once, and not only
  when it has been read again, as far as its patterns take it. A folder that is moved in or copied from elsewhere counts with everything in it, empty
  folders too, but for what the project leaves out; a link is not followed. With a folder that goes, everything goes that the project had there. When the
  operating system has lost changes, the whole folder of the project is looked at. What the patterns do not take is shown as outside of the project.
- **SETOOL-009** — **File Nesting** is a toggle with a dropdown. While file nesting is on, the button is drawn in its
  checked state: a lighter fill and a one-pixel accent-colored border around the icon, but not its dropdown arrow. Its
  dropdown chooses the nesting settings (see `file-nesting.md`). *Revised (observed 2026-12-23):* the arrow is outside the
  box.
- **SETOOL-021** — **Look of the buttons.** Each button is 22 px wide, with an arrow wider, and 24 px high with its 1 px
  border. Under the pointer, pressed, checked, and checked under the pointer they look as MAINWIN-040, MAINWIN-043 and
  MAINWIN-053 say (observed 2026-12-23).
- **SETOOL-010** — **Switch Views** switches between the solution view and the other available views (public
  documentation names the folder view). In milestone 1 the folder view is in the backlog; the button is shown and
  marked unsupported (AGENTS.md rule 30) until it lands.
- **SETOOL-011** — **Pending Changes Filter** filters the tree to files with source control changes; its dropdown
  offers other filters (public documentation: open files or files with pending changes; the open files filter's
  shortcut is Ctrl+[, O). In milestone 1 it is shown and marked unsupported.
- **SETOOL-012** — **Sync with Active Document** (Ctrl+[, S) selects, in the tree, the file of the active editor. In
  milestone 1 there is no editor; the button is shown and marked unsupported.
- **SETOOL-013** — **Properties** (Alt+Enter) shows the selected node's properties. In milestone 1 it is shown and
  marked unsupported.
- **SETOOL-014** — **Preview Selected Items** switches the setting `solution-explorer.preview-selected-files` (OPTENV-014),
  on by default (decision of the operator; the captured page shows it off), and looks pressed while it is on (decision). While it is on, selecting a file in the tree, by a click or
  with the arrow keys, shows it in the preview tab (DOCWELL-050), and the focus stays in the tree. Switching it on shows
  the file that is selected (decision). Opening a file as before, such as by a double click, gives it an ordinary tab. That a
  click with Alt selects without showing, as the product's option says, is not built yet. For an agent the command
  `solution-explorer.select-node` does the same as a click. The setting `document-well.open-new-files-as-preview`
  goes before it: while that is off, selecting shows nothing (the product's option depends on that one).

### Back, Forward and Home

These three move through the search history, which is specified in [search.md](search.md) (SESEARCH-090 to
SESEARCH-099). They are not Navigate Backward and Navigate Forward of the main toolbar, which move between places in
documents and tool windows ([navigation-history.md](../shell/navigation-history.md)), although their arrows look the
same.

- **SETOOL-015** — **Place.** **Back**, **Forward** and **Home**, in this order, stand at the left end of the toolbar,
  before Switch Views and in the same group: there is no separator between Home and Switch Views (observed). Each is an
  ordinary 22 px button without a drop-down arrow, and the other buttons move 66 px to the right (observed).
- **SETOOL-016** — **When they show.** They are missing until the first search starts, then appear together, and stay
  after the search is cleared (observed). Closing the solution or opening another takes them away until the next search
  (observed). After a restart they are missing again (observed).
- **SETOOL-017** — **When they are enabled.** Back is enabled when there is a place to go back to and Forward when there
  is one to go forward to (SESEARCH-093; observed). Home is always enabled (observed, also with the full tree shown).
  So:

  | Situation | Back | Forward | Source |
  |---|---|---|---|
  | after the first search | enabled | disabled | observed |
  | after clearing it | disabled | enabled | observed |
  | after Home from a search | enabled | disabled | observed |
  | after Back from there, with the search shown | enabled | enabled | observed |

- **SETOOL-018** — **What they do.** A click on Back, Forward or Home does what SESEARCH-093 and SESEARCH-094 say. The
  keyboard focus stays where it was, in the document, the tree or the search box (decision; in the product a click on
  any of the three moves it to the tree, from the document and from the search box alike, observed). A disabled button
  does nothing. Unlike other clicks into a tool window (NAVHIST-024), a click on these three records no place in the
  navigation history (SESEARCH-090). Under the pointer and pressed they look like every other toolbar button
  (MAINWIN-043; observed for Forward and Home under the pointer).
- **SETOOL-019** — **No shortcuts.** The documentation lists none for them (documented: its Solution Explorer shortcuts
  do not include them), and Rustide binds none. The mouse's side buttons stay with the navigation history, also over
  Solution Explorer (NAVHIST-039).
- **SETOOL-020** — **Commands.** Back, Forward and Home are three commands that also work headless and through MCP, with
  the same effects as the buttons (AGENTS.md rules 22, 61 and 62; not an observation). A command with nowhere to go
  gives an agent a result saying that it did not run and shows a person no message, as in NAVHIST-033; the same holds
  for Home while the full tree is shown and the box is empty (inferred). The toolbar's state lists the three buttons
  only while they show, each with its command, tooltip, `isImplemented` and whether it is enabled (NOTDONE-006); they
  are implemented, so not red.

## Icons

Rustide draws its own icons (AGENTS.md rule 16). Metaphors and dominant colors seen:

| Button | Metaphor and dominant colors |
|---|---|
| Back, Forward | The same glyphs as Navigate Backward and Navigate Forward, enabled and disabled (NAVHIST-002): a blue ring with an arrow to the left or right, dark gray when disabled. Rustide uses its own drawings of those. |
| Home | The front of a small house in light gray outline: a pitched roof that sticks out over the walls, and a door opening at the bottom center, with a slightly lighter dark fill. |
| Switch Views | A light gray page with text lines, with the violet solution emblem at its lower left. Our emblem must be our own. |
| Pending Changes Filter | A light gray clock face with a small blue funnel above it. |
| Sync with Active Document | Two light gray horizontal arrows, one pointing left above one pointing right. |
| Refresh | A blue circular arrow. |
| Collapse All | Two light gray upward chevrons stacked. |
| Show All Files | Two overlapping light gray rectangles, one in front of the other. |
| File Nesting | Small light gray boxes joined by a tree-shaped line (a hierarchy). |
| Properties | A light gray wrench, diagonal. |
| Preview Selected Items | A light gray horizontal rectangle (like a tab) with a small yellow spark at its right. |
| Dropdown arrow | A small light gray filled triangle pointing down. |
| Mark for the buttons that do not fit (SETOOL-022) | Two small light gray filled triangles pointing right, side by side. |

## Measurements

Display scaling of the captures is unknown; sizes are image pixels as measured. Colors by single-pixel sampling of
the PNG captures.

| Item | Value | How measured |
|---|---|---|
| Toolbar band height (title bar bottom to search box top) | about 31 px | pixel rows, docked capture |
| Icon size | 16 × 16 px | extent of drawn icons |
| Button box, also the checked one of File Nesting | 22 × 24 px including its 1 px border, without the dropdown arrow | pixel rows and columns, 2026-12-23 |
| Checked button fill, Dark | #2E2E2E | pixel sample |
| Checked button border, Dark | #7160E8 (accent) | pixel sample |
| Separator, Dark | #3D3D3D, 1 px wide, 20 px tall, vertically centered | pixel column |
| Dropdown arrow, Dark | #D6D6D6, about 4 px wide | pixel sample |
| Icon strokes, Dark | light gray, about #E1E1E1 to #E4E4E4 | pixel sample |
| Distance between icon centers inside a group | about 22 px | icon positions |
| Back, Forward, Home | buttons 22 px wide, directly next to each other; glyphs 13 × 13, 13 × 13 and 16 × 14 px | pixel extents |
| Home under the pointer | box 22 × 24 px, fill #3D3D3D, border #707070, as THEMEDARK-103 | pixel row and column |
| Back and Forward, Dark | enabled brightest #51B4FF, disabled brightest #3E3E3E, as THEMEDARK-106 and THEMEDARK-107 | pixel sample |
| Home, Dark | roof #D3D3D3, walls #B2B2B2, inside #2E2E2E (THEMEDARK-123) | pixel sample |

## Edge cases

- The Refresh button appears and Show All Files disappears depending on the selected node (SETOOL-006).
- No solution open: Back, Forward and Home are missing (SETOOL-016).
- A search is cleared while it is still running: Forward starts it again (SESEARCH-095, SESEARCH-096; inferred).

## Out of scope

- What the Pending Changes Filter, Sync with Active Document, Properties and Preview Selected Items do (backlog:
  source control, document editor, Properties window). Only their presence and unsupported marking are in scope.
- The folder view behind Switch Views (backlog).
- Back, Forward and Home for the product's other views of the tree, such as Scope to This: they come with those views.

## Open questions

1. Public documentation lists Back, Forward and Home buttons before Switch Views. They are not in the captures. Do
   they appear only after **Scope to This**? Please capture the toolbar after Scope to This on a folder. *Partly answered
   (2026-12-18):* they are missing after a start and appear, before Switch Views, with the first search, and then stay
   (SETOOL-015, SETOOL-016). Scope to This was not tried.
   **Observed 2026-12-23:** yes, also after **Scope to This**. The chosen folder becomes the root row, without a chevron
   and selected; its children start one step to the right, and the other rows are gone. The same three buttons appear at
   the left end, before Switch Views, with Back and Home enabled and Forward disabled. Back shows the whole tree again and
   enables Forward, Forward goes to the folder again, Home shows the whole tree and leaves Back enabled. After Back and Home
   the folder is the selected row (2026-12-23-23-45-35.png, 2026-12-23-23-45-53.png, 2026-12-23-23-46-01.png,
   2026-12-23-23-46-07.png). So they serve Scope to This as they serve a search.
2. Which buttons are disabled (rather than hidden) with no solution open, with no selection, and with several nodes
   selected? How does a disabled button look? *Answered in part (observed, 2026-12-19):* with no solution open only the
   wrench of Properties is left, and the search box is gone too.
   **Observed 2026-12-23 (in part):** the only button seen disabled was Sync with Active Document, while no document was
   open: its two arrows are #4F4F4F instead of the light gray. Show All Files is missing, not disabled, when a solution
   folder is among several selected rows, or an unloaded project is selected; with two projects selected it is there
   (2026-12-23-23-25-48.png, 2026-12-23-23-25-49.png). A tree without any selection was not tried.
3. How do buttons look on hover and while pressed? Please capture a hovered button and a hovered checked button.
   **Observed 2026-12-23** (22 × 24 px boxes with a 1 px border):

   | State | Fill | Border |
   |---|---|---|
   | Under the pointer | #3D3D3D | #707070 |
   | Pressed | #2E2E2E | #707070 |
   | Checked | #2E2E2E | #7160E8 |
   | Checked, under the pointer | #333333 | #707070 |

   A button with an arrow gets one box around both parts under the pointer, with a 1 px line of #666666 between them. The
   checked box of File Nesting is around the icon only, not the arrow: *differs from SETOOL-009*
   (2026-12-23-23-31-17.png, 2026-12-23-23-31-21.png, 2026-12-23-23-31-24.png, 2026-12-23-23-31-25.png).
4. Show All Files: how do files that are not in the project look (icon, text color, dotted outline)? Is the button
   drawn checked while it is on? Is its state remembered per solution?
   **Observed 2026-12-23:**
   - The button is drawn checked while it is on (as in question 3).
   - It is on or off for each project on its own: switched on with a library selected, it showed that library's files only.
   - A folder that is not in the project has the outline of a folder in light gray dots without a fill, a file the outline of
     a page in dots, whatever its type. Their text is the usual near-white. A C# file that is not in the project has no
     chevron. They stand among the other folders and files in alphabetical order (`bin`, `Many`, `Mixed`, `obj`; then
     `Excluded.cs`, `Lamp.cs`). A folder whose name begins with a dot appears as well.
   - A further node, **Imports**, appears after Dependencies in a .NET SDK-style project, with a page and a small blue
     arrow as its icon.
   - With the solution selected, the button was drawn checked before it had ever been used; what that says was not found.
   (2026-12-23-23-40-52.png, 2026-12-23-23-41-01.png, 2026-12-23-23-45-35.png)
   **Observed 2026-12-30** (captures in `plan/inspiration/observer-2026-12-30/`): SETOOL-024 to SETOOL-026.
   - On for a library: 2026-12-30-04-29-05.png; `bin` and `obj` expanded: 2026-12-30-04-29-23.png. The other two projects
     showed nothing more. Imports had `Sdk.props` and `Sdk.targets`, each with a chevron (2026-12-30-04-29-40.png).
   - The button followed the selection to another project only after about a second (2026-12-30-04-29-13.png).
   - The menus of a file and of an empty folder outside the project have Include In Project where the others have Exclude From
     Project, and no Collapse All Descendants as long as there is nothing to collapse (2026-12-30-04-29-33.png,
     2026-12-30-04-29-37.png).
   - Turned off with an excluded file selected: 2026-12-30-04-32-34.png. After opening the solution again it was still on
     for the library and off for the others (2026-12-30-04-34-01.png).
5. Collapse All: does it leave the solution and its direct children expanded, or collapse everything to the root?
   **Observed 2026-12-23:** the solution stays open with its direct children, all of them collapsed, also the nodes that
   were expanded inside them: they are collapsed when their parent is expanded again. The selection stays on a row that is
   still shown (2026-12-23-23-31-45.png).
6. What does the Pending Changes Filter dropdown list? Please capture it open.
   **Observed 2026-12-23:** two entries, each with an icon and its shortcut: "Pending Changes Filter" (Ctrl+[, P; a clock
   with a funnel) and "Open Files Filter" (Ctrl+[, O; a page with a funnel). No check marks and no separator
   (2026-12-23-23-35-43.png).
7. What does the File Nesting dropdown list (public documentation names Off, Default, Web and custom settings)?
   Please capture it open, with its check marks.
   **Observed 2026-12-23:** three entries with a separator between each two:
   - "Active Settings: Default", with the button's icon; it names the set that is chosen;
   - "Standard Settings", a submenu with "Default" and "Web", the chosen one with a check mark;
   - "Add Custom Settings...", with a green plus.

   There is no entry for Off: a click on the button switches nesting off and on. While it is off, the first entry still
   names the set, and "Default" and "Web" are dimmed, so another set cannot be chosen
   (2026-12-23-23-38-18.png, 2026-12-23-23-38-40.png, 2026-12-23-23-39-43.png). *Differs from SENEST-005 and SENEST-006,*
   where Off is one of the sets in the list.
8. Which node kinds make Refresh appear (public documentation: dependencies such as packages)? Please capture the
   toolbar with a package selected.
   **Observed 2026-12-23:** a project of the older format and everything in its **References** node (also References
   itself): Refresh stands between Sync with Active Document and Collapse All, and Show All Files stays. With a project of
   the .NET SDK style, its Dependencies, its Packages group or a package selected there was no Refresh
   (2026-12-23-23-32-05.png, 2026-12-23-23-32-35.png, 2026-12-23-23-32-55.png). *Differs from SETOOL-006* as to
   dependencies, and in that Show All Files is not taken away.
9. When the tool window is too narrow for all buttons, do buttons overflow into a dropdown, or are they clipped?
   **Observed 2026-12-23:** they overflow. The buttons that do not fit are left out from the right, and a small mark of two
   light gray triangles pointing right stands at the right end, at the top of the toolbar. A click on it opens a small bar
   below, at the right edge, with the missing buttons in one row, the checked ones still checked
   (2026-12-23-23-47-41.png, 2026-12-23-23-47-53.png).
10. Does Switch Views open a list of views? Please capture what happens on click with a solution open.
    **Observed 2026-12-23:** no list opens. The tree itself is exchanged for a view of the available views: the window's title
    gets " - Views" added, the button is drawn checked, and the toolbar holds only Back, Forward, Home, Switch Views and
    Refresh. The rows are a root with a line of text asking to open something, below it the folder view with its path, and
    the solutions found on the disk, with a row in italics while they are searched for. A second click on the button goes back
    to the solution. No capture is kept, because the list names folders of this computer.
11. Is the toolbar the same with the solution, a folder, a file and a Dependencies node selected? Please capture the
    toolbar with each selected.
    **Observed 2026-12-23:** the same, except for Show All Files and Refresh: with the solution, a project, a folder or a file
    in a project, or Dependencies selected, all buttons of SETOOL-002 are there; with a solution folder or an unloaded
    project, Show All Files is missing; for Refresh see question 8 (2026-12-23-23-41-01.png,
    2026-12-23-23-27-34.png, 2026-12-23-23-32-18.png, 2026-12-23-23-46-14.png). The buttons follow a new selection after a moment, not at once.
12. Where is the keyboard focus after a click on Back, Forward and Home, started once from the document, once from the
    search box and once from the tree? *Answered (observed, 2026-12-19):* always in the tree. Rustide leaves it where it
    was (SETOOL-018).
13. Do Back, Forward and Home go away when the solution is closed or another is opened? Rustide takes them away
    (SETOOL-016). *Answered (observed, 2026-12-19):* yes, they go away.
14. Do Alt+Left Arrow and Alt+Right Arrow, which the documentation lists as general backward and forward keys, or the
    mouse's side buttons run Back and Forward while Solution Explorer has the focus? Rustide binds none (SETOOL-019).
    *Answered in part (observed, 2026-12-19):* the two shortcuts do nothing there. The mouse's side buttons were not
    tried.
