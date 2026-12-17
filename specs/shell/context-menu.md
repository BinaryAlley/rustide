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
2. How does a submenu open: on hover after a delay (how long), on click, or both? Where does it appear relative to its
   parent item? Please capture an open submenu.
3. Where does the menu open relative to the pointer, and what happens near the right and bottom edges of the screen
   (does it flip to open left or upward)?
4. Keyboard: does Shift+F10 or the menu key open the context menu for the selected node? Do Up and Down Arrow move
   between items and skip disabled items and separators? Do Right and Left Arrow open and close submenus? Does Esc
   close one level? Does Enter run the item?
5. Do labels have access-key underlines (for example when the menu is opened with the keyboard)?
6. How does a checked item look (for example a toggle in a submenu)?
7. Does the menu close when the pointer clicks outside it, and does that click also act on what was clicked?
8. Font: please give the font name and size used for menus (for example from the OS settings or the IDE's font
   options), as the font name cannot be read from a capture.
