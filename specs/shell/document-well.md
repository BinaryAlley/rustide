# Document well

Observed in: Visual Studio 2022 (version not recorded), Windows, Dark theme as captured
Observer: agent session, 2026-12-17; revised by a second agent session, 2026-12-17, from two more captures (the tab
list open, and the tab strip in several rows) and the operator's review of Rustide's first document well (marked
**operator**); revised by an agent session, 2026-12-18, from the capture of the options page and the operator's decision
on the defaults (tab widths, tab colors, pinned tabs); revised by an agent session, 2026-12-21, from four captures of
the navigation bar and its drop-down lists (the bar closed, and its project, type and member lists open);
  revised by an agent session, 2026-12-24, from the observations of 2026-12-23 that answer the open questions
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

**Third round (2026-12-21).** Four captures show the navigation bar of a C# file of the operator's, at 100% display
scale, in a window whose well inner width is 1336 px in the first capture and 1882 px in the other three: the bar
closed with its three boxes filled, and each box's list open in turn (the project list with one row, the type list with
one row whose name is too long for its box, and the member list with 17 rows visible and more below). The documents'
names and code are the operator's and are not repeated here; measurements are in the table under "Navigation bar
drop-downs".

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
  active tab is the first one while others are open to its right; inferred as a rule).
  *Revised (2026-12-24; before, where a new tab goes was open):* a newly opened document's tab takes the first place,
  or with pinned tabs the first place after them, whichever tab was active (observed, questions 1 and 13). The other
  tabs move one place to the right.
  - It makes no difference how the document was opened, or by whom: a person, a command or an agent (decision).
  - Opening a file that is open already activates its tab, which stays where it is.
  - **The setting `document-well.insert-new-tabs-to-the-right`** (options page, "Insert new tabs to the right of existing
    tabs"), **off by default** as observed, puts the tab of a newly opened document in the last place instead. It counts
    for the documents opened from then on; the tabs that are there stay where they are (decision).
  - Documents that come back with their solution are not newly opened ones: they have the order they had, with either
    value of the setting (SOLSTATE-020).
- **DOCWELL-005** — The active tab is filled with its tab color (DOCWELL-013) over the full 22 px, so that it joins
  the line under the strip. Its label is black and bold (DOCWELL-024), starts 8 px from the tab's left edge, and is
  vertically centered.
  After the label come two black glyph buttons: a pin, drawn as a pushpin lying on its side (8 px wide), then 10 px
  further a close cross (10 px wide), with 5 px of tab fill after the cross (capture; MAINWIN-024).
- **DOCWELL-006** — An inactive tab starts 1 px lower than the active one and stops above the 2 px line. Its left
  4 px are a stripe in its tab color running from the top of the strip down into the line; then 1 px of frame
  background; then a dark gray fill (THEMEDARK-038), 19 px tall. Its label, in the dimmer gray of THEMEDARK-038,
  starts 4 px into the fill. Room for the two buttons is kept after the label (about 43 px), but no buttons are drawn
  while the pointer is elsewhere (capture; MAINWIN-025), except the pin of a pinned tab (DOCWELL-011).
  *Revised (2026-12-24; before, how it looks under the pointer was open):* while the pointer is over an inactive tab,
  its fill and its label are lighter (THEMEDARK-038), and it shows both buttons, the pin and the close cross, at the
  places they have on the active tab; its stripe stays (observed, question 3). They work as on the active tab, without
  making the tab the active one (observed for the pin, question 4; inferred for the close button).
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
- **DOCWELL-010** — The active tab shows its close button while the user works in the document; clicking it closes that
  document, the same as EDITOR-081 does for the active document (capture for the button; the action follows from the
  glyph, inferred). *Revised (2026-12-24; before, the active tab always showed it):* **while a tool window has the
  focus, the active tab does not show it**; it is back when the document has the focus again, or while the pointer is
  over the tab (observed, question 3). Its place stays empty meanwhile, so the tab keeps its width. An inactive tab
  shows it only while the pointer is over the tab (DOCWELL-006).
- **DOCWELL-011** — The active tab shows its pin button when it shows its close button (DOCWELL-010). Clicking it pins
  the document; clicking it on a pinned tab unpins it. Where pinned tabs go is DOCWELL-026 (operator). The pin shows the
  state, as that of a tool window does (DOCK-002): **lying on its side while the document is not pinned, upright while
  it is** (operator, 2026-12-19; the first as captured). *Revised (2026-12-24; before, the active tab always showed its
  pin, and what else is different in a pinned tab was open):* while a tool window has the focus, the active tab shows
  no pin (observed, question 3), and **an inactive tab that is pinned always shows its upright pin**, without the close
  cross while the pointer is elsewhere (observed, question 4). So a pinned tab keeps its pin also while it is the active
  one and a tool window has the focus (decision; not observed).
- **DOCWELL-012** — Clicking a tab makes its document the active one: its tab takes the active look (DOCWELL-005) and
  its view fills the well (inferred).
- **DOCWELL-049** — A click with the middle mouse button on a tab closes its document, and an inactive tab closed so
  leaves the active one active (observed 2026-12-23, question 11).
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
  the setting says (capture). The one exception is a document about one project, such as a NuGet window: while the tabs
  are colored by project, its tab has the color of that project (NUGET-002, capture).
- **DOCWELL-041** — The state of each document names its tab color, for example `teal`, or null, so that agents can read
  what the user sees (AGENTS.md rule 61; decision).
- **DOCWELL-014** — Dragging a document by its tab moves it with the dock guides for documents, which allow docking
  only within the document area; Ctrl while dragging moves it without docking (public documentation; DOCK-026,
  DOCK-027, DOCK-029). A drag that stays within the strip reorders the tabs instead (DOCWELL-025).
  *Revised (2026-12-24; before, only Ctrl + double-click floated a document):* **a plain double-click on a tab floats
  its document** in a window of its own (observed, question 11); Ctrl + double-click toggles between floating and its
  last docked place (public documentation).
  *Revised (2026-12-30, the operator: "you cannot drag out editor tabs"; before, documents could not float in Rustide
  yet):* what floating is, and the way back, is in DOCWELL-067 to DOCWELL-076. **Later stage:** the guides that would
  split the well into groups of documents.

### Active label, reordering and pinning

- **DOCWELL-024** — The active tab's label is drawn in the bold weight of the UI font; inactive labels use the regular
  weight (operator: "current active tab should have a bold text"). The product does not do this by default: its
  captures show the active label in the regular weight, at the same width as the same name in the regular weight, and
  it offers bold as an option (public documentation: "apply bold formatting to your current active tab"). The tab's
  width follows its bold label, so a tab may grow slightly when it becomes active (inferred); its label is shortened by
  DOCWELL-008's rule measured in the bold weight.
- **DOCWELL-025** — The user reorders tabs by dragging a tab along the strip (operator: "tab headers should be
  rearrangeable"). *Revised (2026-12-24; before, the tab followed the pointer and the others opened a gap for it):*
  Pressing on a tab activates it. **While the pointer is over the tab's own place, nothing moves; as soon as it has come
  onto another tab, the dragged tab stands in that tab's place**, and that tab, with those between the two, has moved up
  by one: neighbors change places. Every tab is drawn whole in its place in the row; none is drawn under the pointer,
  there is no gap and no marker. Releasing leaves the order as it is shown (observed, question 5).
  - A tab that is wider than the dragged one is still under the pointer after the two have changed places. They change
    back only when the pointer returns to where that tab did not stand before, so that they do not change to and fro at
    every movement (decision).
  - Between two tabs nothing moves; in the free space after the last tab of a row, the dragged tab takes the place after
    that tab (decision).
  - Dragging the tab vertically out of the strip by more than about a tab's height turns the drag into the docking drag
    of DOCWELL-014 (inferred), which goes on as DOCWELL-071 says. Esc during the drag puts the tab back (inferred).
  - A drag never crosses the boundary between pinned and unpinned tabs. Pinned tabs change places among themselves in
    the same way (observed, question 13), and stay among the pinned tabs (public documentation, for the keyboard way of
    moving tabs in a newer version: "movement preserves the boundary between pinned and unpinned tabs"). An unpinned tab
    stops at the first place after the last pinned tab; in the product, an unpinned tab that comes onto a pinned one
    leaves the strip and floats (observed, question 5). Rustide lets it stop there: it leaves the strip only when it is
    dragged out of it (decision, 2026-12-30).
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
  (THEMEDARK-063): first a tab list button (a small downward triangle), then 9 px further a small gear (10 px wide),
  ending 1 px before the well's right border (capture; MAINWIN-028). *Revised (2026-12-24; before, the bar stood over
  the triangle at all times):* **while every document has a tab in the strip, the glyph of the tab list button is the
  triangle alone; while at least one has none, a short bar stands over it**, 8 × 2 px, 2 px above the triangle
  (observed, question 7). So the button tells whether tabs are left out; agents read the same from the hidden tabs in
  the state (DOCWELL-038).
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
  their tabs appear whole). Rustide draws its own file type glyphs (AGENTS.md rule 16). A document that shows no file can
  have a glyph of its own here, as the Memory Profiler has (MEMPROF-002); any other has the one of a plain file (decision,
  2026-12-26).
- **DOCWELL-031** — The list holds every open document, visible tabs and hidden ones alike, sorted alphabetically by
  name, ignoring case, independent of the order of the tabs in the strip (capture: 24 rows in alphabetical order
  while the strip's order is not alphabetical). Hidden documents look the same as visible ones (capture; the product
  can show them in italics as an option, public documentation; Rustide gets it as a setting, see
  ../options/settings-index.md).
