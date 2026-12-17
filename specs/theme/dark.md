# Dark theme

Observed in: Visual Studio 2022 (version not recorded), Windows, Dark theme as captured
Observer: agent session, 2026-12-17
Sources: operator-provided captures of the product (not kept in the repository)

## Summary

The Dark theme is Rustide's default look: near-black panels, gray borders, light gray text and a violet accent. This
spec lists the values measured so far for the parts of the IDE in milestone 1 (tool windows, Solution Explorer,
context menus, docking). Each value becomes an entry in the Dark theme file in `rustide-theme`. The names below
describe roles in our own words; the theme file's token names are our own.

How measured: every color was sampled from single pixels of the operator's PNG captures with a script
(System.Drawing GetPixel), never read from the product's files. Text is drawn with subpixel antialiasing, so for text
the value given is the brightest pixel found in the glyphs, which may differ slightly from the true text color. The
display scaling of the captures is unknown, so sizes are image pixels as measured; they match 100% scaling if the
captures were taken at 100%.

## Requirements

### Surfaces and borders

- **THEMEDARK-001** — Tool window background (title bar, toolbar, tree): #1F1F1F.
- **THEMEDARK-002** — Tool window pane border: #3D3D3D.
- **THEMEDARK-003** — Accent color (active tool window line, floating window border, checked toolbar button border):
  #7160E8.
- **THEMEDARK-004** — Title bar grip dots: #666666.
- **THEMEDARK-005** — Title text and tree text: near-white, brightest sample #FAFAFA.
- **THEMEDARK-006** — Title bar button glyphs: #D6D6D6.

### Toolbar

- **THEMEDARK-007** — Checked toolbar button fill: #2E2E2E; border: the accent color (THEMEDARK-003).
- **THEMEDARK-008** — Toolbar separator: #3D3D3D.
- **THEMEDARK-009** — Toolbar dropdown arrow: #D6D6D6.
- **THEMEDARK-010** — Neutral icon strokes on dark surfaces: light gray, about #E1E1E1 to #E4E4E4.

### Search box

- **THEMEDARK-011** — Search box fill: #383838.
- **THEMEDARK-012** — Search box border: #424242.
- **THEMEDARK-013** — Search box placeholder text and magnifier glyph: brightest sample #D6D6D6.
- **THEMEDARK-014** — Search options arrow: #919191.

### Tree

- **THEMEDARK-015** — Collapsed chevron: #CBCBCB. Expanded chevron: #D6D6D6.
- **THEMEDARK-016** — Row with an open context menu: fill #3D3D3D, border #707070.
- **THEMEDARK-017** — Scroll bar track #2E2E2E, thumb #4D4D4D, arrow glyphs #999999.

### Tab strip

- **THEMEDARK-018** — Tab strip lines: #3D3D3D.
- **THEMEDARK-019** — Selected tab label: near-white, brightest sample #FAFAFA. Unselected tab label: about #B2B2B2.

### Context menu

- **THEMEDARK-020** — Menu fill: #2E2E2E.
- **THEMEDARK-021** — Menu border: #424242.
- **THEMEDARK-022** — Menu separator: #3D3D3D.
- **THEMEDARK-023** — Menu label, shortcut text and submenu arrow: brightest sample #D6D6D6.
- **THEMEDARK-024** — Disabled menu text: brightest sample #5C5C5C.
- **THEMEDARK-025** — Menu shadow: 4 px on the right and bottom, from #161616 next to the border fading to the
  background.

### Docking

- **THEMEDARK-026** — Dock target fill #202020, border #353535, glyph #A0A0A0.
- **THEMEDARK-027** — Dock guide plate fill #1E1E1E, border #333333; edge target plate border #2D2D2D, target border
  #343434.
