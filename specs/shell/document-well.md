# Document well

Observed in: Visual Studio 2022 (version not recorded), Windows, Dark theme as captured
Observer: agent session, 2026-12-17
Sources: operator-provided captures of the product (not kept in the repository);
https://learn.microsoft.com/en-us/visualstudio/ide/customizing-window-layouts-in-visual-studio (page dated
2026-10-30); https://learn.microsoft.com/en-us/visualstudio/ide/default-keyboard-shortcuts-in-visual-studio (page dated
2026-10-15); https://devblogs.microsoft.com/visualstudio/too-many-tabs-open-no-problem/

## Summary

The document well is the area in the middle of the main window where open documents live. Along its top runs a strip
of document tabs, one per open document; the active document's view fills the rest. For code documents a navigation
bar sits between the tabs and the text. A user reaches for the tabs to see what is open, to switch between documents,
and to close, pin or reorder them. This spec refines the first description of the tab strip in
[main-window.md](main-window.md) (MAINWIN-017, MAINWIN-022 to MAINWIN-030) with two newer captures. The text editor
itself is in [../editor/text-editor.md](../editor/text-editor.md); colors are in [../theme/dark.md](../theme/dark.md).
Document file names below (Customer.cs and so on) are stand-ins.

The two newer captures are 1651 × 953 and 1452 × 837 crops of the main window, at the same display scale as the
earlier whole-window capture (which points to 100%, see THEMEDARK open question 6). Positions below are image pixels;
x is counted from the document well's left border unless said otherwise. The tab strip and navigation bar are not
affected by the editor's zoom (inferred: their sizes match the earlier capture, taken at the same 90% editor zoom).

Each requirement names its source: **capture**, **public documentation**, or **inferred** (a reading of the evidence
that a capture or the operator should confirm).

## Requirements

### Tab strip

- **DOCWELL-001** — The document well shows, top to bottom: the document tab strip, then (for a code document) the
  navigation bar (DOCWELL-020), then the document's view. The well has a 1 px border on its left, right and bottom
  sides (THEMEDARK-046) and none on top; the tab strip sits directly on the frame background (capture; MAINWIN-017).
- **DOCWELL-002** — The tab strip is 22 px tall. Along its bottom runs a 2 px line in the active tab's color across
  the whole width of the well, under the tabs and under the buttons at the strip's right end (capture; MAINWIN-022).
- **DOCWELL-003** — Tabs are laid out left to right in one row, starting 1 px in from the well's left border, with a
  4 px gap of frame background between neighbors. The space after the last tab, up to the buttons at the right end,
  is plain frame background (capture; MAINWIN-023).
- **DOCWELL-004** — Tabs keep their order as documents are switched: activating a tab does not move it (capture: the
  active tab is the first one while others are open to its right; inferred as a rule). Where a newly opened document's
  tab goes is an open question (question 1).
- **DOCWELL-005** — The active tab is filled with the tab color (THEMEDARK-037) over the full 22 px, so that it joins
  the line under the strip. Its label is black, starts 8 px from the tab's left edge, and is vertically centered.
  After the label come two black glyph buttons: a pin, drawn as a pushpin lying on its side (8 px wide), then 10 px
  further a close cross (10 px wide), with 5 px of tab fill after the cross (capture; MAINWIN-024).
- **DOCWELL-006** — An inactive tab starts 1 px lower than the active one and stops above the 2 px line. Its left
  4 px are a stripe in its tab color running from the top of the strip down into the line; then 1 px of frame
  background; then a dark gray fill (THEMEDARK-038), 19 px tall. Its label, in the dimmer gray of THEMEDARK-038,
  starts 4 px into the fill. Room for the two buttons is kept after the label (about 43 px), but no buttons are drawn
  while the pointer is elsewhere (capture; MAINWIN-025).
- **DOCWELL-007** — The tab label is the document's file name in the UI font, at the same size as tool window titles
  (capital letters 9 px tall) (capture).
- **DOCWELL-008** — A tab is as wide as its label needs, up to a maximum: in the newer captures every tab is about
  205 px wide (203 to 209 px measured, including the stripe), and the label area is at most about 157 px. A name too
  long for that is shortened in the middle: the start of the name, then "...", then the end of the name, so the
  extension and the modified marker stay visible (for example "CustomerOrd...Service.cs*"). Shorter names make
  narrower tabs (capture; the earlier capture shows 168 to 184 px tabs for names of 14 to 26 characters). The exact
  maximum and how it is chosen are open (question 2).