- **DOCWELL-032** — The active document's row is filled with the tab color from the stripe to 2 px before the list's
  right border, its name in black, in the regular weight (capture). *Revised (2026-12-24; before, a row under the
  pointer looked like that instead of the active one's):* **the row under the pointer is marked in another way, and the
  active document's row keeps its look meanwhile**: it has a frame of 1 px around a lighter fill (THEMEDARK-064), 22 px
  tall with the frame, from the stripe to 2 px before the list's right border, and a close cross near its right end,
  whose middle is 13 px before the frame's right line (observed, question 16).
  - There is one mark. It is on the active document's row when the list opens; the pointer moves it to the row it comes
    onto, the Up and Down keys move it, and typing a letter moves it to the next name starting with that letter. Enter
    chooses the marked row (inferred). It looks the same wherever it came from (decision).
  - On the active document's row the mark shows only as the close cross (decision).
  - Clicking the close cross closes the list and that document, as the close button of its tab does: with unsaved
    changes it asks first (decision; the cross was not clicked in the product).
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
  (observed; MAINWIN-030). *Revised (2026-12-24; before, it was open whether the line and the buttons are drawn):*
  there is no line under the strip, no tab list button, no gear (observed, question 8) and no border (THEMEDARK-046)
  around the well.

### Navigation bar

- **DOCWELL-020** — For a code document, a navigation bar 22 px tall sits between the tab strip and the text, across
  the full width of the document's view (capture). Its background (THEMEDARK-062) shows as a 1 px edge above, 2 px below, 1 px at the left
  and 5 px gaps between three drop-down boxes of equal width (about 466 px each at a well width of 1429 px), each 19 px
  tall, filled with a lighter gray. Right of the third box, after 2 px of the bar's background, an 18 px wide button
  with a darker fill sits directly above the vertical scroll bar (DOCWELL-022).
- **DOCWELL-021** — The three boxes show, left to right: the project the document belongs to, the type the caret is in,
  and the member the caret is in, or the nearest type and member when it is in none (DOCWELL-042). Each shows a 16 px glyph for the kind of item 4 px from its left edge, then the
  item's name in near-white UI text starting 21 px from the box's left edge, and a small downward arrow (6 × 3 px)
  2 px from its right edge. A name too long for its box is cut off at the arrow without an ellipsis. The member box
  shows the member's full signature with parameter types and default values (capture). Opening a box lists the
  items of that kind to jump to (inferred from the arrows). Ctrl+F2 moves focus to the navigation bar (public
  documentation). The contents need the language services; the bar is built now (DOCWELL-042 to DOCWELL-048).
  *Revised (third round):* the glyph's 16 px square sits 2 px from the box's left edge (its drawn pixels
  begin 3 px in), the text begins 20 px from the left edge, and the boxes are 617, 616 and 619 px wide at a well
  inner width of 1882 px (DOCWELL-042).
- **DOCWELL-022** — The button at the right end of the navigation bar shows a light gray glyph of two short arrows
  pointing away from a pair of horizontal lines (11 × 13 px). It splits the editor into two panes (inferred from the
  glyph; the Window menu's Split command does the same, public documentation).
  *Revised (2026-12-22):* splitting is specified in [../editor/split-editor.md](../editor/split-editor.md); the button,
  its tooltip and its gestures are SPLIT-001 to SPLIT-003, and while the editor is split the button is not shown
  (SPLIT-009). The button is no longer drawn with the not-implemented wash.
- **DOCWELL-042** — **What the boxes show** (capture, 2026-12-21; DOCWELL-021):
  - The project box shows the project of the open solution that the file belongs to: its project glyph (the project's
    kind, as the Solution Explorer shows it) and its name, for example `Nemera.Domain` with the C# project glyph. A
    file that belongs to no project leaves the box empty (inferred).
  - The type box shows the fully qualified name of the type the caret is in, its namespace and any enclosing types
    included (`Nemera.Domain.Core.BoundedContexts.AudioLibraryBoundedContext.MusicLibraryAggregate.Artist` in the
    type capture), with the glyph of the type's kind and accessibility overlay. A caret in no type shows the
    nearest type instead: the first type that begins after the caret, or, when none does, the type that ends last
    before it (decision: the last one by its place in the text). So a file that was just opened, with the caret at its start, shows its first type (operator,
    2026-12-22; capture 2026-12-22-12-04-00.png: the caret on line 1, in the `#region` above the namespace, shows the
    type declared on line 14). The box is empty only when the document declares no type.
  - The member box shows the member of the shown type the caret is in, written as the member list writes it
    (DOCWELL-046): its name for a field, property, event or enum member, its name with its parameter list for a method
    or constructor. It has the member's kind glyph, with the accessibility overlay over it (a padlock for a private
    member, as in the field `_contributors`). An extension method has a glyph of its own, and its parameter list
    leaves out `this` before the first parameter; a static class has the glyph of any class (observed, operator,
    27 Dec). A caret in no member shows the nearest member of the shown type by the
    same rule: the first member that begins after the caret, or else the member that ends last before it (the same
    capture: the caret above the type shows `DurationInSeconds`, the first member declared in it, although the list
    orders it after others). The box is empty only when the shown type declares no member. The nearest type and
    member are written in the same text color as one that holds the caret (capture: #FAFAFA in all three boxes). The
    rule of the first item after the caret, and else the last one, is that of Roslyn's navigation bar (its public
    source, MIT license), which there marks such an item as dimmed; the capture shows no dimming. A documentation
    comment (`///`) that stands directly above a type or member belongs to that declaration, so a caret in it shows
    that type and member (operator, 2026-12-22; capture 2026-12-22-09-06-00.png: the caret in the documentation
    comment above the constructor shows `EntityId(TId value)`).
  The boxes follow the caret as it moves and as the text or the solution changes. Each is 19 px tall, and the open box
  is 21 px tall with its border (DOCWELL-043). The text and the arrow keep their places while the bar is narrow; a
  name too long is cut off at the arrow's left side without an ellipsis (capture: the type box ends in `...Mus`).
- **DOCWELL-043** — **Look while open and focused** (capture, 2026-12-21; EDITOR-115 capture): while its list is open,
  a box is filled #3D3D3D and has a 1 px #707070 border: the border takes the box's border row 1 px above and 1 px
  below the 19 px the closed boxes fill, so the open box is 21 px tall (the capture shows the border around the top,
  left and bottom sides; Rustide draws the right side too, decision). While the keyboard focus is on a box, the box is
  filled #3D3D3D and a dotted 1 px outline of #9B9B9B dots runs just inside its edges (EDITOR-115; Rustide uses its
  focus outline color, THEMEDARK-245). A box under the pointer is inferred to take the #3D3D3D fill as well, without
  the dotted outline.
