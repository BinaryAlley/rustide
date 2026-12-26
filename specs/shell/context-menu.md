# Context menu control

Observed in: Visual Studio 2022 (version not recorded), Windows, Dark theme as captured
Observer: agent session, 2026-12-17
Sources: operator-provided captures of the product (not kept in the repository)

## Summary

The context menu is the pop-up list of commands that opens on right-click, used by Solution Explorer and the rest of
the IDE. This spec covers the control itself: its frame, item rows, icon column, shortcut column, separators,
submenu arrows and disabled items. Which items each menu holds is specified by the feature that owns the menu (for
example `specs/solution-explorer/context-menus.md`). The captures show menus at rest only, with no item hovered and no
submenu open.

## Requirements

- **CTXMENU-001** — A context menu is a rectangle with a one-pixel border, a fill lighter than the tool window
  background, and a soft dark shadow along its right and bottom edges (see Measurements).
- **CTXMENU-002** — Each item is one row of the same height. From left to right a row has: an icon column, the label,
  the shortcut text (if any), and the submenu arrow (if any).
- **CTXMENU-003** — The icon column has the same width in every row. Items with no icon leave it empty, so all labels
  in a menu start at the same horizontal position.
- **CTXMENU-004** — Shortcut text is left-aligned in a column of its own: every shortcut in one menu starts at the same
  horizontal position, to the right of the longest label.
- **CTXMENU-005** — An item that opens a submenu shows a small filled triangle pointing right, near the menu's right
  edge, and no shortcut text.
- **CTXMENU-006** — A separator is a one-pixel horizontal line in a thin band between two items. It starts at the
  label column (it does not cross the icon column) and ends just short of the menu's right edge.
- **CTXMENU-007** — A disabled item is drawn with its label, shortcut text and icon dimmed to a dark gray. It stays in
  its place in the menu.
- **CTXMENU-008** — The menu is as wide as its widest row needs (label, shortcut column and submenu arrow), so menus
  differ in width.
- **CTXMENU-009** — Some labels end with three dots (for example "Batch Build..."). The dots are part of the label
  text, drawn like the rest of it, not a separate glyph or column.
- **CTXMENU-010** — **Opening by a key.** Shift+F10 and the menu key, without Ctrl, Alt or the system key, open the
  context menu wherever a list, a tree or a text that has the keyboard focus has one by the right mouse button (observed
  in the Solution Explorer, open question 4; decision for the others, 2026-12-26). In a list or a tree it is the menu of
  the row that was selected last: that row is scrolled into view first, and the menu stands directly below it, at the
  left edge (observed in the Solution Explorer, open question 3). While no row is selected, a list opens the menu that a
  right click beside the rows opens, at the top of the rows, if there is one, and a tree opens none. In a text the menu
  stands directly below the caret, which is scrolled into view first; the caret and what is selected stay as they are
  (decision, 2026-12-26). What cannot have the keyboard focus has its menu by the right button only: tabs, title bars,
  headings, margins and toolbars.

## Icons

| Glyph | Metaphor and dominant colors |
|---|---|
| Submenu arrow | A small light gray filled triangle pointing right. |

Item icons belong to each menu's spec.

## Measurements

Display scaling of the captures is unknown; sizes are image pixels as measured. Colors are single-pixel samples of
the PNG captures; text uses subpixel antialiasing, so text colors are the brightest sampled value.

| Item | Value | How measured |
|---|---|---|
| Item row height | 22 px | distance between label rows, all 16 menus |
| Separator band height | 5 px, line 1 px in its middle | distance from item rows above and below |
| Padding inside the border, top and bottom | about 2–3 px | border to first and last item rows |
| Icon size | 16 × 16 px | drawn icons |
| Icon left edge from the menu's left border | about 7 px | pixel row |
| Label start from the menu's left border | about 35 px | pixel row |
| Separator start from the menu's left border | 31 px | pixel row |
| Separator end before the menu's right border | about 3 px | pixel row |
| Submenu arrow | about 4 px wide, 5 px tall, ending about 11 px before the right border | pixel rows |
| Capital letter height of labels | 9 px | glyph rows |
| Menu fill, Dark | #2E2E2E | pixel sample |
| Menu border, Dark | #424242, 1 px | pixel sample |
| Separator line, Dark | #3D3D3D | pixel sample |
| Label and shortcut text, Dark | brightest sample #D6D6D6 | pixel sample |
| Disabled text, Dark | brightest sample #5C5C5C | pixel sample |
| Submenu arrow, Dark | #D6D6D6 | pixel sample |
| Shadow, Dark | 4 px wide on the right and bottom edges, going from #161616 next to the border to the background color | pixel row and column |

## Edge cases

- A menu taller than the space below the pointer: one captured menu runs almost the full height of the screen. Where
  it opens in that case is not known (open question).

## Out of scope

- Menus in the main menu strip (see `specs/shell/menu-bar.md`, not yet written).

## Open questions