- **THEMEDARK-028** — Drop preview: the accent color at roughly 35–40% opacity (measured #3F386F over #1E1E1E), with a
  gray border of about #404040.

### Icon palette

These are the dominant colors of the observed icons, for drawing our own icons in a matching palette. They are not a
license to copy any drawing (AGENTS.md rule 16).

- **THEMEDARK-029** — Folder: light gold outline about #FFDE91, muted tan fill about #8F7E58.
- **THEMEDARK-030** — C# mark: green, about #7EE07E.
- **THEMEDARK-031** — Neutral icon frame: light gray, about #B2B2B2.
- **THEMEDARK-032** — Solution emblem: violet, about #6A41B1.
- **THEMEDARK-033** — Globe and other blue icon parts: about #51B4FF; blue padlock and flask liquid: #55AAFF.
- **THEMEDARK-034** — Red status glyphs (check, disc): #F44B56. Green status plus: #73D073.
- **THEMEDARK-035** — Gold key (secrets entry): about #FCCC5A.

### Main window frame

Measured on a capture of the whole main window and one of the open File menu (see `specs/shell/main-window.md` and
`specs/shell/menu-bar.md`).

- **THEMEDARK-036** — Main window frame background (title and menu row, toolbar row, gaps between panes, auto-hide
  strips): #1F1F1F, the same value as THEMEDARK-001.
- **THEMEDARK-037** — Document tab color, as captured: teal #2AA0A4. It fills the active document tab, draws the 2 px
  line under the document tab strip and the 4 px stripe at the left of each inactive tab. Active tab label and its
  buttons: black #000000.
- **THEMEDARK-038** — Inactive document tab fill: #2E2E2E. Its label: about #B2B2B2.
- **THEMEDARK-039** — Title text of a tool window pane that is not active: about #B2B2B2 (an active pane's title is
  near-white, THEMEDARK-005).
- **THEMEDARK-040** — Auto-hidden tool window tab: label about #B2B2B2, bar #383838.

### Menu strip and toolbar

- **THEMEDARK-041** — Menu strip label at rest: brightest sample #D6D6D6. Highlighted top-level item: fill #3D3D3D,
  border #707070, label #FAFAFA. Top-level item with its menu open: the menu's fill and border (THEMEDARK-020,
  THEMEDARK-021), label #D6D6D6.
- **THEMEDARK-042** — Toolbar drop-down box: fill #383838, border #424242, value text #FAFAFA, arrow #D6D6D6. Empty,
  disabled drop-down box: fill #333333, border #3D3D3D.
- **THEMEDARK-043** — Disabled toolbar glyph: dark gray, about #4B4B4B to #4F4F4F. Toolbar drop-down arrows and the
  toolbar options glyph: #D6D6D6. Toolbar label text (for example "Start"): #D6D6D6.
- **THEMEDARK-044** — Run glyphs (start, start without debugging): green #7EE07E, the same as THEMEDARK-030.
  Navigation glyphs: blue, about #4DA8ED.
- **THEMEDARK-045** — Separator between the menu strip and the Search button: #3D3D3D. Search button glyph, label and
  arrow: #D6D6D6. Solution name badge: fill #424242, text #FAFAFA.

### Document area and status bar

- **THEMEDARK-046** — Code editor surface: #1E1E1E. Document well border: #3D3D3D (THEMEDARK-008's value).
- **THEMEDARK-047** — Status bar fill: #424242. Status text: #FAFAFA. Status glyphs: light gray, about #E5E5E5.
  Notification count badge: pink, about #FF99A4.

### Menus

- **THEMEDARK-048** — Highlighted menu row: fill #3D3D3D, border #707070, label and shortcut #FAFAFA. The submenu
  arrow stays #D6D6D6.
- **THEMEDARK-049** — Menu icon palette (for drawing our own icons, AGENTS.md rule 16): blue #5DB9FF with a darker
  blue about #5299CF; folder gold #FFDF94 with a muted fill about #978762; neutral strokes #E4E4E4 and #B8B8B8;
  dark inner fills #3C3C3C and #323B42.

### Text editor

Measured on two captures of the code editor at 90% editor zoom (see `specs/editor/text-editor.md` and
`specs/shell/document-well.md`). Thin lines and small glyphs drawn at 90% may be partly blended with the background,
so their true colors may be slightly brighter.

