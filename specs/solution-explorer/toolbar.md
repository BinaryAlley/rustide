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
  | Collapse All | "Collapse All" |
  | Show All Files | "Show All Files" |
  | File Nesting | Our own wording that says whether file nesting is on and names the active nesting settings, for example "File nesting: on. Settings: Default". |
  | Properties | "Properties (Alt+Enter)" |
  | Preview Selected Items | "Preview Selected Items" |

- **SETOOL-006** — The set of buttons depends on the selected node. With a node from a source-hosting integration
  selected (out of scope, see `tree.md`), a **Refresh** button (a blue circular arrow) appears between Sync with
  Active Document and Collapse All, and Show All Files is not shown. Public documentation says Refresh appears only
  when a node that can be refreshed, such as a dependency, is selected.

### Buttons

- **SETOOL-007** — **Collapse All** collapses the nodes of the tree (public documentation: it collapses the file view).
  (Whether the root and the first level stay expanded is an open question.)
- **SETOOL-008** — **Show All Files** is a toggle. When on, the tree also shows files and folders on disk that the
  project does not include (public documentation). (How they look is an open question.)
- **SETOOL-009** — **File Nesting** is a toggle with a dropdown. While file nesting is on, the button is drawn in its
  checked state: a lighter fill and a one-pixel accent-colored border around the icon and its dropdown arrow. Its
  dropdown chooses the nesting settings (see `file-nesting.md`).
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
- **SETOOL-014** — **Preview Selected Items** opens the selected file in a preview tab. In milestone 1 it is shown and
  marked unsupported.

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

## Measurements

Display scaling of the captures is unknown; sizes are image pixels as measured. Colors by single-pixel sampling of
the PNG captures.

| Item | Value | How measured |
|---|---|---|
| Toolbar band height (title bar bottom to search box top) | about 31 px | pixel rows, docked capture |
| Icon size | 16 × 16 px | extent of drawn icons |
| Checked button box (File Nesting) | 22 × 22 px including its 1 px border, wider when the dropdown arrow is included | pixel rows and columns |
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
2. Which buttons are disabled (rather than hidden) with no solution open, with no selection, and with several nodes
   selected? How does a disabled button look? *Answered in part (observed, 2026-12-19):* with no solution open only the
   wrench of Properties is left, and the search box is gone too.
3. How do buttons look on hover and while pressed? Please capture a hovered button and a hovered checked button.
4. Show All Files: how do files that are not in the project look (icon, text color, dotted outline)? Is the button
   drawn checked while it is on? Is its state remembered per solution?
5. Collapse All: does it leave the solution and its direct children expanded, or collapse everything to the root?
6. What does the Pending Changes Filter dropdown list? Please capture it open.
7. What does the File Nesting dropdown list (public documentation names Off, Default, Web and custom settings)?
   Please capture it open, with its check marks.
8. Which node kinds make Refresh appear (public documentation: dependencies such as packages)? Please capture the
   toolbar with a package selected.
9. When the tool window is too narrow for all buttons, do buttons overflow into a dropdown, or are they clipped?
10. Does Switch Views open a list of views? Please capture what happens on click with a solution open.
11. Is the toolbar the same with the solution, a folder, a file and a Dependencies node selected? Please capture the
    toolbar with each selected.
12. Where is the keyboard focus after a click on Back, Forward and Home, started once from the document, once from the
    search box and once from the tree? *Answered (observed, 2026-12-19):* always in the tree. Rustide leaves it where it
    was (SETOOL-018).
13. Do Back, Forward and Home go away when the solution is closed or another is opened? Rustide takes them away
    (SETOOL-016). *Answered (observed, 2026-12-19):* yes, they go away.
14. Do Alt+Left Arrow and Alt+Right Arrow, which the documentation lists as general backward and forward keys, or the
    mouse's side buttons run Back and Forward while Solution Explorer has the focus? Rustide binds none (SETOOL-019).
    *Answered in part (observed, 2026-12-19):* the two shortcuts do nothing there. The mouse's side buttons were not
    tried.
