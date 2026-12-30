# Text editor context menu

Observed in: Visual Studio 2022, Windows, Dark theme as captured
Observer: agent session, 2026-12-21
Sources: operator-provided capture of the editor's context menu of 2026-12-21 (not kept in the repository)

## Summary

Right-clicking in the text editor opens a menu of commands for the code at the pointer. This spec covers which rows the menu holds, which of them work, how it opens and closes, and what automation shows about it. The menu control itself is specified in [../shell/context-menu.md](../shell/context-menu.md).

## Requirements

- **EDCTX-001** — **Rows** (observed; commands and links to other specs are decisions). The menu holds these rows in this order, with "—" for a separator. A row with an arrow opens a submenu. Icons are the names of Rustide's drawings listed under Icons:

  | # | Label | Shortcut | Icon | Command | Works |
  |---|---|---|---|---|---|
  | 1 | Quick Actions and Refactorings... | Ctrl+. | quick-actions | `edit.quick-actions` | no |
  | 2 | Rename... | F2 | rename | `edit.rename` | no |
  | 3 | Remove and Sort Usings | Ctrl+R, Ctrl+G | none | `edit.remove-and-sort-usings` | yes ([sort-usings.md](sort-usings.md), USINGS-001) |
  | — | | | | | |
  | 4 | Peek Definition | Alt+F12 | peek-definition | `edit.peek-definition` | yes (PEEK-001) |
  | 5 | Go To Definition | F12 | go-to-definition | `edit.go-to-definition` | yes |
  | 6 | Go To Base | Alt+Home | none | `edit.go-to-base` | yes |
  | 7 | Go To Implementation | Ctrl+F12 | none | `edit.go-to-implementation` | yes |
  | 8 | Find All References | Ctrl+K, R | none | `edit.find-all-references` | no |
  | 9 | View Call Hierarchy | Ctrl+K, Ctrl+T | call-hierarchy | `edit.view-call-hierarchy` | no |
  | 10 | Track Value Source | | none | `edit.track-value-source` | no |
  | — | | | | | |
  | 11 | Run Tests | Ctrl+R, T | run-tests | `editor.run-tests` | yes, with the Test Explorer (TESTEXP-031) |
  | 12 | Debug Tests | Ctrl+R, Ctrl+T | debug-tests | `editor.debug-tests` | no |
  | 13 | Show in Test Explorer | | none | `editor.show-in-test-explorer` | no |
  | 14 | Create Unit Tests | | none | `editor.create-unit-tests` | no |
  | — | | | | | |
  | 15 | Breakpoint ▸ | | none | submenu, rows of EDCTX-010 | yes, with the breakpoints |
  | — | | | | | |
  | | Add Watch | | quick-watch | `editor.add-watch` | yes, during a session only (VARIABLES-081) |
  | | Quick Watch... | Ctrl+D, Q | quick-watch | `debug.quick-watch` | yes, during a session only (VARIABLES-081) |
  | — | | | | | during a session only |
  | 16 | Run To Cursor | Ctrl+F10 | none | `editor.run-to-cursor` | yes, with the breakpoints (DEBUGRUN-120) |
  | 17 | Force Run To Cursor | | none | `editor.force-run-to-cursor` | yes, with the breakpoints (DEBUGRUN-121) |
  | — | | | | | |
  | 18 | Execute in Interactive | Ctrl+E, Ctrl+E | none | `editor.execute-in-interactive` | no |
  | — | | | | | |
  | 19 | Snippet ▸ | | none | submenu, no rows | no |
  | — | | | | | |
  | 20 | Cut | Ctrl+X | cut | `edit.cut` | yes |
  | 21 | Copy | Ctrl+C | copy | `edit.copy` | yes |
  | 22 | Paste | Ctrl+V | paste | `edit.paste` | yes |
  | — | | | | | |
  | 23 | Annotation ▸ | | none | submenu, no rows | no |
  | — | | | | | |
  | 24 | Outlining ▸ | | none | submenu, rows of EDCTX-006 | yes |
  | — | | | | | |
  | 25 | Git ▸ | | none | submenu, rows of GITLINK-025 | yes, with Git |

  A shortcut is the shortcut the row's command has in Rustide. Paste is disabled when the clipboard holds no text (CTXMENU-007, EDITOR-071); its row stays in place.
  Right below Peek Definition stands Peek Difference (`git.peek-difference`, Alt+F8), only in a line that changed since the last commit ([comparison.md](comparison.md), COMPARE-088).
