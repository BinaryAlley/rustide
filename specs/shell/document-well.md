# Document well

Observed in: Visual Studio 2022 (version not recorded), Windows, Dark theme as captured
Observer: agent session, 2026-12-17; revised by a second agent session, 2026-12-17, from two more captures (the tab
list open, and the tab strip in several rows) and the operator's review of Rustide's first document well (marked
**operator**); revised by an agent session, 2026-12-18, from the capture of the options page and the operator's decision
on the defaults (tab widths, tab colors, pinned tabs)
Sources: operator-provided captures of the product (not kept in the repository);
https://learn.microsoft.com/en-us/visualstudio/ide/customizing-window-layouts-in-visual-studio (page dated
2026-10-30); https://learn.microsoft.com/en-us/visualstudio/ide/default-keyboard-shortcuts-in-visual-studio (page dated
2026-10-15); https://devblogs.microsoft.com/visualstudio/too-many-tabs-open-no-problem/ (2023-07-20);
https://devblogs.microsoft.com/visualstudio/scroll-to-expand-document-tabs/ (2023-12-04);
https://devblogs.microsoft.com/visualstudio/doc-management-personalization/ (2022-06-01)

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

Each requirement names its source: **capture**, **public documentation**, **operator** (a decision the operator stated
while reviewing Rustide; it is authoritative even where the product differs), or **inferred** (a reading of the
evidence that a capture or the operator should confirm).

The second-round captures are a 497 × 595 crop around the strip's right end with the tab list open (24 documents
open), and a 1430 × 167 crop of the strip laid out in four rows with the same 24 documents. Neither is scaled. The
documents' names in them are the operator's and are not repeated here.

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
- **DOCWELL-005** — The active tab is filled with its tab color (DOCWELL-013) over the full 22 px, so that it joins
  the line under the strip. Its label is black and bold (DOCWELL-024), starts 8 px from the tab's left edge, and is
  vertically centered.
  After the label come two black glyph buttons: a pin, drawn as a pushpin lying on its side (8 px wide), then 10 px
  further a close cross (10 px wide), with 5 px of tab fill after the cross (capture; MAINWIN-024).
- **DOCWELL-006** — An inactive tab starts 1 px lower than the active one and stops above the 2 px line. Its left
  4 px are a stripe in its tab color running from the top of the strip down into the line; then 1 px of frame
  background; then a dark gray fill (THEMEDARK-038), 19 px tall. Its label, in the dimmer gray of THEMEDARK-038,
  starts 4 px into the fill. Room for the two buttons is kept after the label (about 43 px), but no buttons are drawn
  while the pointer is elsewhere (capture; MAINWIN-025).
- **DOCWELL-007** — The tab label is the document's file name in the UI font, at the same size as tool window titles
  (capital letters 9 px tall) (capture).
- **DOCWELL-008** — **Tab width.** A tab is as wide as its label needs, with the room for its buttons, but within two
  limits (options page, "Minimum tab width:" and "Maximum tab width:"):

  | Setting | Default (operator, 2026-12-18) | Allowed |
  |---|---|---|
  | `document-well.minimum-tab-width` | 60 | 40 to 500 (decision) |
  | `document-well.maximum-tab-width` | 215 | 40 to 500, not less than the minimum (decision) |

  The unit is the logical pixel, 1 px at 100% display scaling (decision; the page names no unit). The width is counted
  from a tab's left edge, its stripe included, to the left edge of the next one, so the gap of DOCWELL-003 is part of
  it: in the captures, long names give tabs of 204 to 210 px, and the largest distance from one tab to the next is 214
  px (capture; that the limit includes the gap is inferred from that).
  - A name that would need more is shortened in the middle: the start of the name, then "...", then the end of the name,
    so the extension and the modified marker stay visible (for example "CustomerOrd...Service.cs*") (capture). It keeps
    as many characters as fit, so tabs with shortened names differ by a few pixels.
  - A tab that would need less than the minimum has empty space after its label (decision).
  - A value in the settings file that is not allowed counts as absent, so the default holds (ADR 0004). A maximum below
    the minimum counts as the minimum.
  - On a tab too narrow for both, the label gives way first, down to nothing, then the pin button; the close button stays
    (decision, 2026-12-19).
  - In several rows (DOCWELL-035) the limits are the same for every tab, and tabs are not stretched to fill a row
    (capture). With one row, the limits decide how many tabs fit before the others are hidden (DOCWELL-017).
  - If the settings file has a minimum above the maximum, the maximum counts for both (decision). Both settings take
    effect at once, and agents may change them.