- **DOCWELL-009** — A document with unsaved changes shows "*" right after its name in the tab label, also when the
  name is shortened (capture; MAINWIN-027). Visual Studio also offers a larger dot as the marker, as an option (public
  documentation); Rustide shows "*" (inferred default).
- **DOCWELL-010** — The active tab always shows its close button; clicking it closes that document, the same as
  EDITOR-081 does for the active document (capture for the button; the action follows from the glyph, inferred).
  Whether an inactive tab shows its close button while the pointer is over it is open (question 3).
- **DOCWELL-011** — The active tab always shows its pin button. Clicking it pins the document to its place in the tab
  order (public documentation: documents can be pinned to their current position in the tab order). How a pinned
  tab looks, and where pinned tabs go, is open (question 4).
- **DOCWELL-012** — Clicking a tab makes its document the active one: its tab takes the active look (DOCWELL-005) and
  its view fills the well (inferred).
- **DOCWELL-013** — Tab colors: each tab has a tab color, used for the active fill, the inactive stripe and the line
  under the strip. Visual Studio can color tabs by project, by file extension or by a regular expression, and lets
  the user set a tab's color from its context menu (public documentation). In the captures every tab has the same
  teal color (THEMEDARK-037). Rustide uses that one color for every tab until tab coloring is specified (inferred;
  MAINWIN-026).
- **DOCWELL-014** — Dragging a document by its tab moves it with the dock guides for documents, which allow docking
  only within the document area; Ctrl while dragging moves it without docking; Ctrl + double-click on a tab toggles
  between floating and its last docked place (public documentation; DOCK-026, DOCK-027, DOCK-029). Reordering tabs by
  dragging within the strip is open (question 5).

### Right end of the strip

- **DOCWELL-015** — At the right end of the strip are two glyph buttons on the frame background, in light gray
  (THEMEDARK-063): first a tab list button (a short horizontal bar over a small downward triangle, 8 px wide), then
  9 px further a small gear (10 px wide), ending 1 px before the well's right border (capture; MAINWIN-028).
- **DOCWELL-016** — The tab list button opens a list of all open documents; choosing one activates it (public
  documentation: the chevron at the right of the tab well shows the full list). Ctrl+Alt+Down opens the same list from
  the keyboard (public documentation). The list's look is open (question 6).
- **DOCWELL-017** — When the open documents do not all fit in one row, the tabs that do not fit are hidden, and are
  reached through the tab list (public documentation). In one capture, with six full tabs shown and about 107 px of
  free space left (less than a tab needs), a narrow tab-shaped item follows the free space: a 4 px stripe in the tab
  color, 1 px of frame background, then a 22 × 19 px dark gray fill (THEMEDARK-038) holding a light gray double
  chevron pointing left ("<<", 10 × 8 px), placed 8 px before the tab list button. The earlier capture, where all
  tabs fit, has no such item. That this item stands for the hidden tabs is inferred; what clicking it does is open
  (question 7).
- **DOCWELL-018** — The gear opens the tab well's options (inferred from the glyph). Its menu is out of scope here.

### Empty well

- **DOCWELL-019** — With no document open, the strip has no tabs and the well shows only the frame background
  (inferred; MAINWIN-030). Whether the line under the strip and the right-end buttons are still drawn is open
  (question 8).

### Navigation bar (a separate part, to be built later)

- **DOCWELL-020** — For a code document, a navigation bar 22 px tall sits between the tab strip and the text, across
  the full width of the document's view (capture). Its background (THEMEDARK-062) shows as a 1 px edge above, 2 px below, 1 px at the left
  and 5 px gaps between three drop-down boxes of equal width (about 466 px each at a well width of 1429 px), each 19 px
  tall, filled with a lighter gray. Right of the third box, after 2 px of the bar's background, an 18 px wide button
  with a darker fill sits directly above the vertical scroll bar (DOCWELL-022).
- **DOCWELL-021** — The three boxes show, left to right: the project the document belongs to, the type the caret is in,
  and the member the caret is in. Each shows a 16 px glyph for the kind of item 4 px from its left edge, then the
  item's name in near-white UI text starting 21 px from the box's left edge, and a small downward arrow (6 × 3 px)
  2 px from its right edge. A name too long for its box is cut off at the arrow without an ellipsis. The member box
  shows the member's full signature with parameter types and default values (capture). Opening a box lists the
  items of that kind to jump to (inferred from the arrows). Ctrl+F2 moves focus to the navigation bar (public
  documentation). The contents need the language services; the bar is not part of the basic editor and is built
  later.