1. How does a hovered item look (fill color, border, text color)? Please capture a menu with the pointer over an
   enabled item, over a disabled item, and over an item with a submenu.
   **Observed 2026-12-24:** The row under the pointer, or the one chosen by the keys, is filled #3D3D3D with a border of
   1 px in #707070 around it; the box is as tall as the row (22 px with its border) and runs over the icon column too, from
   3 px behind the menu's left edge to 3 px before its right edge. The label and the shortcut turn from #D6D6D6 to #FAFAFA. A
   row with a submenu looks the same and keeps the box while its submenu is open, also while the pointer is outside of
   both. A disabled row under the pointer does not change at all. Captures 2026-12-24-00-36-25.png (pointer on a row),
   2026-12-24-00-36-34.png (row with a submenu), 2026-12-24-00-38-15.png (pointer on the disabled row "Paste").
2. How does a submenu open: on hover after a delay (how long), on click, or both? Where does it appear relative to its
   parent item? Please capture an open submenu.
   **Observed 2026-12-24:** Both. By resting on the row: not there about 0.1 s after the pointer came, there after 0.3 s;
   in tries at 0.17 s and 0.22 s once open and once not, so the delay is about 0.2 s. By a click: open at once (looked at
   0.15 s later); a second click left it open. When the pointer moves to another row it closes (gone 0.2 s later).
   It opens at the right of the menu, its left border 2 px inside the menu's right border, so that the two overlap by 3 px,
   and its upper border on the line of the upper border of the row's box. Where there is no room at the right it opens at
   the left, overlapping by 3 px in the same way. Captures 2026-12-24-00-38-20.png (right) and 2026-12-24-00-36-34.png
   (left).
3. Where does the menu open relative to the pointer, and what happens near the right and bottom edges of the screen
   (does it flip to open left or upward)?
   **Observed 2026-12-24:** By a right click the menu's upper left corner is exactly at the pointer. Near an edge it does
   not flip, it is moved just as far as needed: opened at x 1905 of a screen 1920 px wide, the menu stood from x 1584 to
   x 1914, its shadow ending at the edge; opened at y 930 above the lower edge, a menu more than 500 px tall began at y 495
   with its left edge still at the pointer, and so it did when opened at y 500. Opened by a key on a node of the Solution
   Explorer, it stands directly below the node's row, at the left edge of the tree. Captures 2026-12-24-00-36-14.png,
   2026-12-24-00-37-40.png (right edge), 2026-12-24-00-37-49.png (lower edge) and 2026-12-24-00-37-32.png (by the key).
4. Keyboard: does Shift+F10 or the menu key open the context menu for the selected node? Do Up and Down Arrow move
   between items and skip disabled items and separators? Do Right and Left Arrow open and close submenus? Does Esc
   close one level? Does Enter run the item?
   **Observed 2026-12-24:** Yes to all of it, tried in the Solution Explorer and, for disabled rows, in the editor:
   - Shift+F10 and the menu key both open the menu of the selected node. No row is chosen at first; the first Down chooses
     the first row, the first Up the last one.
   - Up and Down skip separators and disabled rows ("Paste" was skipped between "Annotation" and "Copy").
   - Choosing a row with a submenu by Up or Down does not open the submenu. Right opens it with its first row chosen; Left
     closes it and keeps its row chosen. Right on a row without a submenu does nothing. When the pointer has opened a
     submenu, Down goes to its first row.
   - Esc closes one level: the submenu first, the menu with the next press.
   - Enter runs the chosen row and closes the menu ("Collapse All Descendants" collapsed the project).
   Captures 2026-12-24-00-41-43.png and 2026-12-24-00-41-45.png (Right), 2026-12-24-00-37-33.png,
   2026-12-24-00-37-00.png to 2026-12-24-00-37-11.png, 2026-12-24-00-38-40.png and 2026-12-24-00-38-41.png (skipping),
   2026-12-24-00-39-24.png and 2026-12-24-00-39-48.png (before and after Enter).
5. Do labels have access-key underlines (for example when the menu is opened with the keyboard)?
   **Observed 2026-12-24:** Yes, but only when the menu was opened by a key: then one letter of nearly every label is
   underlined, in the submenus too. In a menu opened by a right click there are none, also after the arrow keys were used.
   Captures 2026-12-24-00-37-32.png (Shift+F10) and 2026-12-24-00-36-14.png (right click).
6. How does a checked item look (for example a toggle in a submenu)?
   **Observed 2026-12-24:** A check mark in the icon column, in the light gray of the labels, 8 px wide and 8 px tall, 11 px
   from the menu's left edge; there is no box around it and the label looks as usual. Seen in the menu that a right click
   on the toolbar opens. A checked row that also has an icon of its own was not seen. Capture 2026-12-24-00-38-56.png.
7. Does the menu close when the pointer clicks outside it, and does that click also act on what was clicked?
   **Observed 2026-12-24:** Yes to both. A click beside the menu closes it and also acts: in the editor it put the caret
   where it was clicked, in the Solution Explorer it selected the node that was clicked and gave that window the focus.
   Captures 2026-12-24-00-38-44.png and 2026-12-24-00-38-53.png.
8. Font: please give the font name and size used for menus (for example from the OS settings or the IDE's font
   options), as the font name cannot be read from a capture.
   **Observed 2026-12-24:** The options page for fonts and colors has one entry for the whole environment, and its font is
   "Automatic", size 9, which is the size the system uses. In the captures the letters of menus and of the completion list,
   whose font the same page gives as Segoe UI 9, look alike, so it is Segoe UI at 9 points here (inferred). Rustide uses
   its UI font token (AGENTS.md rules 18 and 23). Capture 2026-12-24-00-40-57.png.