- **DOCWELL-009** — A document with unsaved changes shows "*" right after its name in the tab label, also when the
  name is shortened (capture; MAINWIN-027). Visual Studio also offers a larger dot as the marker, as an option (public
  documentation); Rustide shows "*" (inferred default).
- **DOCWELL-010** — The active tab always shows its close button; clicking it closes that document, the same as
  EDITOR-081 does for the active document (capture for the button; the action follows from the glyph, inferred).
  Whether an inactive tab shows its close button while the pointer is over it is open (question 3).
- **DOCWELL-011** — The active tab always shows its pin button. Clicking it pins the document; clicking it on a pinned
  tab unpins it. Where pinned tabs go is DOCWELL-026 (operator). The pin shows the state, as that of a tool window does
  (DOCK-002): **lying on its side while the document is not pinned, upright while it is** (operator, 2026-12-19; the
  first as captured). What else is different in a pinned tab is open (question 4).
- **DOCWELL-012** — Clicking a tab makes its document the active one: its tab takes the active look (DOCWELL-005) and
  its view fills the well (inferred).
- **DOCWELL-013** — **Tab colors.** A tab can have a tab color, used for the active fill, the inactive stripe, the
  stripe in the tab list (DOCWELL-030) and, for the active tab, the line under the strip. What decides it is the setting
  `document-well.color-tabs-by` (options page, "Colorize document tabs by:"; public documentation for the choices),
  which agents may change:

  | Choice | Value | The color |
  |---|---|---|
  | File extension, the default (operator, 2026-12-18) | `file-extension` | by the kind of file (DOCWELL-039) |
  | Project | `project` | one for each project: the projects of the solution in the order of their names take the colors of THEMEDARK-290 in their order, starting again after the last; a file of no project has none (decision) |
  | Regular expression | `regular-expression` | by rules of the user; how they are written is not specified, so this choice is in the not-implemented red and cannot be chosen |
  | off | `none` | no tab has a color (DOCWELL-040) |

  The user can set the color of a single tab in the product (public documentation); out of scope. A file that belongs to
  several projects has the color of the first of them by name. A project file belongs to its own project (decision,
  2026-12-19).
- **DOCWELL-039** — **Colors by kind of file.** The kind is the last extension, regardless of case: `Customer.razor.cs`
  is a C# file. One pair is measured: all tabs of `.cs` files are teal #2AA0A4, whatever project they belong to, and so
  are comparisons of such files (capture). How the product gives colors to other extensions is not documented. The rest
  of this table is our decision: files that belong to the same language or purpose share a color.

  | Color (THEMEDARK-290) | Extensions |
  |---|---|
  | Teal | `cs` (capture), `csx` |
  | Lavender | `sln`, `slnx`, `slnf`, `csproj`, `fsproj`, `vbproj`, `props`, `targets`, `nuspec` |
  | Royal Blue | `ts`, `tsx`, `mts`, `cts` |
  | Gold | `js`, `jsx`, `mjs`, `cjs` |
  | Volt | `json`, `jsonc` |
  | Cyan | `razor`, `cshtml` |
  | Pumpkin | `html`, `htm`, `svg` |
  | Magenta | `css`, `scss`, `less` |
  | Green | `xaml`, `axaml` |
  | Brown | `xml`, `config`, `resx`, `xsd`, `xslt` |
  | Burgundy | `yml`, `yaml`, `toml`, `ini`, `editorconfig` |
  | Pink | `sql` |
  | Gray | `txt`, `md`, `log`, and files without an extension |

  A name whose only dot is its first character, such as `.editorconfig`, has what follows the dot as its extension. Any
  other extension gets one of the colors by a fixed calculation from its letters, so it has the same color on every
  computer and after every start; it may share the color with a kind of the table (decision).