- **DOCWELL-022** — The button at the right end of the navigation bar shows a light gray glyph of two short arrows
  pointing away from a pair of horizontal lines (11 × 13 px). It splits the editor into two panes (inferred from the
  glyph; the Window menu's Split command does the same, public documentation). Splitting is out of scope here.

### Preview tab (later)

- **DOCWELL-023** — A document can be opened as a preview: its tab appears on the right side of the tab strip, and it
  becomes an ordinary open document when it is edited or opened explicitly (public documentation). Not in the
  captures; its look is open (question 9).

## Measurements

The newer capture's well left border is at x 6 of the image; offsets below are image x minus 6, so the first tab
starts at offset 1. Colors are single-pixel samples (System.Drawing GetPixel) of the PNG; for text, the brightest
pixel of the glyphs.

| Item | Value | How measured |
|---|---|---|
| Tab strip | 22 px tall (image y 4–25); line under it y 24–25 (2 px) | pixel columns |
| Active tab | offsets 1–203 (203 px); fill #2AA0A4; label from offset 9; pin offsets 171–178; close 189–198 | pixel rows |
| Inactive tab | stripe 4 px, 1 px gap, fill 19 px tall (y 5–23) #2E2E2E; label from 4 px into the fill | pixel rows and columns |
| Gap between tabs | 4 px | pixel rows |
| Tab widths (newer capture) | 203, 209, 205, 205, 204, 207 px | pixel rows |
| Longest label area | about 153 to 157 px, then about 43 px of room for buttons | pixel rows |
| Inactive label | capital letters 9 px tall (y 9–17); brightest #B2B2B2 | pixel extents |
| Overflow item | stripe offsets 1365–1368, fill 1370–1391 (y 5–23), glyph 1376–1385 × y 10–17, #D6D6D6 | pixel extents |
| Tab list button | offsets 1400–1407; gear 1417–1426; glyphs #D6D6D6 | pixel extents |
| Navigation bar | y 26–47 (22 px); boxes y 27–45 (19 px) | pixel columns |
| Navigation boxes | offsets 1–466, 472–936, 942–1407; gaps 5 px; background #424242, box fill #383838 | pixel rows |
| Navigation box content | glyph offsets 5–18; text from offset 22, capitals 9 px tall, #FAFAFA; arrow offsets 459–464, #D6D6D6 | pixel extents |
| Split button | offsets 1410–1427, fill #2E2E2E; glyph 11 × 13 px, #D6D6D6 | pixel extents |

## Edge cases

- A name longer than the label area is shortened in the middle (DOCWELL-008). A name so long that even the end does
  not fit: not observed.
- More documents than fit in one row: DOCWELL-017. Visual Studio also offers tabs in several rows, and tabs on the
  left or right side, as options (public documentation); out of scope here.
- Two documents with the same file name in different folders: not observed (question 10).

## Out of scope

- Tab colorization settings and the Set Tab Color menu; tab layout on the left or right; several rows of tabs; the
  larger unsaved-changes dot; showing hidden tabs in italics.
- The document tab context menu and the gear's options menu.
- Splitting an editor (DOCWELL-022) and Window > New Window.
- The diff view's own toolbar seen in an earlier capture.
- Restoring closed tabs (Ctrl+K, Ctrl+Z, public documentation) and numbered tab shortcuts of newer versions.
- The contents of the navigation bar's drop-downs (they need language services).

## Open questions

1. Where does a newly opened document's tab go: at the left end, at the right end, or next to the active tab? Please
   open three files one after another and capture the strip.
2. What decides the tab width: is there a fixed maximum (about 205 px here), and does it change with the window
   width? Please capture the strip with one document whose name is very long and one whose name is very short.
3. Does an inactive tab show its close button (and pin) while the pointer is over it? Please capture an inactive tab
   under the pointer, and the active tab's close button under the pointer, at 100% display scaling, so the hover
   colors can be measured.
4. How does a pinned tab look (the pin glyph upright?), and where does it move? Please pin a tab that is not the
   first one and capture the strip.
5. Can a tab be dragged to a new place within the strip, and how does that look during the drag?
6. Please capture the tab list (the button at the strip's right end) open, with some tabs hidden.
7. What is the narrow "<<" item after the free space (DOCWELL-017), and what happens when it is clicked? Please
   capture the strip before and after clicking it.
8. Please capture the document well with every document closed.
9. Please capture a preview tab: select a file once in Solution Explorer (single click) and capture the strip.
10. When two open files have the same name, does the tab label add the folder or project to tell them apart?
11. Does middle-clicking a tab close it? Does double-clicking a tab do anything?