- **THEMEDARK-050** — Editor text without coloring: near-white, brightest sample #D9D9D9.
- **THEMEDARK-051** — Line numbers: #8A8A8A. The caret line's number: #E0E0E0.
- **THEMEDARK-052** — Indicator margin fill: #333333.
- **THEMEDARK-053** — Outlining expander glyphs: light gray, brightest #D3D3D3 (expanded) and #C1C1C1 (collapsed).
  Region lines and end ticks: #545454; where two overlap, #5B5B5B.
- **THEMEDARK-054** — Structure guide line dashes: #676767.
- **THEMEDARK-055** — Caret line box border: #464646 (outer row #3D3D3D at 90%); no fill.
- **THEMEDARK-056** — Selection fill: #264F78 (focus state not known).
- **THEMEDARK-057** — Caret: light gray, brightest sample #A4A4A4 at 90%; the true color is likely lighter.
- **THEMEDARK-058** — Collapsed region: row fill #232323; box border #747474 (corners #7F7F7F); box text gray,
  brightest #808080.
- **THEMEDARK-059** — Change mark for unsaved changes: yellow #BA9F30 (brightest #CDAE31). The green mark for saved
  changes is not yet measured.
- **THEMEDARK-060** — Editor bottom bar fill: #2E2E2E. Zoom box fill #383838, border #424242. Indentation and line
  ending item borders: #3E3E42. Bottom bar text: brightest #F6F6F6. Separator: #B6BDC5. File health check glyph:
  green #92E492.
- **THEMEDARK-061** — Caret mark in the vertical scroll bar: #DCDCDC. Change marks in the scroll bar: the yellow of
  THEMEDARK-059. Scroll bar track, thumb and arrows as THEMEDARK-017.
- **THEMEDARK-062** — Navigation bar background: #424242. Drop-down box fill: #383838; text #FAFAFA; arrow #D6D6D6.
  Split button fill #2E2E2E, glyph #D6D6D6.
- **THEMEDARK-063** — Buttons at the right end of the document tab strip (tab list, gear, the "<<" item's glyph):
  #D6D6D6.
- **THEMEDARK-064** — Document tab list (DOCWELL-029 to DOCWELL-032): border #424242; fill #2E2E2E; shadow along the
  right and bottom sides #161616, #181818, #1B1B1B (3 px, outermost lightest); names near-white, brightest #D6D6D6; C#
  file type glyph green, brightest #84DC84; highlighted row fill the tab color (THEMEDARK-037) with a black name.
- **THEMEDARK-065** — A tab strip button while its menu or list is open (pressed): fill #FAFAFA, glyph #000000.

## Measurements

| Item | Value | How measured |
|---|---|---|
| All colors above | as listed | single-pixel samples of the operator's PNG captures |
| Capital letter height, menu and tree text | 9 px | glyph rows; suggests a 9-point UI font at 100% scaling, unconfirmed |

## Edge cases

- Hover, pressed, focused and selected states are not yet measured (see open questions).

## Out of scope

- Light, Blue and Blue (extra contrast) themes, and high-contrast modes (backlog).
- Syntax highlighting colors.

## Open questions

1. Please capture the hover and pressed states of a toolbar button, a menu item, a tree row and a tab, so their colors
   can be measured.
2. Please capture a selected tree row with focus in Solution Explorer and with focus elsewhere.
3. Please capture the focused search box, and the search box with text in it.
4. Please give the UI font name and size (Tools > Options shows the environment font; the OS shows the system font),
   since the font name cannot be measured from a capture. Rustide will bundle an OFL font and use the OS font when
   present (AGENTS.md rule 18).
5. Answered by the main window capture: see THEMEDARK-036 to THEMEDARK-049. (The menu row highlight is now measured
   too, THEMEDARK-041 and THEMEDARK-048.)
6. Display scaling: the main window capture is 1920 × 1040, a maximized window on a 1920 × 1080 screen with a 40 px
   taskbar, which points to 100% (inferred, not confirmed).