- **DOCWELL-040** — **A tab without a color.** The active one has the look of THEMEDARK-182: a line of 2 px in the
  accent color above the tab and along the bottom of the strip, a dark gray fill, a near-white bold label and light gray
  buttons (capture of a window among the documents that is no file; published screenshot of files without tab colors).
  An inactive one has the fill and label of DOCWELL-006 without the stripe (published screenshot), and its label starts
  where it would with one (decision). In the tab list its row has no stripe, and highlighted it has the fill and label
  of THEMEDARK-182 (decision). Documents that are no files, such as the Git Repository window, always look so, whatever
  the setting says (capture).
- **DOCWELL-041** — The state of each document names its tab color, for example `teal`, or null, so that agents can read
  what the user sees (AGENTS.md rule 61; decision).
- **DOCWELL-014** — Dragging a document by its tab moves it with the dock guides for documents, which allow docking
  only within the document area; Ctrl while dragging moves it without docking; Ctrl + double-click on a tab toggles
  between floating and its last docked place (public documentation; DOCK-026, DOCK-027, DOCK-029). A drag that stays
  within the strip reorders the tabs instead (DOCWELL-025).

### Active label, reordering and pinning

- **DOCWELL-024** — The active tab's label is drawn in the bold weight of the UI font; inactive labels use the regular
  weight (operator: "current active tab should have a bold text"). The product does not do this by default: its
  captures show the active label in the regular weight, at the same width as the same name in the regular weight, and
  it offers bold as an option (public documentation: "apply bold formatting to your current active tab"). The tab's
  width follows its bold label, so a tab may grow slightly when it becomes active (inferred); its label is shortened by
  DOCWELL-008's rule measured in the bold weight.