- **DOCWELL-044** — **Opening and closing a list** (capture, 2026-12-21): clicking a box opens the list of its items
  directly below it. The list's right border lines up with the box's right border, and its top border lies on the row
  just under the box's bottom border. The list is at least as wide as its box; when its widest row needs more, the
  list grows to the left, keeping its right border lined up with the box's, and never past the window's left edge
  (type capture: a 559 px list under a 436 px box; member capture: a 1869 px list under a 619 px box, reaching the
  window's left edge). A row longer than the list is cut off at the row's right edge without an ellipsis (member
  capture, whose longest signatures are cut off). Clicking the open box again, clicking the box of another list,
  clicking outside the list, or pressing Esc closes it. Choosing a row closes the list: for the type and member lists
  the caret goes to the start of that declaration's name, the view scrolls it into view, and the document is not
  edited; for the project list the chosen project becomes the one the first box shows. The lists hold the
  declarations of the current document only; members of a partial class declared in another file are not listed
  yet (the product lists them grayed out, public documentation). A box with no items opens no list (decision).
- **DOCWELL-045** — **List and row look** (capture, 2026-12-21): the list is a box with a 1 px #424242 border, a
  #2E2E2E fill and its font the UI font (THEMEDARK-335). Inside its border are 2 px of fill, then a row box as wide
  as the rest, 1 px shorter than the row on the top and bottom. Rows are 21 px apart. Each row shows, left to right:
  the item's 16 px glyph, whose square starts 4 px from the list's left border (1 px inside the row's box), and the
  item's text starting 21 px from the list's left border; the glyph carries the kind's glyph with the accessibility
  overlay over it, as the completion list draws them (COMPLETION-120, COMPLETION-121): a C# project's glyph for the
  project, the type's kind glyph for a type, the field glyph with a padlock for a private field, the method glyph with
  a padlock for a private constructor and without one for a public method, a wrench for a property. A row at rest has
  #D6D6D6 text on the list's fill and no border (capture). The highlighted row has a 1 px #808080 border around its
  row box, a #3D3D3D fill, and #FAFAFA text (capture: the field `_contributors` in the first row). The row of the
  item the box shows is highlighted when the list opens (captures: the only row of the project and type lists, and
  the `_contributors` row of the member list); the pointer over another row highlights that row, and the keys of
  DOCWELL-047 move the highlight (inferred). A row's text is cut off at the row's right edge without an ellipsis
  (capture, DOCWELL-044).
- **DOCWELL-046** — **Rows of the lists, their order and scrolling** (capture, 2026-12-21):
  - *Project list*: every project of the open solution that the file belongs to, in the order of the projects' names
    ignoring case. Each row has the project's glyph and name (capture: the one row `Nemera.Domain`).
  - *Type list*: every type declared in the document, nested types included, each named with its namespace and
    enclosing types, with the type's kind glyph and accessibility overlay, ordered by name ignoring case (capture:
    the one row `Nemera.Domain.Core.BoundedContexts.AudioLibraryBoundedContext.MusicLibraryAggregate.Artist`).
  - *Member list*: every member declared directly in the type the type box shows (DOCWELL-042), whether the caret
    is in that type or only near it — fields, constants, events, methods,
    constructors, destructors, properties, indexers, operators and enum members — ordered by name ignoring case,
    with punctuation such as `_` before letters, and members of one name in the order of their declarations (capture:
    `_contributors`, `_genres`, `_ipis`, `_isnis`, `_ratings`, `_removedAlbums`, `_tags`, `AddAlbum(Album album)`,
    `AddTrackToAlbum(Album album, Track track)`, `Albums`, `Aliases`, `Area`, `Artist(...)`, `BeginArea`,
    `Contributors`, `Country`, `Create(...)`). A field, property, event or enum member shows its name. A method or
    constructor shows its name and its parameter list in parentheses; an indexer `this` and its parameter list in
    square brackets; an operator the operator and its parameter list. Each parameter is its type and its name, with
    ` = ` and its default value after them when it has one (capture: `AddAlbum(Album album)`,
    `Artist(ArtistId id, LibraryId libraryId, string name, ...)`).
  - The list is as tall as its rows with its two borders, and at most 17 rows (the captures show one-row lists of
    23 px and a 17-row list of 360 px with more members below). When the rows do not fit, the list scrolls and shows
    a scroll bar inside its right border, 19 px wide, on the list's fill: a 9 × 5 px #999999 up triangle at the top
    and down triangle at the bottom, 6 px from the list's inner top and bottom, and a #4D4D4D thumb 9 px wide between
    them (capture: a 108 px thumb at the top of a list of about 52 rows). Turning the mouse wheel scrolls the list
    three rows per notch (inferred from the completion list); clicking an arrow scrolls one row, clicking the track
    above or below the thumb pages by the rows shown, and dragging the thumb moves the list with the pointer
    (inferred).
- **DOCWELL-047** — **Setting and keyboard** (public documentation; EDITOR-115; operator): the setting
  `editor.navigation-bar` (Text Editor > All Languages > General, "Navigation bar", on by default, one value for all
  languages) shows or hides the bar. With it off, the document view starts directly below the tab strip. A language
  that does not offer navigation items shows no bar either. If the bar is not shown, its commands report that the
  navigation bar is not available (AGENTS.md rule 30). Ctrl+F2, Ctrl+Alt+Up Arrow and Ctrl+Alt+Down Arrow while the
  text editor has the focus move the keyboard focus to the bar's project box (EDITOR-115); with the bar focused, Tab
  and Shift+Tab move from box to box, Enter or Down Arrow opens the focused box's list, and Esc returns the focus to
  the text without choosing (public documentation: Tab moves from box to box, Enter selects the focused item and
  returns to the code window, Esc returns the focus to the code without selecting; the arrow to open is inferred).
  While a list is open, Up and Down move the highlighted row, Enter chooses it, and Esc closes the list and returns
  the focus to the text (public documentation for Enter and Esc; the arrow keys are inferred).
- **DOCWELL-048** — **Automation** (AGENTS.md rules 22 and 61, 2026-12-21): the commands `editor.focus-navigation-bar`,
  `editor.navigation-bar.open` (argument `box`: `project`, `type` or `member`; the focused box when left out),
  `editor.navigation-bar.close`, `editor.navigation-bar.select-next`, `editor.navigation-bar.select-previous`,
  `editor.navigation-bar.choose` (argument `index`; the highlighted row when left out),
  `editor.navigation-bar.scroll` (argument `rows`), `editor.navigation-bar.next-box`,
  `editor.navigation-bar.previous-box` and `editor.navigation-bar.leave` run headless and through MCP. Each open
  document's state has `navigationBar`: `isVisible`; `focus` (`project`, `type`, `member`, `list` or null); `project`,
  `type` and `member`, each the box's value as `{ name, kind, accessibility, icon }` or null when the box is empty;
  and, while a list is open, `list`: `{ box, highlighted, firstVisibleRow, items }`, where each item is
  `{ text, kind, accessibility, icon }` in the list's order (DOCWELL-046).

- **DOCWELL-056** — **Next Method and Previous Method** (rows of the Edit menu, MENUBAR-028, observed without a shortcut; the
  public documentation does not describe them, so this is a decision of 2026-12-29). `edit.next-method` puts the caret
  before the name of the first method that begins behind the caret, and `edit.previous-method` before that of the last one
  whose name begins before it; from inside a method that is the method itself. Methods are the methods, constructors and
  operators that the member list shows as methods (DOCWELL-046), of all types of the file in the order of the text. The
  caret is brought into view, and the movement counts for the navigation history. Behind the last method, or before the
  first one, the caret stays and the status bar says so; it does not go round. The commands use the types and members
  that are known already and wait for nothing. They are disabled in a file whose methods Rustide does not know.

### Preview tab

- **DOCWELL-023** — A document can be opened as a preview: its tab appears on the right side of the tab strip, and it
  becomes an ordinary open document when it is edited or opened explicitly (public documentation). The tab stands alone
  at the right end of the last row, just before the tab list button, and always shows; the other tabs get the room that
  it leaves (observed, answers 9 and 12). In tab order it is the last one (decision). It looks like any other tab, active
  or not, with one difference: in the place of the pin it has the glyph of Keep Tab Open, a small box with a raised
  corner, before the close cross (observed). Both glyphs always show, unlike those of other tabs
  (DOCWELL-010), since the first one tells that the tab is a preview (captures, answers 9 and 12; that it is so at any
  time is a decision).
- **DOCWELL-050** — **One preview.** The well has one preview tab at most (observed, [go-to-definition.md](../editor/go-to-definition.md),
  answer 3). Opening another document as a preview takes its place: the document that was there closes, as if by its
  close button. Opening something as a preview that is open already goes to its tab, which stays what it is (decision).
- **DOCWELL-051** — **Keeping it.** The preview becomes an ordinary tab, at the place of a new one (DOCWELL-004;
  observed), and stays active if it was:
  - by **Keep Tab Open** (`window.keep-tab-open`, Ctrl+Alt+Home), whose glyph has the tooltip "Keep Tab Open
    (Ctrl+Alt+Home)" (observed). Without a `path` it keeps the preview, active or not; it is disabled while there is
    none, and does nothing to a tab that is an ordinary one (decision);
  - by a double click on its tab (decision);
  - when its text, or that of the document it shows beside something else, as a comparison does, is changed. A document
    with unsaved changes is never a preview: one that has them when it is opened gets an ordinary tab at once (decision);
  - when it is opened as an ordinary document, such as by a double click in the Solution Explorer or File > Open;
  - when its tab is pinned or moved to another place by a command (decision). It cannot be dragged along the strip
    (decision).
- **DOCWELL-052** — **What opens as a preview**: a comparison (COMPARE-013); a file that the default action of Git
  Changes opens (GITCHANGES-054); a file that going to a symbol opens (GODEF-002; observed); a file that is shown while
  the focus stays in a list of results (FINDFILES-034, FINDREF-013; observed); and the selected file of the Solution
  Explorer (SETOOL-014). All else opens an ordinary tab.
- **DOCWELL-053** — **Settings** (OPTENV-014). `document-well.open-new-files-as-preview`, on by default: when it is off,
  whatever opens as a preview gets an ordinary tab, and a preview that is there stays one.
  `document-well.preview-files-in-find-results`, on by default: whether the files of a list of results do. Both count
  from the next document on.
- **DOCWELL-054** — **In all else it is a tab like the others**: closing, saving, the order of use, navigating backward
  and the tab list. What is remembered of a solution leaves it out, so it does not come back after a restart (decision).
- **DOCWELL-055** — **Automation.** Each document in `shell.documents` has `isPreview`. `file.open-file` takes `preview`,
  true or false (the default), which opens the file as a preview.

### The context menu of a tab

- **DOCWELL-057** — **A right click on a tab** makes its document the active one (observed, answer 17) and opens the
  context menu of the tab at the pointer (operator, 2026-12-30). Every row acts on the document of the tab that was
  clicked, by its path, not on whatever is active when the row is chosen (operator). The rows, with a separator between
  the groups (operator's capture of 2026-12-30, answer 17):

  | Group | Row | Icon | Shortcut | Command |
  |---|---|---|---|---|
  | 1 | "Save " and the name | save | Ctrl+S | `file.save` with `path` |
  | 1 | Close | none | Ctrl+F4 | `window.close-document` |
  | 1 | Close All Tabs | not drawn yet | none | `window.close-all-tabs` |
  | 1 | Close Document Tabs | not drawn yet | none | `window.close-document-tabs` |
  | 1 | Close Other Tabs | none | none | `window.close-other-tabs` |
  | 1 | Close All But Pinned, only while a tab is pinned | none | none | `window.close-all-but-pinned` |
  | 1 | Restore Closed Tab | none | Ctrl+K, Ctrl+Z | `window.restore-closed-tab` |
  | 2 | Copy Full Path | copy | none | `window.copy-full-path` |
  | 2 | Open Containing Folder | none | none | `window.open-containing-folder` |
  | 3 | Float | none | none | `window.float-document` |
  | 3 | Float All | none | none | `window.float-all-documents` |
  | 4 | Pin Tab | pin | none | `window.pin-tab` |
  | 4 | Set Tab Color ▸ | none | none | none yet |
  | 5 | Git ▸ | none | none | none yet |
  | 6 | New Horizontal Document Group (DOCWELL-078) | new-horizontal-document-group | none | `window.new-horizontal-document-group` |
  | 6 | New Vertical Document Group (DOCWELL-078) | new-vertical-document-group | none | `window.new-vertical-document-group` |
  | 6 | Move to Next Document Group (DOCWELL-078) | none | none | `window.move-to-next-document-group` |
  | 6 | Move All to Next Document Group (DOCWELL-078) | none | none | `window.move-all-to-next-document-group` |
  | 6 | Move to Previous Document Group (DOCWELL-078) | none | none | `window.move-to-previous-document-group` |
  | 6 | Move All to Previous Document Group (DOCWELL-078) | none | none | `window.move-all-to-previous-document-group` |
  | 7 | Set Tab Layout ▸ | none | none | none yet |
  | 7 | Show Tabs in Multiple Rows, with a check mark while it is on | none | none | `window.show-tabs-in-multiple-rows` |
  | 7 | Toggle Multiple Rows with Mouse Wheel, with a check mark while it is on | none | none | `window.toggle-multiple-rows-with-mouse-wheel` |

  Close All But Pinned is in the capture of 2026-12-23, when two tabs were pinned, and not in the one of 2026-12-30;
  that it comes with the pinned tabs is inferred. The three submenus are not implemented and so red (AGENTS.md rule 30).
  *Revised (2026-12-30; before, the rows for document groups were red too):* which rows of group 6 a tab has is in
  DOCWELL-078; without any of them, its separator is missing too. What the rows of group 3 do is in DOCWELL-070; "Float
  All" is disabled while no document has its tab in the well.
- **DOCWELL-058** — **The menu of other tabs** (decision, 2026-12-30):
  - a pinned tab has "Unpin Tab" in the place of "Pin Tab", as the tooltip of its pin says;
  - a preview has the row "Keep Tab Open" (`window.keep-tab-open`) before "Pin Tab", as the tab of a peek view has it
    (PEEK-028);
  - unsaved changes change no row. "Save" can be chosen without them too and then writes nothing (FILECMD-023,
    FILECMD-024). For a new document that was never saved it asks for the file (FILECMD-051);
  - a document that shows no file, a never-saved one included, has no path to copy and no folder, so "Copy Full Path"
    and "Open Containing Folder" are disabled;
  - "Close Other Tabs" is disabled while there is no other tab.
- **DOCWELL-059** — **Closing several tabs.** Close All Tabs closes every tab, the pinned ones too (observed, answer
  17). The rest is a decision: Close Document Tabs closes the tabs of documents, which are those that close with the
  solution (RECENTSLN-008), and leaves windows among the documents, such as the Git Repository window. Close Other Tabs
  closes all but the one named, the active one when left out, the pinned ones too; that one is the active one then. Close
  All But Pinned closes every tab that is not pinned. When something would be lost, one question names all of it before
  anything closes, as when the solution closes (EDITOR-121): Cancel, or a save that fails, leaves every tab open.
  While an unsaved document among them is closed to the agent that closes them, nothing closes, and the refusal names that
  document: the names and paths of open documents are no secret to agents, only the text of what is closed to them is
  (MCPOPTIONS-054, MCPOPTIONS-059, RECENTSLN-012, FILECMD-045). When a person closes them, such an agent can answer the
  question only with Cancel; any other answer of it leaves the question open (QUESTION-070).
- **DOCWELL-060** — **Restore Closed Tab** opens the file again whose tab was closed last, with the caret and the scroll
  position it had; run again, it goes on to the one closed before that (public documentation for the first; decision for
  the rest). Of tabs closed together, the one used last comes first. It gets an ordinary tab where a new one goes
  (DOCWELL-004), not pinned. What counts are files whose tabs the user or an agent closed, singly or several at once, not
  those that closed with their solution or gave way to another preview. A file that is open again is passed over. The last
  100 are remembered, until Rustide exits. The command is disabled while there is none (observed, [docking.md](docking.md),
  answer 15). An agent cannot restore a file that is closed to it, also when only a link leads out of its folders, is
  told so without its name, and the file stays the next one for the user (decision). Where a link leads takes a look at
  the disk, so an agent that is kept to folders gets the answer "started" with a number: `shell.documents` has the file
  once it is open again, and otherwise `shell.status-bar` says why it is not (decision, 2026-12-30; as FILECMD-045).
- **DOCWELL-061** — **Path and folder** (decision). Copy Full Path puts the path of the file on the clipboard as text, and
  the status bar says so (as PEEK-028). Open Containing Folder shows the folder of the file in the file manager of the
  system; when that fails the status bar says why. It starts a program, so an agent needs Run Programs for it, as for the
  folders of the Solution Explorer (SECTX-047). Both take `path`, the active document when left out.
- **DOCWELL-062** — **Two settings** (OPTENV-014), which agents may change and the last two rows switch:
  - `document-well.show-tabs-in-multiple-rows`, off by default, says whether the tabs are in several rows (DOCWELL-035).
    The mouse wheel over the strip and `window.set-tab-layout` change it too, so the choice is remembered (DOCWELL-034);
  - `document-well.toggle-multiple-rows-with-mouse-wheel`, on by default, says whether the wheel does that. While it is
    off, turning the wheel over the strip does nothing, and the hint of DOCWELL-037 does not show (decision).
- **DOCWELL-063** — **Automation.** The state `shell.documents` has the rows of the active document's tab as `tabMenu`.
  All commands of the menu run headless and through MCP. `file.save` takes `path`, the path of an open document to save
  in the place of what it applies to otherwise (FILECMD-020); it is enabled as without it (decision). Documents with
  unsaved changes that only a comparison shows are in `withoutTab` (COMPARE-109).

### Floating documents

The operator, 2026-12-30: a file that is opened gets an editor and a tab, but it cannot be taken out of the main window to
move it to the second screen. Two captures of the operator of the same day show a floating document
(2026-12-30-10-44-30.PNG) and one that is dragged back onto the row of tabs (2026-12-30-10-47-30.PNG). Where a requirement
says decision, neither the operator nor a capture says it.

- **DOCWELL-067** — **A document is in the well or floats** in a window of its own, which holds that document alone. It is
  the same document in either: its text, the steps of Undo, the mark of unsaved changes, the split of its editor, the
  carets and selections, the scroll position and the zoom stay as they are, both ways (operator). What is typed in a box of
  a document, such as a page of project properties, counts once the user leaves the box, in whatever window that is, and
  also when the document changes its window meanwhile (decision; PROJPROP-030, MEMPROF-031). The place that it floated
  at last is not kept once it is docked (decision).
- **DOCWELL-068** — **The window** is a small main window without menu bar, toolbars and status bar (capture). From top to
  bottom:
  - the title bar of the program, as the main window has it: our icon, the title, Minimize, Maximize and Close. The title is
    the name of the solution, " - ", and the name of the document, or the latter alone without a solution. The window has a
    thin border in the accent color, which the desktop draws where it has one, and an entry in the taskbar;
  - a complete document area with the margin of the main window around it (6 px, capture): a row of tabs with the tab of
    this document, which has its pin and its close button, and at the right end of the row the triangle of the tab list
    and the gear; below it the document with its navigation bar, its text and the row at its bottom. The tab list of this
    window lists its own document only (decision).

  At first the window is as large as the well (observed, answer 11).
- **DOCWELL-069** — **The well without it.** Its tab is gone from the strip and from the tab list of the main window
  (observed, answers 11 and 16), and a hidden tab may get the room. The well shows the document of its own that was used
  last, also while the user works in a floating one, whose tab then has the accent color alone. The well is empty when it
  has none (decision). The Window menu lists floating documents after those with tabs (decision).
- **DOCWELL-070** — **Floating and docking by command.** The first and the last act on the document at `path`, or on the
  active one:
  - `window.float-document`, "Float": `x`, `y`, `width`, `height` and `monitor` say where and how large, as for
    `window.float` (DOCK-043). A document that floats already moves there; without any of them it stays where it is.
  - `window.float-all-documents`, "Float All": each document of the well gets a window, each a little to the right of and
    below the one before (decision). It is disabled while the well has none. The active document stays that.
  - `window.dock-document`, "Dock": back into the well, at the place `index` among the tabs, or where a new tab goes
    (DOCWELL-004; decision). It does nothing to a document that has a tab there.

  After "Float" and "Dock" the document is the active one and has the focus.
- **DOCWELL-071** — **Floating and docking by mouse.**
  - A tab that is dragged out of the strip (DOCWELL-025) **floats where it is let go**, with the title bar under the
    pointer, also on another monitor (operator). While it is dragged a frame in the main window shows its outline, and the
    tab stays where it was (decision). Esc ends the drag, and nothing has changed; so does letting it go on the strip.
  - While the window of a floating document is moved over the document area, a cross of **five targets** shows in the middle
    of it: the center, which makes it a tab again, and the four inner ones, for groups of documents, which are not
    implemented and so are red (capture; DOCK-056). There are no outer ones and none at the edges of the main window.
  - With the pointer over the **row of tabs** of the main window, letting go makes it a tab at that place (operator;
    capture). It stays behind the pinned tabs, and a pinned one among them (DOCWELL-025). Meanwhile the preview has the
    shape of a tab with its page: a piece as large as a tab at the place that the tab gets, joined to the whole area
    below the row, in the see-through accent color and also over the dragged window (capture). On the center of the cross
    the preview is the same at the place of a new tab.
  - Ctrl during the drag keeps it from docking, and hides the targets (DOCK-027). Esc ends the drag.
  - A **double click on a tab** floats its document (DOCWELL-014, observed). Ctrl + double click does so too, and docks the
    document when the tab is that of a floating one. A double click on the preview tab keeps it open (DOCWELL-051), and
    with Ctrl floats it (decision).
- **DOCWELL-072** — **Working in it.** The floating document that has the focus is the active document. Typing, all
  shortcuts, the menus, saving, the debugger's line, breakpoints and everything else act on it as on one in the well
  (operator). What goes to a place in it, such as going to a definition or to an error, brings its window forward. All
  documents share one order of use. Next and Previous Document go through the tabs and then the floating documents
  (decision). When a document of the well closes, the one used last in the well follows it, and a floating one only when
  the well is empty (decision).
- **DOCWELL-073** — **Closing it.** Closing its window closes the document, and asks about unsaved changes like the close
  button of a tab. The window stays when the user cancels, and when saving fails (operator). While a dialog waits for an
  answer, nothing closes. Closing all documents or the solution, and exiting, treat it like the others (observed, answer
  17), and its window goes with it. When its file changes on the disk, it does what it does with a tab.
- **DOCWELL-074** — **Its place** is kept while it floats, with the monitor, and with the solution (SOLSTATE-036). A window
  whose title bar cannot be reached opens where it can, as in DOCK-051. Where floating windows are inside the main window,
  as under Wayland, a floating document is a panel there with a title bar of our own that has the title and Close, and what
  DOCK-070 says of panels holds for it: moving, resizing, staying within reach, and docking with a drag. The panels of tool
  windows lie in front of those of documents (decision). **Later stage:** making a window of the desktop of such a panel, as
  in DOCK-071.
- **DOCWELL-075** — **Settings** (OPTENV-014; what they do follows from their names).
  - `document-well.floating-documents-stay-on-top`, off by default: when it is on, the windows of floating documents stay
    above the main window, as those of tool windows do (DOCK-031). It counts from the next time a window opens.
  - `document-well.keep-pinned-when-floating`, off by default: when it is on, a pinned document stays pinned when it leaves
    the well, and when it comes back. When it is off, both unpin it.

  A preview that floats becomes an ordinary document (decision, as for moving its tab, DOCWELL-051).
- **DOCWELL-076** — **Automation.** Each document in `shell.documents` has `floating`: null for one in the well, otherwise its
  `x`, `y`, `width`, `height` and `monitor`. `shownInWell` is the path of the document that the well shows. `window.tab-list`
  takes the `path` of a floating document for the list of its window. None of the commands changes more than the place of
  a document on the screen, so none needs a permission (ADR 0006).

### Document groups

Documents can stand side by side in the well, or one above the other, each group with a row of tabs of its own. What the
product does is in answer 17. **Rustide differs from it on purpose** in which tab goes where: the product puts the tab
that was clicked into the new group at the right, or below. The operator, 2026-12-30: that feels backwards; the file that
was clicked belongs at the left, and the file whose tab is at its right belongs in the group at the right.

- **DOCWELL-077** — **Groups.** The well has one group or several. They stand all side by side or all one above the other
  (observed: the menu offers no other direction while there are two). Each has its own row of tabs, tab list button and
  tab list, and below them the document of its own that was used last, with its navigation bar and the row at its bottom
  (observed). Between two groups is a gap as wide as the one between docked windows, 6 px (observed). Only the first group
  has the gear (observed). The tab of the document that shows has the active look in each group, and only the group with
  the focus shows the close button on it (observed; DOCWELL-010).
  - What this spec says of the order of the tabs, of pinned ones, of tabs that do not fit and of places counted from 0 holds
    for each group by itself. The well still has one preview (DOCWELL-050); it stands at the end of the group that it was
    opened in (decision). What closes or floats several tabs does so in all groups (decision).
  - **The group with the focus** is that of the document of the well that was used last, also while the user works in a tool
    window or a floating document (decision). A click into a group gives it the focus.
- **DOCWELL-078** — **The rows of the menu** (observed, answer 17, except as said):
  - "New Vertical Document Group" and "New Horizontal Document Group" while the group of the tab has several tabs. With
    several groups, only the one that makes another group in the direction in which they stand: the first while they stand
    side by side, the second while they stand one above the other.
  - "Move to Next Document Group" while a group follows, at the right or below, and "Move to Previous Document Group" while
    one comes before. The two rows with "Move All" stand right after those, while the group of the tab has several tabs.
    With three groups or more, one in the middle has the rows for both (decision).
  - A floating document has none of them (decision).
- **DOCWELL-079** — **New Vertical Document Group** (operator): afterwards the tab and **the tab at its right** stand side by
  side. **The one that was clicked stays in its group, at the left, in front and with the focus; the tab at its right goes
  alone into a new group at the right of that one**, where it is in front. All other tabs stay in the group at the left, in
  their order. If the tab is the last one, the tab at its left goes into the new group instead; the clicked one is at the
  left in every case.
- **DOCWELL-080** — **New Horizontal Document Group** does the same one above the other: the clicked one above, the tab at
  its right, or at its left if it is the last one, below (operator).
- **DOCWELL-081** — **For both** (operator, except as said):
  - the tab at the right is the next one in the order of the tabs, whether it is pinned, the preview (which is the last one)
    or hidden because it does not fit. A pinned one stays pinned. A preview that goes into another group becomes an
    ordinary document;
  - the new group stands directly beside the group it came from, and each has half of the room of that one. Other groups
    keep theirs;
  - a group with a single tab cannot be parted: its rows are missing, and the command says so.
- **DOCWELL-082** — **Moving to another group** (observed; operator): the tab becomes the first one there behind the pinned
  ones, in front and with the focus. A pinned one stays pinned and is the last of the pinned ones there; a preview becomes
  an ordinary document. "Move All" moves every tab of the group in the same way: they keep their order, and the tab of the
  menu is in front, with the focus (decision). There is no going round from the last group to the first (decision).
- **DOCWELL-083** — **A group without tabs** goes, whether its last tab was closed, moved or floated, and the others take its
  room, each as much more as it is larger (observed for two; decision for more). When the active document closes, the one
  used last in its group follows it, and one of another group only when that one is empty (decision).
- **DOCWELL-084** — **Where documents open.** A file that is opened, a tab that is restored, and a floating document that is
  docked without a place go to the group with the focus (observed for the first; decision for the rest). Opening a file
  that is open goes to its tab, in whatever group. A floating document that is let go on the row of tabs of a group becomes a
  tab there. A tab that is dragged out of its row floats as in DOCWELL-071, as large as its group (decision). Next and
  Previous Document go through the groups in their order (decision).
- **DOCWELL-085** — **Automation.** All six commands take `path`, the active document when left out, run headless and
  through MCP, and need no permission, since they only change where a tab is. None has a shortcut; one that the user gives it
  acts on the active document (operator). In `shell.documents`, `groups` has each group in its order: `documents`, the paths
  of its tabs in their order, `shown`, the path of the one in front, `hasFocus`, and `share`, its part of the room of the
  well. `groupDirection` is `side-by-side`, `one-above-the-other`, or null while there is one group. Each document has
  `group`, the place of its group counted from 0, or null when it floats. `rows` has the rows of all groups in their order,
  and `hidden` the hidden tabs of all. `window.dock-document` takes `group`, and its `index` counts in that group; one behind the last tab
  means the end, and a `group` that is empty or not there is refused with a sentence (decision, 2026-12-30).
  Groups come back with their solution (SOLSTATE-037).
- **Later stage:** dragging the gap between two groups to make one wider, dragging a tab straight from one row of tabs to that
  of another group, and the four inner targets of DOCWELL-071.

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

Third round. Navigation bar drop-downs (image pixels of the four 2026-12-21 captures; the bar's boxes start at image
x 8 in the member capture, x 4 in the closed-bar capture and x 4 or 227 in the two crops):

| Item | Value | How measured |
|---|---|---|
| Navigation bar | y 30–51 (22 px): background 1 px above the boxes (y 30), boxes y 31–49 (19 px), background 2 px below (y 50–51) | pixel rows |
| Boxes (closed bar, well inner width 1336) | fills x 4–438, 444–878, 884–1318 (435 px each); gaps 5 px; 1 px bar background left; 2 px gap, then the 18 px split button x 1321–1338 | pixel rows |
| Box content | icon square 16 px at box left + 2 (drawn pixels + 3 to + 16); text from box left + 20, capitals 9 px tall, #FAFAFA; arrow 6 × 3 px at box right − 2, #D6D6D6 | pixel columns |
| Open box | fill #3D3D3D, 1 px #707070 border on top, left and bottom (x 1250–1856 of a box at x 1250–1868, y 30–50); box 21 px tall | pixel rows and columns |
| Open box, type capture | box x 227–663 (437 px); list x 105–663 (559 px) | pixel rows |
| Open box, project capture | box and list x 4–440 (437 px) | pixel rows |
| List panel | border #424242 1 px (x 0 and 1868, y 51 and 410); fill #2E2E2E; list 1869 px wide under the 619 px member box at the window's left edge | pixel rows and columns |
| List padding and row box | 2 px fill inside the border; row box starts 3 px inside the list's left border and ends 3 px inside its right border (or 20 px when a scroll bar shows) | pixel rows |
| List rows | 21 px pitch (icons at y 55, 76, 97, ...); 17 rows visible in 360 px | pixel rows |
| Row icon and text | icon glyph x 5–18 of a row box at x 3, or 16 px square from x 4; first text pixel from x 21 (row 0's `_` from x 21) | pixel columns |
| Highlighted row | box x 3–1848 with a 1 px #808080 border (y 52–72, 21 px); fill #3D3D3D; text #FAFAFA | pixel rows and columns |
| Row text | #D6D6D6 at rest (brightest fully covered pixels), #FAFAFA highlighted; cut off at the row box's right edge | pixel samples |
| List scroll bar | 19 px wide (x 1849–1867), track #2E2E2E, thumb #4D4D4D 9 px wide (x 1855–1863), thumb y 82–189 (108 px); up triangle y 58–62 and down triangle y 399–403, 9 × 5 px, #999999 | pixel rows and columns |
| One-row list | panel y 51–73 (23 px): border, 21 px row, border | pixel rows |
| One-row list row | row box x 7–437 inside a panel at x 4–440; icon x 8–24; text from x 27 | pixel rows |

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
- Two documents with the same file name in different folders: both tabs and both rows of the tab list have the file
  name and nothing more, and the rows stand next to each other. The tooltip of a tab, which starts with the file's full
  path, tells them apart (observed 2026-12-23, question 10).

## Out of scope

- Rules for tab colors by regular expression (DOCWELL-013) and the Set Tab Color menu; tab layout on the left or right;
  the larger unsaved-changes dot; showing hidden tabs in italics in the tab list; an option to turn bold active labels
  off; moving tabs with Ctrl+Shift+Page Up and Ctrl+Shift+Page Down (a newer product version's keys, which clash with
  the editor's Ctrl+Shift+Page Up selection keys).
- The gear's options menu.
- Window > New Window. Splitting an editor (DOCWELL-022) is in [../editor/split-editor.md](../editor/split-editor.md).
- The diff view's own toolbar seen in an earlier capture.
- Numbered tab shortcuts of newer versions.
- Members of a partial class declared in another file in the navigation bar's lists (grayed out in the product).

## Open questions

1. Where does a newly opened document's tab go: at the left end, at the right end, or next to the active tab? Please
   open three files one after another and capture the strip.
   **Observed 2026-12-23** (Visual Studio 2022, main window 1920 × 1040 px, 100% display scale, dark theme, the
   operator's settings, which were not looked at; a sample solution of our own; captures in
   `plan/inspiration/observer-2026-12-23/`): **at the left end.** With Pier.cs and Vessel.cs open in that order,
   Beacon.cs, Buoy.cs and Capstan.cs were opened one after another by a double-click in the Solution Explorer; the
   strip then read Capstan.cs (active), Buoy.cs, Beacon.cs, Pier.cs, Vessel.cs. So each new tab takes the first place,
   whichever tab was active, and the others move one place to the right. Capture 2026-12-23-19-14-38.png. A preview
   tab that is kept open goes to the left end in the same way (answer 12), and so does a tool window docked among
   the documents ([docking.md](docking.md), answer 2). With pinned tabs: see answer 13 for the first place after
   them.
2. What decides the tab width? *Answered (capture of the options page, 2026-12-18):* two limits, 60 and 215
   (DOCWELL-008).
3. Does an inactive tab show its close button (and pin) while the pointer is over it? Please capture an inactive tab
   under the pointer, and the active tab's close button under the pointer, at 100% display scaling, so the hover
   colors can be measured.
   **Observed 2026-12-23:**
   - **An inactive tab under the pointer** shows both buttons, the pin (lying on its side) and the close cross, in
     light gray (#D6D6D6), at the places they have on the active tab; its fill turns from #2E2E2E to #3D3D3D over
     the same 19 px, and its label brightens to near-white. The stripe keeps its tab color. Capture
     2026-12-23-19-15-00.png.
   - **Its close button under the pointer** gets a near-white square behind it (#FAFAFA, 13 × 13 px) and the cross
     turns black. Capture 2026-12-23-19-15-11.png.
   - **The active tab's close button under the pointer** showed no change at all: the black cross on the tab color,
     as at rest (2026-12-23-19-15-57.png, taken a second after the pointer had come to rest on it).
   - **The active tab while a tool window has the focus** shows neither the pin nor the close button; they come back
     when the document has the focus again or the pointer is over the tab. *Differs from DOCWELL-010 and
     DOCWELL-011*, which say that the active tab always shows them. Capture 2026-12-23-18-36-37.png (the Output
     window has the focus) against 2026-12-23-18-42-30.png (the document has it).
4. How does a pinned tab look (the pin glyph upright? the close button always shown?), active and inactive? Please pin
   two tabs and capture the strip. (Where pinned tabs go is now the operator's decision, DOCWELL-026.)
   **Observed 2026-12-23:**
   - **Active and pinned:** as an active tab, with the pin drawn upright in place of the one lying on its side, and
     the close cross after it as before. Capture 2026-12-23-19-16-14.png.
   - **Inactive and pinned:** as an inactive tab, but its upright pin is always drawn, in light gray (#D6D6D6), at
     the place the pin has on a tab under the pointer; the close cross is not drawn while the pointer is elsewhere.
     Capture 2026-12-23-19-16-36.png.
   - **Where it goes** matches DOCWELL-026: the pin of the active tab (already first) left it first; the pin of an
     inactive tab that stood fourth moved it to the second place, behind the tab pinned before it. Clicking the pin
     of an inactive tab did not make that tab the active one.
5. How does a tab look while it is dragged along the strip: does it follow the pointer, do the others slide aside, is
   there a drop marker? Please capture the strip in the middle of such a drag. (That tabs can be reordered is now the
   operator's decision, DOCWELL-025.)
   **Observed 2026-12-23:** it does not follow the pointer, and there is no marker. The press makes the tab the
   active one. While the pointer is over the tab's own place nothing moves; as soon as it has come onto a
   neighbouring tab, the dragged tab stands in that neighbour's place and the neighbour in the dragged tab's, each
   drawn as a whole tab in its place in the row; no tab is drawn under the pointer, between two places or above the
   row. Releasing leaves the order as it is shown. Captures 2026-12-23-19-18-06.png (the pointer 46 px to the right
   of the press, still on the tab's own place: nothing moved) and 2026-12-23-19-18-14.png (the pointer on the next
   tab: the two have changed places). *Differs from DOCWELL-025*, which lets the tab follow the pointer and opens a
   gap where it would land.
   - **Onto the pinned tabs.** An unpinned tab dragged back to the left and onto a pinned tab did not go among the
     pinned ones: it left the strip altogether and became a document dragged for docking, floating in a window of
     its own with the dock targets for documents (a cross of five targets: the middle one and the four inner ones;
     no outer targets and none at the edges of the main window). Released over the row of tabs, with the preview
     over the whole document area, it became a tab again, at the first place after the pinned tabs. Captures
     2026-12-23-19-18-16.png, 2026-12-23-19-18-19.png and 2026-12-23-19-18-33.png. How far a tab must be pulled up or
     down before it leaves the strip was not measured for documents.
6. Answered by the tab list capture: DOCWELL-028 to DOCWELL-033.
7. What is the narrow "<<" item after the free space (DOCWELL-017), and what happens when it is clicked? Please
   capture the strip before and after clicking it.
   **Observed 2026-12-23:** not seen, so what it is stays open. With 19 documents open in a well 1454 px wide, the
   strip showed 13 whole tabs and then frame background up to the tab list button (52 px after the last tab); the
   six documents without room had no tab and no item standing for them. Capture 2026-12-23-19-20-25.png.
   - **The tab list button tells that tabs are left out.** While every tab has room, its glyph is the small
     downward triangle alone; while at least one document has no tab, a short bar stands over the triangle (8 × 2 px,
     2 px above it). *Differs from DOCWELL-015*, which gives the bar at all times. Captures 2026-12-23-19-16-36.png
     (five tabs, triangle alone) and 2026-12-23-19-36-32.png (bar and triangle).
   - **Observed 2026-12-29:** with 75 documents open it was not there either, in one row or in several
     (2026-12-29-23-12-09.png, 2026-12-29-23-12-18.png). Stays open.
8. Please capture the document well with every document closed.
   **Observed 2026-12-23:** with no document open the well is frame background and nothing else: no line where the
   strip would end, no tab list button, no gear (a column of pixels through the place of the strip and the 40 px
   below it is one color, #1F1F1F). Capture 2026-12-23-18-34-21.png.
9. Please capture a preview tab: select a file once in Solution Explorer (single click) and capture the strip.
   **Observed 2026-12-23.** A single click on a file in the Solution Explorer opened nothing with the operator's
   settings. Go To Definition (F12) on a type of another file opened that file as a preview:
   - **Place.** The preview tab stands alone at the right end of the strip, 86 px wide for "Pier.cs" (x 1338 to
     1423 of a well whose border lines are at x 6 and x 1459), with 24 px of frame background between it and the
     tab list button. The ordinary tabs stay at the left end.
   - **Look, as the active tab:** filled with its tab color over the full height of the strip like any active tab,
     black label, and two black glyphs after the label: a small filled box with a raised corner, then the close
     cross. There is no pin. The line under the strip has its color. Capture 2026-12-23-19-12-59.png.
   - Its look while another tab is active, and that a second preview replaces the first, were not looked at.
10. When two open files have the same name, does the tab label add the folder or project to tell them apart?
    **Observed 2026-12-23:** no. With `Pier.cs` of one project and `Pier.cs` of another both open, both tabs read
    "Pier.cs" and nothing more, and the tab list has two rows "Pier.cs", one under the other. What tells them apart:
    the tooltip of a tab, whose first line is the file's full path (its second line says, in a sentence, what gave
    the tab its color; here the file's extension), and the project box of the navigation bar once the tab is
    active. Captures 2026-12-23-19-36-32.png (strip), 2026-12-23-19-37-08.png (tooltip), 2026-12-23-19-37-30.png
    (tab list).
11. Does middle-clicking a tab close it? Does double-clicking a tab do anything?
    **Observed 2026-12-23:**
    - **Middle button:** a click with the middle button on an inactive tab closed that document; the active tab
      stayed the active one. The capture taken 1.3 s after the click still shows the tab, drawn as under the pointer
      (2026-12-23-19-21-39.png); the next one, half a minute later, shows it gone and a hidden document's tab in the
      freed room (2026-12-23-19-22-11.png). Tried once.
    - **Double click:** a plain double click on an inactive tab took the document out of the strip and into a
      floating window of its own (1478 × 965 px, the size of the well with a title bar), which the product put on
      the other display. Its tab left the strip, a hidden document's tab took the freed room, and the tab list of
      the main window no longer named it. *Differs from DOCWELL-014*, which floats a document on Ctrl + double
      click; whether Ctrl changes anything was not tried. Capture 2026-12-23-19-22-42.png (the strip afterwards;
      the floating window itself was not captured). "Close All Tabs" of the main window's strip (answer 17) closed
      the floating document with the others, and its window went away.
12. In the multi-row capture, the tab alone at the right end of the last row shows two glyph buttons and a brighter
    label. Is it a preview tab (DOCWELL-023), and what does its first glyph (a small box with a raised corner) do?
    **Observed 2026-12-23:** yes, that is how a preview tab looks and where it stands (answer 9). Its first glyph
    keeps the document open: the tooltip reads "Keep Tab Open (Ctrl+Alt+Home)", and a click on it turned the
    preview tab into an ordinary tab, which left the right end and took the first place at the left end of the
    strip, still active, now with the pin and the close cross of an ordinary active tab. Captures
    2026-12-23-19-13-40.png (tooltip) and 2026-12-23-19-13-48.png (afterwards).
13. May pinned tabs be dragged into a different order among themselves, or do they always keep the order they were
    pinned in (DOCWELL-025, DOCWELL-026)?
    **Observed 2026-12-23:** they may. With two pinned tabs, the second was dragged onto the first; they changed
    places during the drag, as unpinned tabs do (answer 5), and kept the new order after the release. Captures
    2026-12-23-19-16-57.png and 2026-12-23-19-17-16.png. An unpinned tab cannot be put among them (answer 5), and
    a document opened while two tabs were pinned got its tab at the third place, the first after the pinned ones
    (2026-12-23-19-19-43.png).
14. With many more documents (for example 60), does the multi-row strip grow without limit, or does it stop at some
    number of rows and scroll? Please capture it.
    **Not observed 2026-12-23:** the sample has 32 files, and showing rows means changing a setting of the
    operator's (in their settings the wheel over the strip switches it). Stays open.
    **Observed 2026-12-29** (75 documents open, the wheel turned down over the strip; captures in
    `plan/inspiration/observer-2026-12-29/`): **it grows without limit and does not scroll.**
    - In a well 1454 px wide the 75 tabs made six rows of 22 px each. The button of the tab list and the gear stand at
      the right end of the **last** row, and the line in the color of the active tab is below that row
      (2026-12-29-23-12-18.png). The bar over the triangle of the button stays, though every tab is in view.
    - With the main window made 900 × 560 px only three tabs fit in a row, and the strip took **the whole well**: 19
      rows were in view, nothing was left of the document, and the tabs without room, the last row with its two buttons
      among them, were cut off below. The wheel over the strip did not reach them (2026-12-29-23-12-43.png,
      2026-12-29-23-13-01.png).
    - Agrees with the edge case "So many documents that several rows would take most of the well".
15. Does choosing a hidden document from the tab list move its tab into the visible part of the strip, and where
    (DOCWELL-033)? Please capture the strip before and after choosing a hidden document.
    **Observed 2026-12-23:** yes, as DOCWELL-033 says, and the row's order changes by it.
    - **The chosen document** gets a tab at the right end of the row, as the last tab, and is active.
    - **The tab that makes room** is the one used longest ago among the unpinned tabs in view, wherever it stands.
      First case: the last tab of the row was also the one used longest ago, and it went. Second case, after a tab
      in the middle of the row had been clicked: a tab that stood third from the end went, while the two after it,
      both used more recently, stayed and moved one place to the left. Captures 2026-12-23-19-20-25.png,
      2026-12-23-19-21-06.png and 2026-12-23-19-21-27.png.
    - **When room becomes free** (a tab closed or floated), the hidden document used most recently gets a tab
      again, at the right end of the row, after the active tab if that is the last. Captures
      2026-12-23-19-22-11.png and 2026-12-23-19-22-42.png.
    - So a tab that drops out and comes back does not return to its old place: the row is ordered by the first
      rule (new tabs first, answer 1) only until tabs are hidden.
16. In the tab list, does the highlight follow the pointer, and does the list scroll when it is taller than the
    screen?
    **Observed 2026-12-23:**
    - **The row under the pointer** is marked, but not as the active row is: it gets a 1 px frame (#707070) around
      a lighter fill (#3D3D3D), 22 px tall with its frame, from the stripe to 2 px before the list's border, and a
      close cross in near-white (#FAFAFA) near its right end, its middle 13 px before the frame's right line. The
      active
      document's row keeps its fill in the tab color and its black name meanwhile. *Differs from DOCWELL-032*,
      which lets the pointer's row look like the active one. Captures 2026-12-23-19-20-44.png (pointer elsewhere)
      and 2026-12-23-19-20-47.png (pointer on a row). The cross was not clicked.
    - **What it lists:** the documents of this well in the order of their names, the pinned ones among the others
      without a mark; a document floating in a window of its own is not in it (answer 11).
    - **Scrolling** was not seen: 19 rows fit on the screen, and a list taller than the screen needs more
      documents than the sample has. Stays open.
    - **Observed 2026-12-29, a list taller than the screen** (75 documents): it goes down to the lower edge of the
      screen's free area and scrolls. There is no scroll bar; a plain light strip, #DDDDDD, 5 px high and as wide as the
      list, stands at each end beyond which there are more rows (2026-12-29-23-13-29.png, 2026-12-29-23-13-37.png). Up
      and Down go from row to row, beginning at the one under the pointer, and scroll the list along; the wheel over the
      list did nothing. When it was opened once more it stood where it had been left, or had been scrolled by the
      pointer that rested on the lower strip for 1.5 s; which of the two was not found out.
17. What does the context menu of a document tab hold?
    **Observed 2026-12-23** (the right click first made the tab the active one; capture 2026-12-23-19-34-09.png, an
    unpinned tab of a saved C# file; "▸" marks a row that opens a further menu, which was not opened):
    - "Save <file name>" (Ctrl+S), "Close" (Ctrl+F4), "Close All Tabs", "Close Document Tabs", "Close Other Tabs",
      "Close All But Pinned", "Restore Closed Tab" (Ctrl+K, Ctrl+Z);
    - "Copy Full Path", "Open Containing Folder";
    - "Float", "Float All";
    - "Pin Tab", "Set Tab Color ▸";
    - "Git ▸";
    - "New Horizontal Document Group", "New Vertical Document Group";
    - "Set Tab Layout ▸", "Show Tabs in Multiple Rows", "Toggle Multiple Rows with Mouse Wheel" (with a check mark
      in the operator's settings; the row before it had none).

    Rows with a glyph before the label: the save row, "Close All Tabs", "Close Document Tabs", "Copy Full Path",
    "Pin Tab" and the two rows for a new document group. The groups are parted by separator lines as listed. The
    menu of a pinned tab, of a file with unsaved changes and of a preview tab were not looked at.
    - **"Close All Tabs"** was chosen once, with 19 saved documents open, two of them pinned and one floating in a
      window of its own: all of them closed, the pinned and the floating one too, nothing was asked, and the well
      was left empty as in answer 8 (2026-12-23-19-40-57.png).

    **Operator's capture, 2026-12-30** (2026-12-30-10-36-30.PNG): the same menu on an unpinned tab without "Close All But
    Pinned". Still open: the submenus of "Set Tab Color", "Git" and "Set Tab Layout"; the menu of a pinned tab, of a
    preview and of a document that was never saved (DOCWELL-058); whether "Close Other Tabs" closes pinned tabs and which
    tabs "Close Document Tabs" leaves (DOCWELL-059); where a restored tab goes, and whether it is pinned again
    (DOCWELL-060).
    **Observed 2026-12-30** (Visual Studio 2022, main window of 1920 × 1040 px at 100% display scale, dark theme; a
    sample of our own; captures in `plan/inspiration/observer-2026-12-30-afternoon/`):
    - **"Set Tab Color"** (2026-12-30-15-10-22.png): "None", a separator, then rows with a swatch of 13 px: "Lavender"
      #9183EE, "Gold" #D0B132, "Cyan" #31B0CD, "Burgundy" #CE6469, "Green" #6BA02B, "Brown" #BC8F6F, "Royal Blue"
      #5BB2FA, "Pumpkin" #D67540, "Gray" #BDBDBD, "Volt" #CACD38, "Teal" #2AA0A4, "Magenta" #D957A7, "Mint" #6BC7A4,
      "Dark Brown" #946A5B, "Blue" #6B8EC7, "Pink" #E0A2A4. No row has a check mark. The colors are those of the
      operator's dark theme.
    - **What a color does:** with the tabs colored by file extension it is given to the extension, not to the one tab:
      after "Gold" on one C# file all C# tabs were gold, those of another project too, and the active fill and the line
      under the strip with them (2026-12-30-15-10-03.png). The tooltip of a tab says after the path that the color comes
      from the extension (2026-12-30-15-12-01.png). "None" was not chosen.
    - **"Set Tab Layout"** (2026-12-30-15-12-19.png): "Place Tabs on the Left", "Place Tabs on the Top" (checked),
      "Place Tabs on the Right", a separator, "Options..." with a gear glyph (not opened).
    - **Tabs on the left** (2026-12-30-15-12-23.png): instead of the strip a column of about 255 px at the left of the
      text, from the line in the tab color down. Its first row has "Tabs" at the left, "8 Tabs" and the gear at the
      right. Below it the documents stand under the names of their projects, by name within each, 20 px a row, each with
      its stripe in the tab color and the active one filled. The pinned one is above all others under its own project
      name, with its pin at the right, and a line under it. In the menu "Show Tabs in Multiple Rows" and "Toggle
      Multiple Rows with Mouse Wheel" are dimmed then (2026-12-30-15-12-31.png). "Place Tabs on the Top" brought the row
      back as it was.
    - **"Git"** depends on the file. Changed: "Commit or Stash...", "Undo Changes"; "View History", "Compare with
      Unmodified...", "Blame (Annotate)"; "Ignore and Untrack item" (2026-12-30-15-12-46.png). Unchanged: without the
      first group, "Compare with Unmodified..." dimmed (2026-12-30-15-10-29.png). Not in the repository yet: "Commit or
      Stash..." and "Ignore this local item" only (2026-12-30-15-09-40.png).
    - **The menu of a pinned tab** has the same rows with the same "Pin Tab", whose glyph has a border as a pressed
      button (2026-12-30-15-10-29.png).
    - **"Close All But Pinned"** shows only while its group has a pinned tab: it was missing in a group without one
      (2026-12-30-15-10-51.png). That is what the operator's capture of 10:36 shows too. "Float All" was missing in a
      group with a single tab.
    - **"New Vertical Document Group"** (2026-12-30-15-10-36.png) puts the tab into a new group at the right with half
      of the width. Each group has its own strip, navigation bar, scroll bars and bottom bar, a gap of about 6 px
      between them. The tab that was active before is in front in the left group. Both active tabs are filled with the
      tab color; only the group with the focus shows the close button on its tab. The gear is only at the first group;
      each has its own list button. *Rustide differs on purpose*, see DOCWELL-079.
    - **"New Horizontal Document Group"** (2026-12-30-15-11-18.png) does the same with the new group below, with half of
      the height.
    - **The rows for groups in the menu:** with one group the two "New ..." rows. With two side by side: "New Vertical
      Document Group", "Move to Next Document Group" and "Move All to Next Document Group" in the left one with several
      tabs (2026-12-30-15-10-54.png); only "Move to Previous Document Group" in the right one with a single tab
      (2026-12-30-15-10-51.png). The same in the lower one of two groups one below the other (2026-12-30-15-11-28.png).
      So the other direction is not offered while there are two groups, and a group of one tab cannot be parted.
    - **Moving:** the row of the menu brings the tab to the first place of the other group, behind pinned ones, in front
      and with the focus (2026-12-30-15-11-07.png, 2026-12-30-15-12-14.png). A file that is opened goes to the group
      with the focus (2026-12-30-15-11-52.png).
    - **Dragging** a tab out of its strip makes it a floating window that follows the pointer; over the strip of the
      other group that group is filled translucent violet with a tab-shaped piece at the place where the tab would go,
      and letting go puts it there (2026-12-30-15-11-59.png, 2026-12-30-15-12-01.png).
    - **The last tab of a group closed or moved away:** the group goes, and the other takes the whole room at once, its
      tab in front with the focus (2026-12-30-15-11-12.png, 2026-12-30-15-12-14.png).
    Differs from DOCWELL-013, where the color is that of a single tab: here it was that of the extension.
    Still open: the menu of a preview and of a document that was never saved; whether "Close Other Tabs" closes pinned
    tabs; "Close Document Tabs"; the place of a restored tab; three groups; the width of a group changed by dragging.
18. In a C# file that begins with top-level statements and has types below them, what do the type box and the member box
    (DOCWELL-042) show with the caret in a statement, on an empty line between the statements and the first type, and
    inside a type, and what do their lists hold?
    **Observed 2026-12-25** (Visual Studio 2022, 100% display scale, dark theme; a sample of our own whose
    `Program.cs` has five statements, a local function `Twice`, three empty lines, the class `Crane` with the field
    `reach`, the property `Reach` and the method `Lift`, and the class `Winch` with the method `Pull`; captures in
    `plan/inspiration/observer-2026-12-25/`): **the nearest type, as DOCWELL-042 says; nothing stands for the statements.**

    | Caret | Type box | Member box |
    |---|---|---|
    | in a statement, or on the empty line among them | `Crane` | `reach` |
    | inside the local function | `Crane` | `reach` |
    | on an empty line between the statements and `Crane` | `Crane` | `reach` |
    | inside `Lift` | `Crane` | `Lift(int load)` |
    | on the empty line between the two classes | `Winch` | `Pull()` |

    - **The lists.** The type list holds `Crane` and `Winch`, the member list the members of the type shown: `Lift(int
      load)`, `reach`, `Reach`. Both are the same with the caret in a statement and on the empty line, and the item that
      the box shows is highlighted. Neither has a row for a generated program class, its entry method or the local
      function. Captures 2026-12-25-23-14-57.png, 2026-12-25-23-14-59.png, 2026-12-25-23-15-23.png and
      2026-12-25-23-15-26.png.
    - **The look** of the nearest item is that of one that holds the caret, not dimmed.
    - **A file with statements only** leaves both boxes empty, though the program has a class at runtime: as DOCWELL-042
      says for a document that declares no type. Capture 2026-12-25-23-14-39.png. A click on the empty type
      box still opens a list: an empty box about 96 px tall, without a row. Capture 2026-12-25-23-15-43.png.
19. Which tab makes room when the row is full and another file is **opened**, not chosen from the tab list (question
    15), and which hidden tab comes back when room is freed?
    **Observed 2026-12-28,** in a row with room for 13 or 14 tabs of files whose names are about equally long; the files
    were opened through the search for files:
    - **Opening: the last tab of the row makes room,** however recently it was used. The new tab takes the first place
      (answer 1), all others move to the right, and what does not fit at the right end is hidden. Program.cs, the last
      tab, was hidden although it had been active just before the tab beside it, while tabs not used for long stayed
      (2026-12-28-01-34-31.png, 2026-12-28-01-34-43.png). Then Anchor.cs was the last tab **and**
      the active one: opening one more file hid it (2026-12-28-01-35-35.png, 2026-12-28-01-35-45.png).
    - **Choosing a hidden document from the tab list is another rule,** as answer 15 says: the chosen one gets the last
      place, and the unpinned tab used longest ago makes room, here Net.cs, fourth from the end, while the three behind
      it stayed (2026-12-28-01-37-06.png, 2026-12-28-01-37-10.png). DOCWELL-033 describes this one only; no requirement
      names the rule for opening.
    - **When room is freed, the tab that was hidden last comes back first,** at the right end of the row; how recently
      it was used does not count. Hidden one after the other were Program.cs, note.txt, Anchor.cs, Keel.cs and Lamp.cs,
      of which the first three had been used last; closing three tabs brought back Lamp.cs, Keel.cs and Anchor.cs, one
      each time (2026-12-28-01-36-36.png, 2026-12-28-01-36-39.png, 2026-12-28-01-36-41.png). After Net.cs had been
      hidden by the choice from the list, closing a tab brought back Net.cs and not Program.cs
      (2026-12-28-01-37-13.png). *Differs from answer 15,* which took it for the one used most recently: there the two
      rules gave the same tab.
    - So while files are only opened and closed, the row is a window on one long row: hidden tabs come back in the order
      in which they stood.
    - **A pinned tab** went to the first place and stayed there. Whether pinned tabs alone can fill the row was not
      tried.
20. What happens when selected text is dragged over the tab of another document or of a tool window?
    **Observed 2026-12-29** (captures in `plan/inspiration/observer-2026-12-29/`):
    - **Over the tab of another document** that document comes to the front at once: it was in view in the first
      capture, taken less than a second after the pointer had come there (2026-12-29-18-22-17.png). The exact time was
      not measured. The button stays held, and the drag goes on.
    - **In that document** a caret of its own shows where the text would go, while the document's caret stays
      (2026-12-29-18-22-54.png). Letting go moves the text there, selected, and takes it out of the first document; both
      are changed then (2026-12-29-18-22-56.png, 2026-12-29-18-22-57.png).
    - **Esc** ends the drag and moves nothing; the document reached stays in front (2026-12-29-18-22-24.png).
    - **Over the tab of a hidden tool window** on the strip at the bottom (Error List) nothing happened within 2.5 s
      (2026-12-29-18-22-45.png).
    - The tab of a tool window that is docked beside others was not tried: in the layout at hand such a tab would have
      shown a window that is not to be looked at.