- **EDCTX-002** — **No Copilot** (decision; operator request and AGENTS.md rule 19). The captured menu begins with an "Ask Copilot" row and a separator. Neither the row nor the separator is in Rustide: no row, label, icon, command identifier or automation entry mentions Copilot or Ask Copilot.
- **EDCTX-003** — **Opening and the caret** (observed for right-click; decision for the caret rule). Pressing the right mouse button with the pointer over the text area focuses the text editor and asks for the menu at the pointer. When the click is outside every selection, the selection becomes a caret at the click's position in the text; when it is inside a selection, the selection stays as it is. A click on a reference hint moves no caret. The menu opens as a popup of the text editor, at the pointer, after the editor's current update. A press outside the text area opens no menu.
- **EDCTX-009** — **Opening by a key** (decision, 2026-12-26). Shift+F10 and the menu key open the menu directly below the main caret, which is scrolled into view first, as CTXMENU-010 says. The carets and the selections stay as they are.
- **EDCTX-004** — **Rows that do nothing yet** (decision; AGENTS.md rule 30 and NOTDONE). The rows marked "no" in EDCTX-001 are registered commands with availability "not implemented" and no handler. They draw their labels, shortcuts and icons in the not-implemented red from the moment the menu opens, as NOTDONE-001 and NOTDONE-003 say; running one reports that it is not implemented, never success. The submenus with no working row (Snippet and Annotation) draw in the red as NOTDONE-002 says, and so do Breakpoint and Git where the feature that gives their rows is not part of Rustide. Where that feature has no rows for the text, they are dimmed (NOTDONE-007). A row that runs a command implemented elsewhere, such as Rename..., Remove and Sort Usings, Cut, Copy and Paste, follows that command's availability in the command registry; the red mark goes away by itself when a command is implemented. Run Tests is such a row since the Test Explorer brings its command (TESTEXP-031): the text editor only lists the command in its place, so the row is red where that feature is not part of Rustide. Run To Cursor and Force Run To Cursor are such rows too, since the breakpoints bring their commands (DEBUGRUN-120, DEBUGRUN-121; decision, 2026-12-25). Run Tests, Debug Tests, Run To Cursor, Force Run To Cursor and Execute in Interactive name the permission to run programs when registered; the other rows need none (ADR 0006).
- **EDCTX-005** — **Closing** (observed on the menu control; decision for the document). Escape or a click outside the menu closes it, as the context menu control does (CTXMENU). Choosing a row runs its command and closes the menu. Closing the document closes its menu. The menu is tied to its text editor view: a closed document neither shows nor keeps an open menu.
- **EDCTX-006** — **Shared rows and submenus** (decision). The Outlining submenu holds the same rows as Edit > Outlining (MENUBAR-031), from the same registry commands: it follows the editor's outlining state, so Hide Selection is there with a selection, Stop Outlining stands while outlining is on and Start Automatic Outlining takes its place while it is off, and the implemented rows work. Rename..., Remove and Sort Usings, Cut, Copy and Paste are the commands of the Edit menu. The other rows of EDCTX-001 are commands of the text editor's context menu.
- **EDCTX-007** — **Automation** (decision; AGENTS.md rule 61 and NOTDONE-006). Each open text document's state lists the menu rows under `contextMenu` and whether the menu is open under `isContextMenuOpen`. The rows have the same shape as `shell.menus`: a command row has `kind` "command", `command`, `label`, `shortcut`, `isEnabled` and `isImplemented`; a submenu has `kind` "submenu", `label`, `isImplemented` and `rows`; a separator has `kind` "separator". Rows hidden by visibility rules are left out. The recorded state lists the rows whether the menu is open or closed. Agents run the working rows through their registered commands, as GODEF-001 says, and a command that does nothing answers with the "not implemented" outcome.
- **EDCTX-010** — **Breakpoint** (operator's capture 2026-12-30-11-24-30; the rest is decision). The submenu is about the line of the main caret. The feature with the breakpoints gives its rows, which are in BREAKPOINT-106; the editor only keeps the place.
- **EDCTX-011** — **In a comparison** (observed in the operator's captures of 2026-12-30, taken in a comparison of the working file of a tracked file with an earlier version, with the pointer in added lines). On the side of the working file the menu is that of the editor of the file: the same rows, order, separators, icons and shortcuts, and no row is dimmed because it stands in a comparison. Rustide's own rows for a difference stand above them (COMPARE-085; decision). What the submenus Git and Breakpoint offer on the other side, and in comparisons without the working file, is in COMPARE-107 (decision).
- **EDCTX-008** — **Differences from the capture** (decision). The Copilot row and its separator are left out (EDCTX-002). Show in Test Explorer shows no shortcut, although the capture shows Ctrl+E, S: that shortcut belongs to View White Space in Rustide's Edit menu, and a red row never shows keys that another command can use where the row is used (MENUBAR-031). The icons are Rustide's own drawings with the captured metaphors: a bulb for Quick Actions and Refactorings..., the editor's existing rename drawing, a box with bars for Peek Definition, a blue arrow into a page for Go To Definition, a telephone handset with two dots for View Call Hierarchy, and the existing flask with play, page with flask and play, scissors, overlapping pages and clipboard drawings for the test and clipboard rows (AGENTS.md rule 16). The menu uses the theme's colors, sizes and fonts (AGENTS.md rule 23).

## Icons

All four new icons are 16 × 16 vector drawings on the background of the editor; their sources are in `assets/icons/source/`.

| Icon | Metaphor and colors |
|---|---|
| `quick-actions` | A light bulb with a warm yellow glass (`#ffde91`) and a light gray and gray base (`#e1e1e1`, `#b2b2b2`). |
| `peek-definition` | A light gray rounded frame with three bars, the middle one blue (`#51b4ff`). |
| `go-to-definition` | A blue arrow pointing into a light gray outlined page with two gray lines. |
| `call-hierarchy` | A light gray telephone handset with two blue dots beside it. |

## Measurements

The menu is the context menu control; its measurements are in CTXMENU. The capture shows the same 22 px item rows and 5 px separator bands. The not-implemented red is THEMEDARK-108 and the icon wash is THEMEDARK-109.

## Edge cases

- Right-clicking on a reference hint opens the menu and moves no caret; right-clicking outside the text area opens no menu; right-clicking inside a selection keeps the selection.
- The menu opened near the right or bottom edge of the window is placed by the menu control; the capture shows it open beside the text.
- A document whose text has not loaded yet still shows its state rows; the navigation commands are disabled until the text is there.
- A submenu for which no feature gives rows, or without an implemented row, is drawn red; one whose feature has nothing for this text is dimmed (NOTDONE-007). The Outlining submenu stays normal while it has working rows.

## Out of scope

- What the rows marked "no" will do; their own specs will describe them.
- Keyboard keys that open the context menu; the capture and this change cover the right mouse button.