- **DOCWELL-025** — The user reorders tabs by dragging a tab along the strip (operator: "tab headers should be
  rearrangeable"). Pressing on a tab activates it; once the pointer has moved a few pixels, the tab follows the pointer
  horizontally, and the other tabs shift aside to open a gap where it would land; releasing drops it into the gap
  (inferred; the look during the drag is open, question 5). Dragging the tab vertically out of the strip by more than
  about a tab's height turns the drag into the docking drag of DOCWELL-014 (inferred). Esc during the drag puts the tab
  back (inferred). A drag never crosses the boundary between pinned and unpinned tabs: an unpinned tab stops at the
  first place after the last pinned tab, and a pinned tab stays among the pinned tabs (public documentation, for the
  keyboard way of moving tabs in a newer version: "movement preserves the boundary between pinned and unpinned tabs";
  whether pinned tabs can be reordered among themselves is open, question 13).
- **DOCWELL-026** — Pinned tabs come first, before every unpinned tab, in the order they were pinned: pinning a tab
  moves it to the end of the pinned group, right after the tab pinned before it (operator: "pin items should go before
  unpinned ones, in the order they were pinned"). Unpinning a tab moves it to the start of the unpinned tabs, right
  after the pinned group (inferred). Pinned tabs are never hidden by overflow while an unpinned tab is shown (inferred
  from their place at the start of the strip).
- **DOCWELL-027** — **A row of their own for pinned tabs** is the setting `document-well.pinned-tabs-have-their-own-row`
  (options page, "Show pinned tabs in a separate row"), **off by default** (operator, 2026-12-18), which agents may
  change.
  - Off: the pinned tabs stand at the start of the first row (DOCWELL-026), and the unpinned ones follow right after
    them in the same row, also with several rows (DOCWELL-035).
  - On: the pinned tabs take a row of their own, above the unpinned ones (public documentation: "pinned tabs show up in
    a separate row from unpinned tabs"; the row's place is inferred). They do so also while the unpinned tabs have only
    one row, since the option does not depend on "Show tabs in multiple rows" (capture of the page; inferred; before the
    option existed, the row came only with several rows, public documentation). With several rows, pinned tabs that do
    not fit continue in a second row; with one, the last of them are hidden and stay reachable through the tab list
    (decision). Without pinned tabs there is no such row.

### Right end of the strip

- **DOCWELL-015** — At the right end of the strip are two glyph buttons on the frame background, in light gray
  (THEMEDARK-063): first a tab list button (a short horizontal bar over a small downward triangle, 8 px wide), then
  9 px further a small gear (10 px wide), ending 1 px before the well's right border (capture; MAINWIN-028).
- **DOCWELL-016** — The tab list button opens a list of all open documents; choosing one activates it (public
  documentation: the chevron at the right of the tab well shows the full list). Ctrl+Alt+Down opens the same list from
  the keyboard (public documentation). The button is shown whenever the strip has tabs, not only when some are hidden
  (capture: shown with all tabs visible, and in the multi-row capture). Its look while open and the list itself:
  DOCWELL-028 to DOCWELL-033.
- **DOCWELL-017** — When the open documents do not all fit in one row, the tabs that do not fit are hidden, and are
  reached through the tab list (public documentation). In one capture, with six full tabs shown and about 107 px of
  free space left (less than a tab needs), a narrow tab-shaped item follows the free space: a 4 px stripe in the tab
  color, 1 px of frame background, then a 22 × 19 px dark gray fill (THEMEDARK-038) holding a light gray double
  chevron pointing left ("<<", 10 × 8 px), placed 8 px before the tab list button. The earlier capture, where all
  tabs fit, has no such item. That this item stands for the hidden tabs is inferred; what clicking it does is open
  (question 7). The tab list capture shows the same item again (22 px fill, 1 px gap, 4 px stripe) while the list is
  open; the multi-row capture has none (DOCWELL-035). The operator's request for "an arrow to drop down a list" of
  the tabs that do not fit is met by the tab list button (DOCWELL-016, operator).
- **DOCWELL-018** — The gear opens the tab well's options (inferred from the glyph). Its menu is out of scope here.

### Tab list

- **DOCWELL-028** — While the tab list is open, the tab list button shows as pressed: a 14 × 14 px square of
  near-white fill (THEMEDARK-065) behind the glyph, and the glyph turns black (capture).
- **DOCWELL-029** — The tab list drops down from the button: its top border is the row of pixels right under the
  button, and its left border lines up with the button's left edge, so the list extends to the right of the button
  and may cover the window to the well's right (capture). It is a box with a 1 px border and a dark gray fill
  (THEMEDARK-064), with a soft shadow about 3 px wide along its right and bottom sides (capture). It is as wide as its
  longest name needs: 39 px from the left border to the names, then the longest name, then about 58 px of room
  (capture; how the width is chosen is inferred). It is as tall as its rows (capture: 24 rows); when there are more
  rows than fit between the button and the bottom of the screen, it scrolls (inferred). If there is no room to the
  right, it opens to the left of the button instead (inferred).
- **DOCWELL-030** — Each row of the list is 22 px tall and shows, left to right: a 4 px stripe in the document's tab
  color (DOCWELL-013), after 2 px of fill inside the list's left border, running the full height of the row so that
  the stripes of all rows join into one line (it stops 2 px short of the list's top and bottom borders); a file type
  glyph, 14 px wide in the capture, 4 px after the stripe (a green "C#" for C# files); and, 15 px after the glyph, the
  document's file name in the UI font, near-white, with "*" after it when the document has unsaved changes (capture). Names are not shortened in the list (capture: names shortened in
  their tabs appear whole). Rustide draws its own file type glyphs (AGENTS.md rule 16).
- **DOCWELL-031** — The list holds every open document, visible tabs and hidden ones alike, sorted alphabetically by
  name, ignoring case, independent of the order of the tabs in the strip (capture: 24 rows in alphabetical order
  while the strip's order is not alphabetical). Hidden documents look the same as visible ones (capture; the product
  can show them in italics as an option, public documentation; Rustide gets it as a setting, see
  ../options/settings-index.md).
- **DOCWELL-032** — The active document's row is highlighted: filled with the tab color from the stripe to 2 px
  before the list's right border, its name in black, in the regular weight (capture). Moving the pointer over a row
  highlights that row instead, the same way (inferred). The Up and Down keys move the highlight, Enter chooses the highlighted row, and
  typing a letter moves the highlight to the next name starting with it (inferred).
- **DOCWELL-033** — Choosing a row closes the list and activates that document. If its tab was hidden, the tab is
  brought into the strip: it takes the place just before the strip's overflow point, and the least recently used
  unpinned tab that no longer fits becomes hidden instead (inferred from public documentation describing the same
  displacement when several rows collapse to one, DOCWELL-036). Esc, a click outside the list, or a second click on
  the button closes the list without changing anything (inferred). With a row of their own (DOCWELL-027), a hidden pinned
  tab comes into that row and the least recently used pinned tab is hidden instead (decision, 2026-12-19).

### Several rows of tabs

- **DOCWELL-034** — Turning the mouse wheel down (toward the user) while the pointer is over the tab strip lays the
  tabs out in several rows, so every open document's tab is visible; turning it up over the strip returns to one row
  (operator: "when scrolling down over them should open multirow"; public documentation: built into the product from
  version 17.9, which also turns the "Show tabs in multiple rows" option on and off with it). The choice is remembered
  like an option (public documentation). Wheel turns over the strip never scroll the editor below it (inferred).
- **DOCWELL-035** — In several rows, tabs keep their order and fill the rows left to right, top row first; a tab that
  does not fit in the rest of a row starts the next row (capture, inferred from the order: the first tab is the
  active one at the top left, and the rows end ragged, 35 to 161 px short of the well's right border). Rows are 22 px
  apart with 1 px of frame background between them; tabs keep their single-row sizes and looks (DOCWELL-005 to DOCWELL-008), the
  active tab being 21 px tall here and the inactive fills 19 px; the 2 px line in the tab color (DOCWELL-002) runs only
  under the last row. The tab list button and the gear sit at the right end of the last row, the row next to the
  document; the "<<" item of DOCWELL-017 is not shown (capture). With 24 documents the strip has four rows and is 88 px
  tall from the top of the first row to the bottom of the line (capture). The document's view below shrinks by the
  strip's extra height (inferred).
- **DOCWELL-036** — Returning to one row keeps the active tab visible: if it sat in a lower row, it takes the
  rightmost place of the single row, displacing one or more of the least recently used tabs into the hidden set
  (public documentation).
- **DOCWELL-037** — The first time the tabs overflow one row, a tooltip over the strip tells the user that the mouse
  wheel switches between one row and several (public documentation). Rustide writes its own text for it (AGENTS.md
  rule 15) and shows it once per user (inferred).

### Automation

- **DOCWELL-038** — Reordering a tab, pinning and unpinning, opening the tab list, choosing from it, and switching
  between one row and several are commands that also work headless and through MCP; the tab order, which tabs are
  pinned (in pin order), which are hidden, and the row layout can be read as state (AGENTS.md rules 22 and 61; not an
  observation).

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
  becomes an ordinary open document when it is edited or opened explicitly (public documentation). Its look is open
  (question 9). The multi-row capture shows, alone at the right end of the last row just before the tab list button,
  a tab with an inactive tab's stripe and fill, a brighter label and two light gray glyph buttons (a small box with a
  raised corner, then a close cross); that this is a preview tab and the first glyph its keep-open button is inferred
  (question 12).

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

Second round. Tab list capture (x and y are image pixels of the 497 × 595 crop):

| Item | Value | How measured |
|---|---|---|
| Pressed tab list button | fill #FAFAFA, x 173–186, y 22–35 (14 × 14 px); glyph #000000 | pixel rows and columns |
| "<<" item while the list is open | stripe x 141–144, 1 px gap, fill x 146–167 (#2E2E2E), y 20–38; glyph x 153–160, #D6D6D6 | pixel rows |
| List box | border #424242 at x 173 and 479, y 36 and 569 (307 × 534 px); fill #2E2E2E | pixel rows and columns |
| List shadow | 3 px right of and below the border: #161616, #181818, #1B1B1B | pixel rows and columns |
| Row stripe | x 176–179, y 39–566, #2AA0A4 | pixel column |
| Row pitch | 22 px (24 rows in 532 px) | pixel rows |
| File type glyph | x 184–197; green, brightest #84DC84 | pixel extents |
| Names | from x 212; longest ends at x 420; brightest #D6D6D6 | pixel extents |
| Highlighted row | fill #2AA0A4 x 181–475 (#2C6769 blended edges at 180 and 476), y 215–236; name #000000, same width as the regular weight | pixel rows |

Multi-row capture (1430 × 167 crop; the well's left border is at about x 6):

| Item | Value | How measured |
|---|---|---|
| Rows | stripes y 14–34, 36–56, 58–78, 80–99; 1 px gaps at y 35, 57, 79; line #2AA0A4 at y 100–101; navigation bar from y 102 | pixel column at x 8 |
| Active tab (top row) | x 7–117, y 14–34 (21 px), fill #2AA0A4; label black, regular weight | pixel rows |
| Inactive fills | 19 px tall (y 15–33, 37–55, 59–77, 81–99), #2E2E2E; gaps between tabs 4 to 5 px | pixel rows and columns |
| Row ends | row 1 at x 1394, row 2 at 1268, row 3 at 1274; row 4: three tabs to x 631, then the right-hand tab x 1188–1397 | pixel rows |
| Tab list button and gear on the last row | glyphs x 1385–1390 and from x 1424, y about 84–95 | pixel rows |
| Tabs per row | 8, 6, 6, 3 + 1 at the right end (24 documents, the same count as the list) | count |

## Edge cases

- A name longer than the label area is shortened in the middle (DOCWELL-008). A name so long that even the end does
  not fit: not observed.
- More documents than fit in one row: DOCWELL-017 and the tab list; or several rows (DOCWELL-034). Tabs on the left
  or right side are an option of the product (public documentation); out of scope here.
- So many documents that several rows would take most of the well: not observed; the strip's height is not capped in
  the capture (question 14).
- Pinning a tab that is hidden by overflow (from the keyboard or automation): it moves into the pinned group at the
  start of the strip and becomes visible (inferred from DOCWELL-026).
- Closing a pinned tab: the tabs after it in the pinned group move up; the pin order of the rest is kept (inferred).
- Dragging a tab while the strip shows several rows: the tab can be dropped into any row; tabs reflow (inferred).
- Two documents with the same file name in different folders: not observed (question 10). In the tab list they sort
  next to each other (inferred).

## Out of scope

- Rules for tab colors by regular expression (DOCWELL-013) and the Set Tab Color menu; tab layout on the left or right;
  the larger unsaved-changes dot; showing hidden tabs in italics in the tab list; an option to turn bold active labels
  off; moving tabs with Ctrl+Shift+Page Up and Ctrl+Shift+Page Down (a newer product version's keys, which clash with
  the editor's Ctrl+Shift+Page Up selection keys).
- The document tab context menu and the gear's options menu.
- Splitting an editor (DOCWELL-022) and Window > New Window.
- The diff view's own toolbar seen in an earlier capture.
- Restoring closed tabs (Ctrl+K, Ctrl+Z, public documentation) and numbered tab shortcuts of newer versions.
- The contents of the navigation bar's drop-downs (they need language services).

## Open questions

1. Where does a newly opened document's tab go: at the left end, at the right end, or next to the active tab? Please
   open three files one after another and capture the strip.
2. What decides the tab width? *Answered (capture of the options page, 2026-12-18):* two limits, 60 and 215
   (DOCWELL-008).
3. Does an inactive tab show its close button (and pin) while the pointer is over it? Please capture an inactive tab
   under the pointer, and the active tab's close button under the pointer, at 100% display scaling, so the hover
   colors can be measured.
4. How does a pinned tab look (the pin glyph upright? the close button always shown?), active and inactive? Please pin
   two tabs and capture the strip. (Where pinned tabs go is now the operator's decision, DOCWELL-026.)
5. How does a tab look while it is dragged along the strip: does it follow the pointer, do the others slide aside, is
   there a drop marker? Please capture the strip in the middle of such a drag. (That tabs can be reordered is now the
   operator's decision, DOCWELL-025.)
6. Answered by the tab list capture: DOCWELL-028 to DOCWELL-033.
7. What is the narrow "<<" item after the free space (DOCWELL-017), and what happens when it is clicked? Please
   capture the strip before and after clicking it.
8. Please capture the document well with every document closed.
9. Please capture a preview tab: select a file once in Solution Explorer (single click) and capture the strip.
10. When two open files have the same name, does the tab label add the folder or project to tell them apart?
11. Does middle-clicking a tab close it? Does double-clicking a tab do anything?
12. In the multi-row capture, the tab alone at the right end of the last row shows two glyph buttons and a brighter
    label. Is it a preview tab (DOCWELL-023), and what does its first glyph (a small box with a raised corner) do?
13. May pinned tabs be dragged into a different order among themselves, or do they always keep the order they were
    pinned in (DOCWELL-025, DOCWELL-026)?
14. With many more documents (for example 60), does the multi-row strip grow without limit, or does it stop at some
    number of rows and scroll? Please capture it.
15. Does choosing a hidden document from the tab list move its tab into the visible part of the strip, and where
    (DOCWELL-033)? Please capture the strip before and after choosing a hidden document.
16. In the tab list, does the highlight follow the pointer, and does the list scroll when it is taller than the
    screen?
