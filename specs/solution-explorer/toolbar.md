# Solution Explorer toolbar

Observed in: Visual Studio 2022 (version not recorded), Windows, Dark theme as captured
Observer: agent session, 2026-12-17
Sources: operator-provided captures of the product (not kept in the repository) and the operator's reading of the
toolbar tooltips; https://learn.microsoft.com/en-us/visualstudio/ide/use-solution-explorer ;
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
- **SETOOL-003** — A button with a dropdown shows a small downward-pointing filled triangle directly to the right of
  its icon, as part of the same button.
- **SETOOL-004** — Buttons show only an icon, no text.
- **SETOOL-005** — Each button has a tooltip. Where the command has a shortcut, the tooltip shows it in parentheses
  after the label. The tooltips are:

  | Button | Tooltip |
  |---|---|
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

## Icons

Rustide draws its own icons (AGENTS.md rule 16). Metaphors and dominant colors seen:

| Button | Metaphor and dominant colors |
|---|---|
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

## Edge cases

- The Refresh button appears and Show All Files disappears depending on the selected node (SETOOL-006).

## Out of scope

- What the Pending Changes Filter, Sync with Active Document, Properties and Preview Selected Items do (backlog:
  source control, document editor, Properties window). Only their presence and unsupported marking are in scope.
- The folder view behind Switch Views (backlog).
- Back, Forward and Home buttons. Public documentation lists them at the left of the toolbar, but the captures do not
  show them (see open questions; `views.md` is not yet written).

## Open questions

1. Public documentation lists Back, Forward and Home buttons before Switch Views. They are not in the captures. Do
   they appear only after **Scope to This**? Please capture the toolbar after Scope to This on a folder. *Partly answered
   (2026-12-18):* they are missing after a start and appear, before Switch Views, with the first search, and then stay
   ([search.md](search.md), Out of scope and open question 2). Scope to This was not tried.
2. Which buttons are disabled (rather than hidden) with no solution open, with no selection, and with several nodes
   selected? How does a disabled button look?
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
