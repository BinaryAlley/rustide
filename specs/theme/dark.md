# Dark theme

Observed in: Visual Studio 2022 (version not recorded), Windows, Dark theme as captured
Observer: agent session, 2026-12-17; code coloring values (THEMEDARK-066 to THEMEDARK-091) by an agent session,
2026-12-18, in Visual Studio 2022 Community (version not recorded), Windows, Dark theme, on our own sample files;
completion list values (THEMEDARK-092 to THEMEDARK-102) by an agent session, 2026-12-18, same product, on our own sample
project; toolbar button states and navigation glyphs (THEMEDARK-103 to THEMEDARK-107) by an agent session, 2026-12-18,
from operator-provided captures; file command glyphs (THEMEDARK-110 to THEMEDARK-113) by the same session, 2026-12-18,
from operator-provided captures; search box states, search highlight and search options (THEMEDARK-114 to THEMEDARK-122)
by an agent session, 2026-12-18, in the product (version not recorded), on our own sample solution; the Home glyph
(THEMEDARK-123) by an agent session, 2026-12-18, from the same captures; Undo and Redo (THEMEDARK-140 to THEMEDARK-144)
by an agent session, 2026-12-18, from operator-provided captures; Git (THEMEDARK-160 to THEMEDARK-185) by an agent
session, 2026-12-18, from operator-provided captures and published screenshots; the build system (THEMEDARK-200 to
THEMEDARK-219) by an agent session, 2026-12-18, from operator-provided captures and published screenshots; the options
window (THEMEDARK-240 to THEMEDARK-247) by an agent session, 2026-12-18, inferred; file operations (THEMEDARK-280 to
THEMEDARK-283) by an agent session, 2026-12-18, inferred; document tab colors and change marks (THEMEDARK-290,
THEMEDARK-291) by an agent session, 2026-12-18, from operator-provided captures and published screenshots
Sources: operator-provided captures of the product (not kept in the repository); our own captures of our own sample
files (not kept in the repository)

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

- **THEMEDARK-011** — Search box fill: #383838. *Refined (2026-12-18):* while it is empty, not focused and not under the
  pointer; the other states are THEMEDARK-114 and THEMEDARK-115.
- **THEMEDARK-012** — Search box border: #424242.
- **THEMEDARK-013** — Search box placeholder text and magnifier glyph: brightest sample #D6D6D6.
- **THEMEDARK-014** — Search options arrow: #919191. *Corrected (2026-12-18):* #D6D6D6 in every state of the box; the
  first value was a half-covered edge pixel.

### Tree

- **THEMEDARK-015** — Collapsed chevron: #CBCBCB. Expanded chevron: #D6D6D6.
- **THEMEDARK-016** — Row with an open context menu: fill #3D3D3D, border #707070.
- **THEMEDARK-017** — Scroll bar track #2E2E2E, thumb #4D4D4D, arrow glyphs #999999.
- **THEMEDARK-812** — The square of a scroll bar's arrow under the pointer and pressed: fill #999999, glyph #1F1F1F (observed
  2026-12-30, SCROLLBAR-001).
- **THEMEDARK-813** — The thumb of a scroll bar under the pointer: #999999 (observed 2026-12-30, SCROLLBAR-001).
- **THEMEDARK-126** — Square between the vertical and the horizontal scroll bar of a tree (SETREE-039): #666666, plain, as
  wide as the one bar and as high as the other (observed 2026-12-29, question 7). The editor has none. Lists, pages and
  pictures with both bars have the same one (decision, SCROLLBAR-004).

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
- **THEMEDARK-034** — Red status glyphs (check, disc): #F44B56. Green status plus: a 5 x 5 bright plus in #83D583 inside
  a 7 x 7 darker outline in #4E4E4E (operator capture, 2026-12-21; the earlier published screenshot showed #73D073).
- **THEMEDARK-035** — Gold key (secrets entry): about #FCCC5A.

### Main window frame

Measured on a capture of the whole main window and one of the open File menu (see `specs/shell/main-window.md` and
`specs/shell/menu-bar.md`).

- **THEMEDARK-036** — Main window frame background (title and menu row, toolbar row, gaps between panes, auto-hide
  strips): #1F1F1F, the same value as THEMEDARK-001.
- **THEMEDARK-037** — Document tab color of C# files: teal #2AA0A4, the Teal of THEMEDARK-290. A tab color fills the
  active document tab, draws the 2 px line under the document tab strip while its tab is the active one, and the 4 px
  stripe at the left of each inactive tab. Active tab label and its buttons, on every tab color: black #000000.
- **THEMEDARK-038** — Inactive document tab fill: #2E2E2E. Its label: about #B2B2B2. *Added (2026-12-24):* under the
  pointer (DOCWELL-006) the fill is #3D3D3D (observed 2026-12-23) and the label near-white, #FAFAFA (observed as
  near-white; the value is that of THEMEDARK-005).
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
  Navigation glyphs: blue, about #4DA8ED. *Refined (2026-12-18):* closer captures give #51B4FF for the navigation
  glyphs at rest; see THEMEDARK-106.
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
- **THEMEDARK-059** — Change mark of "File changes" (EDITOR-007): yellow #D0B132 for changes not saved (at 100% zoom; at
  90% #BA9F30, brightest #CDAE31), green #107C10 for saved ones, the green of THEMEDARK-291 (decision; not measured in
  this mode; changed with THEMEDARK-291 on 2026-12-21).
- **THEMEDARK-060** — Editor bottom bar fill: #2E2E2E. Zoom box fill #383838, border #424242. Indentation and line
  ending item borders: #3E3E42. Bottom bar text: brightest #F6F6F6. Separator: #B6BDC5. File health check glyph:
  green #92E492.
- **THEMEDARK-061** — Caret mark in the vertical scroll bar: #DCDCDC. Change marks in the scroll bar: the colors of
  THEMEDARK-059 and THEMEDARK-291. Scroll bar track, thumb and arrows as THEMEDARK-017.
- **THEMEDARK-062** — Navigation bar background: #424242. Drop-down box fill: #383838; text #FAFAFA; arrow #D6D6D6.
  Split button fill #2E2E2E, glyph #D6D6D6.
- **THEMEDARK-063** — Buttons at the right end of the document tab strip (tab list, gear, the "<<" item's glyph):
  #D6D6D6. *Added (2026-12-24):* the bar over the triangle of the tab list button (DOCWELL-015) is 8 × 2 px, 2 px above
  the triangle, in the same color (observed 2026-12-23), and black while the button is pressed (THEMEDARK-065).
- **THEMEDARK-064** — Document tab list (DOCWELL-029 to DOCWELL-032): border #424242; fill #2E2E2E; shadow along the
  right and bottom sides #161616, #181818, #1B1B1B (3 px, outermost lightest); names near-white, brightest #D6D6D6; C#
  file type glyph green, brightest #84DC84; the active document's row filled in the tab color (THEMEDARK-037) with a
  black name. *Revised (2026-12-24; before, that was the look of any highlighted row):* the marked row (DOCWELL-032)
  has the fill #3D3D3D and the 1 px frame #707070 of a highlighted menu row (THEMEDARK-048), and a close cross in
  near-white, #FAFAFA, whose middle is 13 px before the frame's right line (observed 2026-12-23).
- **THEMEDARK-065** — A tab strip button while its menu or list is open (pressed): fill #FAFAFA, glyph #000000.

### Code coloring

The colors the text editor gives each kind of code text ([../editor/syntax-coloring.md](../editor/syntax-coloring.md)).
Each requirement is one color; where it names several kinds, each kind is still its own token in the theme file, so
another theme can tell them apart, and in the Dark theme they share the value. All values are on the code editor
surface (THEMEDARK-046, #1E1E1E).

How measured: the editor was zoomed to 200%, so glyph strokes are two or more pixels wide. For each token of our own
sample files a script took every pixel inside the token's character cells, dropped those close to the background, and
reported the most common remaining color, which is the solid inside of the strokes; the antialiased edges vary pixel
by pixel and never win. Each value below was the most common color in the tokens of that kind, across many tokens
(apart from a few small tokens crossed by the caret line's border).
Keywords, the member access dot, braces, semicolons, commas and the assignment sign were measured again at 400%, with
the same results. These values are exact, unlike the brightest-pixel values of THEMEDARK-050 and THEMEDARK-057.

- **THEMEDARK-066** — Keyword: #569CD6.
- **THEMEDARK-067** — Control keyword (branching, looping, jumping, exception handling, `await`, `yield`): #D8A0DF.
- **THEMEDARK-068** — Operator (including the member access dot, `=>`, `?.`, `??`, `::`, and the `?` and `*` of
  nullable and pointer types): #B4B4B4.
- **THEMEDARK-069** — Punctuation (`;`, `,`, parentheses, brackets, braces, `:` and the angle brackets of type
  arguments): #DCDCDC.
- **THEMEDARK-070** — Plain code text, for text that no other kind covers (names that do not resolve, and the
  free text of preprocessor directives such as symbols, warning codes, region names and messages): #DCDCDC, the same
  value as THEMEDARK-069. This is the exact value of THEMEDARK-050's "editor text without coloring", which was a
  brightest-pixel sample at 90% zoom.
- **THEMEDARK-071** — Names that have no color of their own in the Dark theme, each its own token: namespace name,
  field name, property name, event name, constant name, enum member name, label name, query range variable name and
  tuple element name: #DCDCDC, the same value as THEMEDARK-069.
- **THEMEDARK-072** — Number: #B5CEA8.
- **THEMEDARK-073** — String (also character literals and the format specifier in an interpolation hole): #D69D85.
- **THEMEDARK-074** — String escape: #FFD68F.
- **THEMEDARK-075** — Comment: #57A64A.
- **THEMEDARK-076** — Documentation comment (the `///` marker, tag delimiters and names, text, entity references and
  XML comments inside it): #608B4E.
- **THEMEDARK-077** — Documentation comment attribute (attribute name, its quotes, and a value that names no symbol):
  #C8C8C8.
- **THEMEDARK-078** — Documentation comment CDATA content: #E9D585.
- **THEMEDARK-079** — Preprocessor keyword (the `#`, the directive's name and its keyword arguments): #9B9B9B.
- **THEMEDARK-080** — Inactive code (lines excluded by conditional compilation): #9B9B9B, the same value as
  THEMEDARK-079.
- **THEMEDARK-081** — Class name, record class name and delegate name, each its own token: #4EC9B0.
- **THEMEDARK-082** — Struct name and record struct name, each its own token: #86C691.
- **THEMEDARK-083** — Interface name, enum name and type parameter name, each its own token: #B8D7A3.
- **THEMEDARK-084** — Method name, extension method name and user-defined operator use, each its own token: #DCDCAA.
- **THEMEDARK-085** — Local name and parameter name, each its own token: #9CDCFE.
- **THEMEDARK-086** — Link (a URL in a comment, documentation comment or string): text and its underline #569CD6, the
  same value as THEMEDARK-066.
- **THEMEDARK-087** — Raw string indentation guide: #5B5B5B.
- **THEMEDARK-088** — Regular expression anchors and quantifiers: #F979AE.
- **THEMEDARK-089** — Regular expression character classes and escapes: #2EABFE.
- **THEMEDARK-090** — Regular expression groups (parentheses and group names): #05C3BA.
- **THEMEDARK-091** — JSON property name: #DCDCAA, the same value as THEMEDARK-084.

### Completion list

The colors of the completion list, its filter bar and its description box
([../editor/completion-list.md](../editor/completion-list.md)). Where a requirement names several roles, each role is
still its own token in the theme file, sharing the value in the Dark theme.

How measured: our own captures of the product at 100% display scaling, sampled with a script. Fills and lines are
single-color pixel runs and exact. Text is drawn with subpixel antialiasing, so text values are the per-channel maximum
inside the glyphs, which reaches the text color where a glyph stroke covers a whole pixel. The list's scroll bar uses
the colors of THEMEDARK-017.

- **THEMEDARK-092** — Completion list background, behind the rows and the filter bar: #1F1F1F.
- **THEMEDARK-093** — Completion list lines, each its own token: the 1 px border around the list, the 1 px line above
  the filter bar, the 2 px separator after the expander button, and the 2 px line under the typed-text row of
  suggestion mode: #2E2E2E.
- **THEMEDARK-094** — Completion list selection, each its own token: the fill of a fully selected row and the 1 px
  outline of a softly selected row: #3D3D3D.
- **THEMEDARK-095** — Completion item text, each its own token: the item's name (bold matched letters included) and
  its secondary text (namespace, snippet title): #D6D6D6.
- **THEMEDARK-096** — Text of the fully selected item: #FAFAFA.
- **THEMEDARK-097** — Filter button fill, each its own token: a button that is on, the expander while it is on, and a
  button under the mouse pointer: #3D3D3D.
- **THEMEDARK-098** — Dimmed filter button glyph (a kind with no matching item, or a button that is off while another
  filter is on): gray, brightest sample about #4E4E4E.
- **THEMEDARK-099** — Description box fill: #424242.
- **THEMEDARK-100** — Description box border, 1 px: #3D3D3D.
- **THEMEDARK-101** — Description box plain text (the documentation summary, an overload count, prefixes such as the
  marker for a local variable): #F1F1F1. The signature's code parts use the code colors (THEMEDARK-066,
  THEMEDARK-069, THEMEDARK-081 to THEMEDARK-085), found as exact pixel values in the box.
- **THEMEDARK-102** — Completion icon palette (for drawing our own icons, AGENTS.md rule 16): purple outline #8762B3
  with a darker #6E518F and a dark purple fill about #27242B (methods, delegates); blue #51B4FF with a darker #4590C7
  and #4DA6EB (locals, fields, structures, interfaces, enum members, keyword bar), dark blue fill about #273744; gold
  #FFDE91 with a darker #EDCF89 and a dark fill about #35322B (classes, enums, events); light gray #E2E2E2 (brackets,
  wrench, keyword lines, snippet and constant outlines, corner marks, padlock) with a dark gray fill #323232; namespace
  braces about #C8C8C8 to #D3D3D3; the expander's plus green #7EE07E, the value of THEMEDARK-030.

### Toolbar button states and navigation glyphs

The states of the main toolbar's buttons ([../shell/main-window.md](../shell/main-window.md), MAINWIN-040 to
MAINWIN-043) and the navigation glyphs ([../shell/navigation-history.md](../shell/navigation-history.md)), measured on
three operator-provided captures of the toolbar's left end, 2026-12-18, at the scale of the whole-window capture.
Fills and lines are single-color pixel runs and exact; text is the darkest sample on the light tooltip.

- **THEMEDARK-103** — Toolbar button under the pointer: fill #3D3D3D, 1 px border #707070 (the values of the
  highlighted menu row, THEMEDARK-048). Divider between a split button's two parts: #666666.
- **THEMEDARK-124** — Toolbar button while it is pressed: fill #2E2E2E, 1 px border #707070, checked or not (observed
  2026-12-23 on the Solution Explorer's toolbar for a button that is not checked; the same for a checked one is a
  decision). A button with an arrow looks pressed as a whole (decision).
- **THEMEDARK-125** — Checked toolbar button (THEMEDARK-007) under the pointer: fill #333333, 1 px border #707070 (observed
  2026-12-23, same toolbar).
- **THEMEDARK-104** — Toolbar button with its drop-down list open: fill #2E2E2E (the menu fill, THEMEDARK-020), 1 px
  border #707070 on its top, left and right sides. The list below it uses the menu colors (THEMEDARK-020 to
  THEMEDARK-025).
- **THEMEDARK-105** — Tooltip: fill #F1F2F7 (the value seen behind the navigation bar's tooltip, EDITOR-115), 1 px
  border #767676, text dark gray, darkest sample #575757.
- **THEMEDARK-106** — Navigation glyphs (Navigate Backward and Navigate Forward): ring and arrow blue #51B4FF, the
  value of THEMEDARK-033, on the toolbar at rest. The inside of the ring is the same blue at about 10% opacity
  (measured #242E35 over #1F1F1F, #414A50 over #3D3D3D, #323B42 over #2E2E2E). On the hover fill the ring and arrow
  measure #69BEFF, and on the open drop-down fill #5DB9FF; Rustide MAY draw the glyph with one blue in every state
  (inferred: the difference is slight).
- **THEMEDARK-107** — Disabled navigation glyph: ring and arrow #3E3E3E, inside of the ring #222222, on #1F1F1F. This
  is darker than the other disabled toolbar glyphs (THEMEDARK-043, #4B4B4B to #4F4F4F); one disabled glyph color for
  the whole toolbar is a choice for the implementer to raise with the operator.

### Not-implemented marking

Rustide's own colors for marking controls whose behavior is not implemented yet
([../shell/not-implemented-marking.md](../shell/not-implemented-marking.md), AGENTS.md rule 30); not observed.

- **THEMEDARK-108** — Not-implemented text: #F25C5C, for the label, shortcut and submenu arrow of a not-implemented
  menu row and the text of any other not-implemented control, at rest, dimmed and highlighted alike.
- **THEMEDARK-109** — Not-implemented icon wash: #F25C5C at 55% opacity, laid over the 16 × 16 icon square of a
  not-implemented toolbar button or menu row, and over a drop-down arrow beside it.

### File command glyphs

The glyphs of the toolbar's second group ([../shell/file-commands.md](../shell/file-commands.md)), on the toolbar
(#1F1F1F) at rest, for drawing our own icons (AGENTS.md rule 16). Their drop-down arrow is THEMEDARK-009.

- **THEMEDARK-110** — New Project glyph: front window outline #E2E2E2 with a dark fill #323232; back window outline
  #B2B2B2 with a fill #2E2E2E; star burst gold #FFDE91, the value of THEMEDARK-029.
- **THEMEDARK-111** — Open File glyph: folder outline gold #FFDE91 and front fill #8F7E58, the values of THEMEDARK-029;
  the folder's inside #35322B; arrow blue #51B4FF, the value of THEMEDARK-033.
- **THEMEDARK-112** — Save Selected Items and Save All glyphs: disk outline and shutter blue #51B4FF, the value of
  THEMEDARK-033; label outline a darker blue #4692CC; the disk's inside #242E35, the same tint as in the navigation
  glyphs (THEMEDARK-106); in Save All, the second disk's edge #4590C7.
- **THEMEDARK-113** — Disabled Save Selected Items glyph: outline and shutter #3E3E3E, label outline #373737, inside
  #222222. The outline and inside are the values of the disabled navigation glyphs (THEMEDARK-107), so blue toolbar
  glyphs share one disabled look; light gray ones, such as Undo, are the lighter gray of THEMEDARK-043.

### Solution Explorer search

The states of the search box, its option list and the searched tree
([../solution-explorer/search.md](../solution-explorer/search.md)), measured on our own captures of the product with our
own sample solution and on an operator-provided capture of the open option list, 2026-12-18. Fills and lines are
single-color pixel runs and exact. Where a requirement names several roles, each role is its own token in the theme
file.

- **THEMEDARK-114** — Focused search box: fill #1F1F1F, the value of the tool window background (THEMEDARK-001), border
  #999999. Search box with text, without focus: the same fill, border #424242 (THEMEDARK-012).
- **THEMEDARK-115** — Search box under the pointer, or with its option list open, focused or not: fill #3D3D3D, border
  #424242.
- **THEMEDARK-116** — Search box typed text and caret: #FAFAFA. Selected text: fill #006CBE, text #FAFAFA.
- **THEMEDARK-117** — Search box clear button (cross): #D6D6D6, the value of the magnifier (THEMEDARK-013).
- **THEMEDARK-118** — Highlight behind the matching letters of a tree row: fill #006CBE; the letters keep the tree's
  text color, #FAFAFA.
- **THEMEDARK-119** — Search option list: fill, border and shadow as for menus (THEMEDARK-020, THEMEDARK-021,
  THEMEDARK-025); heading #D6D6D6; option labels #FAFAFA; highlighted row fill #3D3D3D, border #707070 (THEMEDARK-048).
- **THEMEDARK-120** — Check box in that list: fill #FFFFFF, border #707070, check mark #212121. Under the pointer: fill
  #F3F9FF, border #5593FF.
- **THEMEDARK-121** — Search progress line: the accent color, #7160E8 (THEMEDARK-003).
- **THEMEDARK-122** — Selected tree row while the tree does not have the keyboard focus: fill #383838, no border, text
  #FAFAFA. With the focus it has the look of THEMEDARK-016.
- **THEMEDARK-123** — Home glyph of the Solution Explorer toolbar (SETOOL-015), for drawing our own (AGENTS.md rule 16):
  roof #D3D3D3, walls #B2B2B2, inside #2E2E2E. Back and Forward beside it use THEMEDARK-106 and THEMEDARK-107.

### Undo and Redo

The glyphs of the toolbar's third group and of the Edit menu ([../shell/undo-redo.md](../shell/undo-redo.md),
[../shell/menu-bar.md](../shell/menu-bar.md)), for drawing our own icons (AGENTS.md rule 16), and the colors of the
drop-down lists. No capture shows the lists in this theme, so THEMEDARK-142 and THEMEDARK-143 are inferred from the
menus.

- **THEMEDARK-140** — Undo and Redo glyphs: light gray, #E2E2E2 on the toolbar at rest and #E4E4E4 on the menu fill.
  Their drop-down arrow is THEMEDARK-009.
- **THEMEDARK-141** — Disabled Undo and Redo glyphs: #4F4F4F on the toolbar (THEMEDARK-043), #5B5B5B on the menu fill.
  Disabled drop-down arrow of a toolbar button: #5C5C5C.
- **THEMEDARK-142** — Undo and Redo lists: fill, border and shadow as for menus (THEMEDARK-020, THEMEDARK-021,
  THEMEDARK-025), row text #D6D6D6 (THEMEDARK-023). The selected rows together: one block with fill #3D3D3D and a 1 px
  border #707070 around the block, text #FAFAFA (the values of THEMEDARK-048) (fill and border observed). Scroll bar as
  THEMEDARK-017.
- **THEMEDARK-143** — Count line of these lists: the menu fill, text #D6D6D6, the 1 px line above it #3D3D3D
  (THEMEDARK-022) (inferred; the product has a strip in #1F1F1F without a line, observed).
- **THEMEDARK-144** — Other Edit menu icons: the Delete cross red, sampled #E15460 on its thin strokes (the red of
  THEMEDARK-034 drawn thin, inferred); the Select All pointer blue #5DB9FF and its dots #D5D5D5; the rest in the neutral
  strokes of THEMEDARK-049.

### Git

The Git Changes window, the Git Repository window, the branch picker and the repository items of the status bar
([../git/shared-behavior.md](../git/shared-behavior.md) lists the specs), from operator-provided captures. Fills and
lines are single-color pixel runs and exact; text is the brightest sample. Values marked "published" are the most
common pixels of published screenshots of the Dark theme. Where a requirement names several roles, each is its own
token.

- **THEMEDARK-160** — Boxes of the Git windows: border #6A6A75 of the message box, of the trees in the Git Changes and
  Git Repository windows and of the filter boxes for branches; fill #333333 of the message box and the filter boxes;
  the line inside the message box #6A6A75. The trees have no fill of their own (THEMEDARK-001).
- **THEMEDARK-161** — Placeholder text in these boxes: #999999. Typed text: #FAFAFA (inferred).
- **THEMEDARK-162** — Buttons with a label (Commit, New Branch): fill #3F3F46, border and divider #54545C, label and
  arrow #F1F1F1. Disabled (published): fill #252526, border #3F3F42.
- **THEMEDARK-163** — Branch box: fill #383838, border and divider #424242, name and arrow #FAFAFA. While its picker is
  open: fill #3D3D3D.
- **THEMEDARK-164** — Operation glyphs (Fetch, Pull, Push, Sync, "..."), plus and minus: #E2E2E2, on a highlighted row
  #E6E6E6. Disabled: #4F4F4F (THEMEDARK-043).
- **THEMEDARK-165** — Section names: #FAFAFA; their chevrons as THEMEDARK-015. Outgoing and incoming numbers, the link
  under the branch box and its underline, and the text of an empty section: #D6D6D6.
- **THEMEDARK-166** — Tree of changes: file names and letters #FAFAFA; folders, the repository row and deleted files
  with the line through them #D6D6D6.
- **THEMEDARK-167** — Tree row under the pointer: fill #3D3D3D, no border. Row with its context menu open: fill
  #383838, no border (the value of THEMEDARK-122).
- **THEMEDARK-168** — Header button under the pointer: fill #54545C, border #6A6A75, glyph #E9E9E9. Its tooltip is
  THEMEDARK-105.
- **THEMEDARK-169** — Amend check box, not ticked: outline #FAFAFA, 1 px, no fill; label #FAFAFA.
- **THEMEDARK-170** — Line along the top of a section's header while the pointer is on the header: #83BEEB, the link of
  THEMEDARK-177 (observed).
- **THEMEDARK-171** — Repository glyph: lid #E1E1E1, body #B1B1B1, inside #2E2E2E. Commit and stash glyphs in menus:
  #E4E4E4 and #B8B8B8, inside #3F3F3F.
- **THEMEDARK-172** — Branch picker: fill #2E2E2E, border #424242, line above the list #3D3D3D; tab labels and branch
  names #FAFAFA; a tab under the pointer #999999; line under the selected tab #999999; highlighted row fill #3D3D3D,
  border #707070 (THEMEDARK-048).
- **THEMEDARK-173** — Branch glyph: #E2E2E2 with darker parts #B8B8B8. Badge of a branch on the server: blue #51B4FF on
  the tool window background, #5DB9FF on the menu fill. Badge of a branch that follows one on the server: green #7EE07E
  (published; THEMEDARK-030).
- **THEMEDARK-174** — Repository items of the status bar: glyphs #E7E7E7, values and triangles #FAFAFA, on
  THEMEDARK-047.
- **THEMEDARK-175** — Accent of the glyphs that stand for Git as a whole: red-orange, #EE3818 on the menu fill and
  #E33111 on the tool window background.
- **THEMEDARK-176** — Git Repository window: divider between its parts #3D3D3D; bands and the line above the column
  headings #383838; column headings #D6D6D6; names of the bands #FAFAFA; tree: branches and folders #FAFAFA, the branch
  name behind the repository #D6D6D6.
- **THEMEDARK-177** — Link: #83BEEB. Link that cannot be used now: #808080. Line between two links: #D6D6D6.
- **THEMEDARK-178** — Graph: first line and its rings #5CAAE5; the selected commit and its part of the line #FAFAFA.
  The colors of further lines are not captured; published screenshots show violet, green and orange.
- **THEMEDARK-179** — Label of a branch in the history: the color of its line as the fill, text and glyph #1F1F1F.
- **THEMEDARK-180** — Commit row: message #FAFAFA; author, date and id #D6D6D6; arrow of an outgoing commit #E2E2E2;
  selected row, focus not known, fill #383838.
- **THEMEDARK-181** — Toolbar of this window: Refresh and arrows blue #51B4FF, other strokes #E2E2E2 and #B2B2B2,
  disabled #4E4E4E; toggled buttons THEMEDARK-007; separators THEMEDARK-008.
- **THEMEDARK-182** — Tab of a tool window among the documents, when active: lines above the tab and along the well
  #7160E8 (THEMEDARK-003), fill #3D3D3D, label #FAFAFA in bold, pin and close #D6D6D6.
- **THEMEDARK-183** — Filter History box: fill #383838, border #424242, text, magnifier and arrow #D6D6D6.
- **THEMEDARK-184** — Message bar (published): fill #433519, text #FAFAFA (inferred), warning triangle #FFE39E,
  information disc #60AFFF, link THEMEDARK-177.
- **THEMEDARK-185** — Dialogs drawn by Rustide (published, from one dialog in the Dark theme): border #707070; title
  bar #2E2E2E; body #242424 (as EDITOR-121); labels #FAFAFA; text box fill #333333, list box fill #383838, their
  borders #6A6A75 (inferred from THEMEDARK-160); button fill #3D3D3D, label #FAFAFA; disabled button fill #333333,
  border #3D3D3D, label #5C5C5C; default button as in EDITOR-121. The title bar is in the theme's color too, unlike the
  light one of some captured system dialogs.

### Build system

The toolbar's build and start controls, the Output window, the Error List and the build dialogs
([../build/shared-behavior.md](../build/shared-behavior.md) lists the specs). Values without a mark are from
operator-provided captures: fills and lines are single-color pixel runs and exact, glyph colors are fully covered
pixels. "Published" values are the most common pixels of published screenshots of the Dark theme. "Inferred" values are
taken from the named control, because the product's own was seen only in a light theme or not at all. The captured
Configuration Manager dialogs were white; no value comes from them (operator, 2026-12-18; BUILDBASE-010). Where a
requirement names several roles, each is its own token.

- **THEMEDARK-200** — Toolbar drop-down box (THEMEDARK-042) under the pointer: fill #3D3D3D; border #424242, text
  #FAFAFA and arrow #D6D6D6 as at rest.
- **THEMEDARK-201** — Toolbar drop-down box with its list open: fill #3D3D3D, 1 px border #707070 on all four sides. Its
  list: fill, border and shadow as for menus (THEMEDARK-020, THEMEDARK-021, THEMEDARK-025), text #FAFAFA; highlighted row
  as THEMEDARK-048 (inferred).
- **THEMEDARK-202** — Start glyphs, for drawing our own (AGENTS.md rule 16): triangles #7EE07E at rest (THEMEDARK-044),
  #8FE48F under the pointer, #87E287 on the menu fill; inside of the outlined one #283228, under the pointer #454E45.
  Gear #E2E2E2 with an inside #323232, on the menu fill #E4E4E4 and #3F3F3F. Disabled Hot Reload flame #363636 with an
  inside #2B2B2B.
- **THEMEDARK-203** — Linked browsers glyphs: ring and arrow #51B4FF (THEMEDARK-033), on the menu fill #5DB9FF; dashboard
  globe #5DB9FF with an inside #323B42, chain #E4E4E4 and #D0D0D0. Check mark of a disabled menu row: #808080.
- **THEMEDARK-204** — Grid in a dialog: fill #242424, the body of THEMEDARK-185; border #6A6A75; lines between rows and
  columns #3D3D3D; heading row fill #2E2E2E, text #D6D6D6; cell text #FAFAFA; selected row as THEMEDARK-016, without the
  focus THEMEDARK-122 (inferred from THEMEDARK-185, the menus and the tree).
- **THEMEDARK-205** — Drop-down box in a dialog: as the toolbar's, THEMEDARK-042, THEMEDARK-200 and THEMEDARK-201. Focused
  text box or drop-down box: border #999999 (inferred from THEMEDARK-114). Selected text: THEMEDARK-116.
- **THEMEDARK-206** — Check box in a dialog: outline #707070, 1 px, no fill; check mark #D6D6D6 (observed, "Colors of the
  window" in [../search/find-in-files.md](../search/find-in-files.md)). Disabled: outline and mark #5C5C5C, the disabled
  label of THEMEDARK-185 (inferred). *Corrected (2026-12-19):* outline and mark were #FAFAFA, inferred from
  THEMEDARK-169.
- **THEMEDARK-210** — Output window text area: fill #252526, text #F1F1F1 (published). Selected text as in the editor,
  THEMEDARK-056 (inferred).
- **THEMEDARK-211** — Output toolbar glyphs (published): lines and letters #E0E0E0, arrows #55AAFF, cross #F44B56
  (THEMEDARK-034); disabled #4E4E4E and #424242.
- **THEMEDARK-212** — Output line whose place was opened last: fill #3D3D3D, border #707070 (inferred from THEMEDARK-048).
- **THEMEDARK-215** — Error List: rows on the tool window background (THEMEDARK-001), text #FAFAFA; headings #D6D6D6 on the
  same background, the lines between and below them #3D3D3D (inferred from THEMEDARK-176 and THEMEDARK-008).
- **THEMEDARK-216** — Severity glyphs: error disc red #F14B5C, warning triangle gold #FFDE91, message disc blue #51B4FF,
  each with its sign in black (observed). Filter glyph: funnel
  #E2E2E2, cross #F44B56 (inferred).
- **THEMEDARK-217** — Selected Error List entry: fill #3D3D3D with the focus, no border around the row (observed);
  without the focus THEMEDARK-122 (inferred).
- **THEMEDARK-218** — Code that opens its documentation: the link of THEMEDARK-177, underlined under the pointer
  (inferred).
- **THEMEDARK-219** — Build progress in the status bar (THEMEDARK-047): filled part green #06B025, the rest
  #E6E6E6 with a 1 px border #BCBCBC at its top, right and bottom (operator's capture, 2026-12-19); animated glyph and
  cross #E5E5E5, the status glyphs' color (inferred; the product's glyph is #FFFFFF on its violet bar).
- **THEMEDARK-301** — Status bar items: under the pointer the fill #545454 over the bar's full height; a warning dot is
  a disc of 6 px at the upper right corner of its glyph (decision).
- **THEMEDARK-300** — The product's status bar while a build runs: fill #403582, its build glyph #FFFFFF, its text as
  THEMEDARK-047 (observed). Rustide keeps the fill of THEMEDARK-047 unless the operator decides otherwise (BUILD-053).

- **THEMEDARK-302** — A field that is wrong, in Git Changes and the Git dialogs (observed): border #F1BBBD, text of the
  line below it as the border, its disc #F14B5C in the window and #C50F1F in a dialog, each with a white exclamation
  mark. Disc of a check that went well: #218D21.
- **THEMEDARK-303** — Differences (observed): changed line, added or taken, fill #265E4D in a comparison and #215D4A in
  the merge editor, changed words #256954; line not decided in the merge editor #5E2A23, its words #924339, in the
  result
  #853D34; number of deleted lines on #3C0000, of added ones on #265E4D.
- **THEMEDARK-304** — Blocks of annotations beside the text (observed): #383838 and #252526 in turn, the one of the
  caret's line #007ACC; text #F1F1F1, link #83BEEB.

- **THEMEDARK-313** (COMPARE-032 to COMPARE-039) — Comparison of two texts; how each was found is in the measurements of
  `specs/editor/comparison.md`:
  - removed line #3C0000, with marked words #2D0000, its words #3C0000 with the border #FF6666;
  - added line #265E4D, with marked words #15352C, its words #265E4D with the border #76923C;
  - border of the words 2 px; strip with the sign 8 px wide in the color of the line without marked words, sign #DCDCDC;
  - slanted lines of filler rows #413F41, 1 px wide, every 10 px;
  - marks on the scroll bar: the line's color at 35%, borders in the color of the words' border at 50%, 2 px above and
    below; a mark for one line is 3 px high and has the border's color only;
  - upper line 28 px, and the line with the names as high, on #1F1F1F.

### Output coloring

For [../build/output-coloring.md](../build/output-coloring.md), on the text area of THEMEDARK-210. Nothing is measured:
the hues are those of the colors named on a captured options page, made lighter where they were hard to read (decision,
operator asked; OUTCOLOR-072). Each kind is its own token. All have a contrast of at least 4.5 to 1 (OUTCOLOR-070).

- **THEMEDARK-220** — Text of a line, by its kind (OUTCOLOR-001):

  | Kind | Value | Kind | Value |
  |---|---|---|---|
  | Build Message | #7EE07E | Custom 1 | #FF8C00 |
  | Build Text | #999999 | Custom 2 | #E9967A |
  | Error | #F9737B | Custom 3 | #C77DDB |
  | Warning | #FFDE91 | Custom 4 | #B5835A |
  | Information | #51B4FF | | |

  With coloring switched off, all text is that of THEMEDARK-210 (OUTCOLOR-006).
- **THEMEDARK-221** — Time stamps: #6495ED.
- **THEMEDARK-222** — Find results: file name #999999, found text #7EE07E.

### Options window

The options window and its MCP pages ([../options/options-window.md](../options/options-window.md),
[../options/mcp-page.md](../options/mcp-page.md)). The captured dialog was white; no value comes from it (operator,
2026-12-18; OPTIONS-010). All values are inferred from the controls they name. Where a requirement names several roles,
each is its own token.

- **THEMEDARK-240** — Window, title bar, body, text boxes and buttons: THEMEDARK-185. Grip in the lower right corner:
  dots in #666666, the value of THEMEDARK-004.
- **THEMEDARK-241** — Tree of sections: fill #242424, the body, with a border #6A6A75, as the grid of THEMEDARK-204;
  names in #FAFAFA; chevrons THEMEDARK-015; selected row THEMEDARK-016, without the focus THEMEDARK-122; scroll bar
  THEMEDARK-017. Search box: THEMEDARK-011 to THEMEDARK-013 and THEMEDARK-114 to THEMEDARK-117.
- **THEMEDARK-242** — Group: frame #3D3D3D, 1 px; heading and labels #FAFAFA; disabled labels #5C5C5C. Drop-down boxes:
  THEMEDARK-205; check boxes: THEMEDARK-206.
- **THEMEDARK-243** — Descriptions, introductions and notes: #D6D6D6. Links: THEMEDARK-177.
- **THEMEDARK-244** — The word "New" after a permission, the warning border of a box with wrong input and the triangle
  before its message: gold #FFE39E, the warning of THEMEDARK-184. The message itself: #FAFAFA. They are not red, because
  red means not implemented (THEMEDARK-108).
- **THEMEDARK-245** — Outline of the focused control: #999999, 1 px, the value of THEMEDARK-205; around a check box it
  encloses box and label. The default button of a dialog, whose border has that color already, shows the focus by a second
  outline inside it (decision, 2026-12-19).
- **THEMEDARK-246** — Letters on a page that match the search: the fill of THEMEDARK-118, #006CBE, letters #FAFAFA.
- **THEMEDARK-247** — MCP glyph in the status bar (MCPOPTIONS-016): the color of the status bar's other glyphs
  (THEMEDARK-047); its dot while a dangerous action is allowed: gold #FFE39E, the warning of THEMEDARK-184.
- **THEMEDARK-248** — Two measures of a page that no capture gives (decision, 2026-12-23). The outline of THEMEDARK-245
  and the border of a box are 1 px thick. A check box keeps the room for its outline while it has no focus, so its row
  is as tall with the focus as without, and the list of a drop-down box starts on the lower border of its box, so that
  the two share that line. The frame of a group stops 2 px before its heading and goes on 2 px after it.
- **THEMEDARK-803** — Lists on the pages of the options (OPTIONS-046; decision, 2026-12-29): border and fill as the tree
  (THEMEDARK-241), the selected row as in every tree, second lines #D6D6D6. A button above a list that cannot be used
  now has the body, #242424 at 63%, over its icon.

### File operations in the tree

For [../solution-explorer/file-operations.md](../solution-explorer/file-operations.md) and
[../shell/changes-outside.md](../shell/changes-outside.md). No capture shows any of it; all values are inferred from the
controls they name. The question dialog and the New Item dialog have no values of their own (THEMEDARK-185).

- **THEMEDARK-280** — Row of an item that was cut: icon and Git glyph at 50% opacity, the text as in any row (observed).
  Its fill and border when selected are those of any row.
- **THEMEDARK-281** — Row that a dragged item would be dropped on: fill #403582 over the row's whole width, no border;
  the Git glyph and the outline of the icon near-white (observed). The dragged item's row stays selected.
- **THEMEDARK-282** — Row of a listed file that is missing on disk: text #999999; the warning triangle on its icon is gold
  #FFE39E, the warning of THEMEDARK-184.
- **THEMEDARK-283** — Field for editing a name in the tree: the text box of THEMEDARK-185 with the focused border and the
  selected text of THEMEDARK-205. With a name that cannot be used, the border is the warning border of THEMEDARK-244; the
  box with the reason has the fill and border of a menu (THEMEDARK-020, THEMEDARK-021) and the text #FAFAFA. The
  product's field is white with black text, and the selected text white on #0078D7 (observed); Rustide's follows the
  theme.

### Document tab colors and change marks

- **THEMEDARK-290** — The colors a document tab can have (DOCWELL-013), in the order in which projects take them, each
  its own token. Teal is measured in our captures; the others are measured in a published screenshot of the product's
  menu for a tab's color, whose teal has the same value. The name Pink is ours, as the menu in the screenshot is cut off
  before it; the value is that of a tab in the same screenshot:

  | Name | Value | Name | Value |
  |---|---|---|---|
  | Lavender | #9183EE | Pumpkin | #D67540 |
  | Gold | #D0B132 | Gray | #BDBDBD |
  | Cyan | #31B0CD | Volt | #CACD38 |
  | Burgundy | #CE6469 | Teal | #2AA0A4 |
  | Green | #6BA02B | Magenta | #D957A7 |
  | Brown | #BC8F6F | Pink | #E0A2A4 |
  | Royal Blue | #5BB2FA | | |

  The order is down the left half, then down the right half.
- **THEMEDARK-291** — Change marks of "Git changes" (EDITOR-133), in the margin and the scroll bar, each its own token:
  added green #107C10 and deleted red #DF6262 (operator's capture of the product, 2026-12-21; the published screenshots
  had #55B155 and #FF6666); changed blue #0078D4, its dark stripes #1C262D (capture). Hollow marks have an outline of
  1 px in the same color.

### Test Explorer

- **THEMEDARK-305** — State glyphs (observed): passed #7EE07E, failed #F25767, skipped #FFDE91 with a black mark, not
  run a #51B4FF outline around #242E35, waiting #E2E2E2. Outdated: an outline in the state's color around a dark fill,
  for example #E04855 around #342426.
- **THEMEDARK-306** — Text of tests that are not run, wait or are outdated (observed): #7B7B7B; of all others #D6D6D6.
- **THEMEDARK-307** — Counter buttons (observed): fill #2E2E2E, border of those shown #7160E8. The progress line is
  #7160E8 too. Selected row #383838.
- **THEMEDARK-420** — Faded text in a list with columns, which the Test Explorer uses for the rows of THEMEDARK-306:
  #7B7B7B, its own token. In a selected row it is drawn like the row's other text, #FAFAFA (observed, operator's
  capture of 2026-12-22, 2026-12-22-15-28-36.png).
- **THEMEDARK-421** — Text that warns in a list with columns, which the Test Explorer uses for the duration of a slow
  test (TESTEXP-022): #FFDE91, the color of a warning in the Output window (THEMEDARK-220), its own token (decision;
  the color was not measured).

### Debugging

For the specs in [../debugger/](../debugger/running-and-stepping.md). Each is its own token.

- **THEMEDARK-308** — Status bar during a debugging session (observed, paused): #861B2D.
- **THEMEDARK-309** — Breakpoints (observed): dot #C3515C, the dot under the pointer before it is set #B9B9B9; fill of
  the statement #762C2C with white text, with the caret in its line #7C3B3B with a 1 px border; a disabled one has a
  ring in the dot's color and a gray border around the statement.
- **THEMEDARK-310** — Breakpoint Settings (observed): background #001F33 with the focus, #252525 without.
- **THEMEDARK-311** — Values that changed (observed): text #F7A1A1.
- **THEMEDARK-312** — Statements (observed): next statement #C5C870 with black text, its arrow #B47F0D; call of another
  current frame #71928E; calls of the other frames #4E4E4E. The arrow has a border #C7C2C0 (operator's capture,
  2026-12-24).
- **THEMEDARK-620** — The time after the next statement (DEBUGRUN-042): text #969696, 12 px high in the font of the user
  interface, 18 px after the end of the line, all at 100% zoom (operator's capture, 2026-12-24). Color, size and distance
  are tokens of their own.

- **THEMEDARK-610** — The bar at a breakpoint (BREAKPOINT-015): the fill and border of a menu, its links in the color of
  links, 220 × 22 px, and the line with the place 20 px (sizes observed, colors by decision).
- **THEMEDARK-611** — A breakpoint in the scroll bar: the dot's color, #C3515C, darkened to #9B3B45 (decision; the
  observation says only "dark red"). The border of a statement at the caret #C3515C, of a disabled one #8A8A8A
  (decision).
- **THEMEDARK-660** — Columns of the Breakpoints window (BREAKPOINT-060): Name 218 px, Labels 204 px, Condition 237 px and Hit Count 79 px
  (observed); File 300 px (decision).
- **THEMEDARK-661** — Search box of the Breakpoints window: 296 px, narrower when there is less room (observed).
- **THEMEDARK-662** — The dialogs of the Breakpoints window (BREAKPOINT-067, BREAKPOINT-069): 790 px wide (observed for New Breakpoint Group),
  otherwise as the other dialogs with a text box (decision). Edit breakpoint labels has THEMEDARK-663.
- **THEMEDARK-663** — Edit breakpoint labels (BREAKPOINT-069): 312 px wide, 12 px beside its content, the list 131 px high with
  its border and rows of 19 px, Add 68 px wide (observed 2026-12-29). The product draws it in light colors; Rustide's has
  those of its other dialogs, the list the border and the fill of THEMEDARK-185, the chosen row those of a tree (decision).
- **THEMEDARK-680** — Breakpoint Settings, rows (operator's captures of 2026-12-24): 15 px above the first row and 21 px below the
  button; rows of the location, of a condition, of the message and of Continue code execution 22 px, that of Add condition
  24 px, those of the other check boxes 26 px, 5 px between the conditions and Actions, 10 px above the button.
- **THEMEDARK-681** — Breakpoint Settings, columns (operator's captures): content 19 px from the left edge, the lists of a
  condition 69 px; list of the kinds 176 px, of the comparisons 126 px, text box 503 px and narrower when there is less room,
  list of the breakpoints 301 px, 5 px between two controls and 14 px before the last list.
- **THEMEDARK-682** — Button Close (operator's captures): 75 × 23 px, in the look of the default button of a dialog
  (THEMEDARK-185) while a text is edited or nothing was saved yet, otherwise in that of a plain one.
- **THEMEDARK-683** — Strip and tab of Breakpoint Settings: as those of the peek view (THEMEDARK-401, THEMEDARK-402).
- **THEMEDARK-684** — A list of Breakpoint Settings whose row is taken over has neither fill nor border; the text is in the color of
  links (operator's capture 2026-12-24-18-59-10).
- **THEMEDARK-685** — Wrong input in Breakpoint Settings (decision): border and reason in the color of a wrong field
  (THEMEDARK-302).

### Bookmarks

For [../editor/bookmarks.md](../editor/bookmarks.md).

- **THEMEDARK-810** — The mark of a bookmark in the scroll bar: #C0C4C0 (measured, 2026-12-29-18-16-45.png). The columns of
  the Bookmarks window: Bookmark 260 px and File Location 420 px (decision), Line Number 82 px (measured,
  2026-12-29-18-17-06.png).

### Clipboard history

For MENUBAR-060 in [../shell/menu-bar.md](../shell/menu-bar.md). Measured in 2026-12-29-18-13-51.png.

- **THEMEDARK-811** — The list: border #ACACAC, fill and selected row as in menus (#2E2E2E and #3D3D3D) without a frame
  around the row; at least 358 px wide, rows 22 px high with 5 px above the first and below the last, their text 40 px
  from the border. The tab with its title is 22 px high, its text 12 px from its border. The box with the whole text has
  the fill #424242 and stands 2 px beside the list.

### Code coverage

For [../test/code-coverage.md](../test/code-coverage.md). Covered and partially covered are measured in a published
picture of the extension that the feature follows; the others are ours (decision, operator asked; COVERAGE-090). Each
kind is its own token.

- **THEMEDARK-260** — Marks in the margin and the scroll bar, by kind of line: covered #108718, partially covered
  #FFA500, uncovered #F44B56, changed #B5835A, new #C77DDB, not included #999999.
- **THEMEDARK-261** — Fill of colored lines (COVERAGE-027): the six colors of THEMEDARK-260 at 25% opacity over the
  editor's background.
- **THEMEDARK-262** — Bars for line and branch coverage in the window: filled part #108718, the rest #F44B56; #999999 where
  there is nothing to cover. 150 × 13 px in rows of 27 px.

### Search box in the editor

For [../search/quick-find.md](../search/quick-find.md). Measured on the operator's captures, 2026-12-19; places and sizes
are there.

- **THEMEDARK-320** — Box: fill #2E2E2E, border #424242 (THEMEDARK-020, THEMEDARK-021); line at the bottom while it has the
  focus #7160E8. Grip, chevron, magnifier, crosses and arrows of the lists #D6D6D6; chevron under the pointer: fill
  #333333 (inferred).
- **THEMEDARK-321** — Icons of Find Next, the options and the menu of Find Next #999999; arrow in the icons of Replace
  Next and Replace All #7160E8, the rest of them #999999. Frame of an option that is on #707070, 2 px.
- **THEMEDARK-322** — Search text: fill #1F1F1F without a border, with its list open #3D3D3D. New text: fill #383838, border
  #424242, hint #D6D6D6, with its list open fill #3D3D3D. Letters #FAFAFA, selected text THEMEDARK-116.
- **THEMEDARK-323** — Where to search: letters #FAFAFA; with its list open fill #333333, the arrow's part #3D3D3D. List:
  fill #2E2E2E, border #707070, row of the present choice #1A1A1A. The other lists of the box are as menus; the shortcuts
  in the menu of Find Next are #A4A4A4.
- **THEMEDARK-324** — Mark behind a match: #773800 at 80% opacity, which gives #653306 over the editor's background
  #1E1E1E, with a thin dark edge (#4C2604 inside, #161616 outside). The letters keep their colors; a keyword is #569CD6
  (THEMEDARK-066) with and without the mark.
- **THEMEDARK-325** — Mark of a match in the vertical scroll bar: #773800, opaque, over the thumb, and over the
  track the same (inferred).
- **THEMEDARK-326** — Selected match: the fill of the selection, #264F78 (THEMEDARK-056), in place of the mark, as a token
  of its own (decision). The product showed #4F5F73 with the focus in the box, but that is a mixture with its highlight
  of equal words ("Measurements" in the spec of the box). Letters as without the selection; mark in the scroll bar as
  THEMEDARK-325, with the caret's mark (THEMEDARK-061) on top (observed).
- **THEMEDARK-327** — Nothing found, and a wrong expression: the search text has a border of 1 px, #FF99A4, fill and letters
  as THEMEDARK-322 (observed, 2026-12-20; when: QUICKFIND-013). "No matches" has the color of the number, #D6D6D6 (decision).
- **THEMEDARK-328** — Area that a search is limited to (QUICKFIND-034, QUICKFIND-038): fill #0F202D at 80%, which is
  #12202A over the editor's background, so that the frame of the current line shows through; border #81858D, 1 px
  (observed for a block, inferred for a selection). Letters keep their colors; structure lines, marks (THEMEDARK-324) and
  the selected match (THEMEDARK-326) are drawn over it.
- **THEMEDARK-329** — Mark behind the declaration of the symbol at the caret (SYMHIGH-002): #406F11, border #7C9761, 1 px.
  Letters keep their colors.
- **THEMEDARK-330** — Mark behind every other place of that symbol (SYMHIGH-002): #113D6F, border #537294, 1 px.
- **THEMEDARK-331** — Mark over the other places of a selected text (SYMHIGH-011): #3D3D3D at 80% opacity, without a border,
  which gives #373737 over the editor's background and #343D47 over THEMEDARK-330. Marks of a search (THEMEDARK-324)
  are drawn over it.
- **THEMEDARK-332** — Mark of such a place in the vertical scroll bar (SYMHIGH-011): #B2B2B2, as large as THEMEDARK-325.
- **THEMEDARK-333** — Box about a symbol (SYMINFO-020 to SYMINFO-022): fill THEMEDARK-099, border THEMEDARK-100, text
  THEMEDARK-101. Text 12 px from the left edge, lines 15 px apart, 8 px before each further part, at most 1,250 px wide, 1 px
  below the line of the name; 7.5 px above the first line and below the last, from the height of a box with two lines (45 px).
  The space right of the text is as wide as the one left of it (decision).
- **THEMEDARK-790** — Box about the parameters of a call (PARAMINFO-005, PARAMINFO-006; measured in the captures of 2026-12-25):
  fill #424242, border 1 px #393939, text #F1F1F1, lines 16 px apart, 5 px below the caret's line. The text begins 4 px
  behind the border, and the arrows for the overloads are 12 px large with 4 px beside each (decision).
- **THEMEDARK-334** — Inheritance margin and its list (INHERIT-001 to INHERIT-042, observed in the operator's captures
  of 2026-12-21): the icon's hover box uses the menu fill and border (THEMEDARK-099's #2E2E2E and #424242), 18 px
  square. The list uses the menu fill and border with a shadow as menus have (THEMEDARK-104), at most 400 px tall; its
  heading rows are filled #333333 (THEMEDARK-052) with labels in THEMEDARK-050's #D6D6D6, and its target rows have
  labels in the same gray and the highlighted fill and border of menu rows (THEMEDARK-103) under the pointer. Its scroll
  bar thumb is #4D4D4D and its arrows #999999.
- **THEMEDARK-600** — Box for the new name (RENAME-005, RENAME-006; measured in the captures of 2026-12-25): fill #1F1F1F, border 1 px
  #393939, text THEMEDARK-001. The field begins 6 px from the box's left and upper edge, is 18 px high and at least 168 px wide, and has a
  1 px border of #7D7D7D; its fill is that of the box, and its text begins 2 px behind the border. The rows below it are 16 px high and 3 px apart, and the last one, about the keys, has
  7 px above it. The arrow has its middle 10 px behind the field. The check boxes are 14 px square with an outline of #666666 and 6 px before the label, in rows 20 px high, with 6 px above the first; below the last one are 2 px before the row about
  the keys. Below that row are 3 px and the border. The marks of row 2 are 12 px large, and 4 px are before and behind them. The box is 1 px below the line of the name.
- **THEMEDARK-601** — Places of a name that is being renamed (RENAME-011 to RENAME-016; measured in the captures of 2026-12-25). Before the first key: the place where the rename was started #81C1CD with a border of 1 px
  #5E96AD, the others #535B57; while typing: #B6DCAC and #ACD2BF. The name on these is #016301. A name that is not valid: #2F2F2F with a border of 1 px #FF0000, and the name in its color as code. A place in conflict: a
  dashed border of 1 px #FF0000 over what is there.
- **THEMEDARK-335** — Navigation bar drop-down lists (DOCWELL-043 to DOCWELL-046): list fill THEMEDARK-020 (#2E2E2E),
  border THEMEDARK-021 (#424242), row text at rest #D6D6D6 (THEMEDARK-023), highlighted row fill #3D3D3D
  (THEMEDARK-048) with a 1 px #808080 border and #FAFAFA text (THEMEDARK-005); an open box is filled #3D3D3D with a
  1 px #707070 border (THEMEDARK-048). Scroll bar track THEMEDARK-020, thumb and arrow glyphs THEMEDARK-017 (#4D4D4D
  and #999999).
- **THEMEDARK-336** — Groups in a list with columns (GODEF-017, observed in the operator's capture
  2026-12-22-08-54-00.png): the strip for the marks of the groups, at the left of the list, is 62 px wide, and the first
  heading and the text of the rows under a group begin behind it. The expander of a group's row is the tree's triangle
  (#D6D6D6), in a box of the icon's size that begins 6 px from the list's left edge, and the group's text follows the box
  directly, bold, in the list's text color (THEMEDARK-005).
- **THEMEDARK-337** — Guide of the rows under a group (GODEF-017, same capture): #666666, 4 px wide, 49 px from the
  list's left edge, over the whole height of each row.
- **THEMEDARK-338** — Code in a list with columns (GODEF-018, same capture): each part of a cell that has a
  classification is drawn in the color of that classification in the editor (THEMEDARK-066 to THEMEDARK-091), as the
  keyword #569CD6, in a selected row too (observed 2026-12-23); the other parts in the list's text color.
  *Revised 2026-12-24: every part of a selected row was in the list's text color before.*
- **THEMEDARK-339** — Sizes of the window with the results of Go To Implementation (GODEF-016, GODEF-017, same
  capture): the search box of its toolbar is 196 px wide where there is room, and its Project column 150 px. The columns
  Line and Col are as wide as in the results of Find in Files, 35 px.
- **THEMEDARK-340** — Dark tooltip (OPTENV-023): fill #424242, 1 px border #3D3D3D, text #F1F1F1, the values of the
  description box (THEMEDARK-099 to THEMEDARK-101), which is the theme's own dark box with a few lines of text
  (decision; not measured).
- **THEMEDARK-341** — Number box and drop-down box on a page of the options window (OPTENV-024): the text box of
  THEMEDARK-185 and the drop-down box of THEMEDARK-205, both 21 px tall; the number box 30 px wide, the drop-down box
  as wide as its longest entry needs and at least 86 px, the width of a button of the window (decision). Focused, the
  border of THEMEDARK-245. Disabled, the label and what is in the box are in the disabled text color. Not implemented,
  the label is in the not-implemented red (THEMEDARK-108), the number box is empty, and the drop-down box is the one
  that is not implemented (NOTDONE-003). Wrong input as THEMEDARK-244, with the warning glyph of the Error List before
  the message.
- **THEMEDARK-380** — Split editor (SPLIT-008, SPLIT-009, observed in the operator's capture of 2026-12-22): the divider
  between the two panes is 6 px of the frame background, #1F1F1F (THEMEDARK-036), like the splitter between docked
  panes. While the editor is split, the place of the split button in the navigation bar's row is 1 px of the bar's
  background (THEMEDARK-062) and then the scroll bar track, #2E2E2E (THEMEDARK-017).

### Peek view

Observed in the operator's captures of 2026-12-22 (PEEK-004 to PEEK-010). THEMEDARK-406 to THEMEDARK-419 are kept for
this feature and not used yet.

- **THEMEDARK-400** — Background of an editor embedded between the lines of another (PEEK-005): #001F33. Its text,
  line numbers, margins, the frame of the caret's line and its bottom bar keep the colors of a document's editor.
- **THEMEDARK-401** — Lines that close an embedded editor at the top and at the bottom (PEEK-009): #007ACC, 1 px.
- **THEMEDARK-402** — File tab of the peek view (PEEK-009): fill #3D3D3D, text #FAFAFA, border of 1 px in
  THEMEDARK-401 at the left, the top and the right; 21 px high with the border, 4 px before the text. Its buttons
  under the pointer are not captured and look as at rest.
- **THEMEDARK-403** — Dots of the peek view (PEEK-010): circles of 8 px, 6 px apart. The dot of the definition shown is
  filled #007ACC; the others are rings of 1.5 px in #666666 on the background.
- **THEMEDARK-404** — Bar beside the lines of the peeked definition (PEEK-008): #3399FF, 4 px wide at 100% zoom.
- **THEMEDARK-405** — Height of the peek view (PEEK-004): 366 px, from the top of the strip to the line at the bottom,
  rounded up to whole rows of the document.

### Task List

Sizes are read off the operator's captures of 2026-12-22 (TASKLIST-002, TASKLIST-003); the colors are those of the
controls named. THEMEDARK-483 to THEMEDARK-499 are kept for this feature and not used yet.

- **THEMEDARK-480** — Task List: rows, headings and the selected task as in the Error List (THEMEDARK-215,
  THEMEDARK-217). Scope box 150 px wide; search box 200 px, as the Error List's (inferred). Columns at first: the one
  of the priority 38 px, Project 150 px, File 150 px, Line 50 px (observed); Path 300 px and Column 60 px (decision).
- **THEMEDARK-481** — Priority glyphs, for drawing our own (AGENTS.md rule 16): the exclamation mark of High in the red
  of the error disc, #F14B5C, the arrow of Low in light gray, #E2E2E2 (both observed 2026-12-23 in the
  list on its dark background, TASKLIST-012). *Revised 2026-12-24: the arrow was #51B4FF before.*
- **THEMEDARK-482** — Groups inside groups in a list with columns (TASKLIST-038, observed 2026-12-23): the expander of
  a group's row is that of THEMEDARK-336, in a box of the icon's size that begins 7 px from the list's left edge, and the
  group's text follows the box directly, bold; each level begins 10 px further right. The columns and their headings
  begin 25 px from the list's left edge with one level, and 10 px further right for each level more.

### NuGet window

- **THEMEDARK-800** (NUGET-003 to NUGET-015) — Lines between the parts #B4B4B4; the selected row and the row under the pointer #666666; the badge #0078D7
  with white text (measured, see the spec of the window).
- **THEMEDARK-801** (NUGET-026) — Code in a README has the fill #2E2E2E; the headings are 24, 20 and 16 px high (decision).
- **THEMEDARK-802** (NUGET-030) — While a change runs, the background of the window lies over it at 60% (decision).

### Exception Settings

- **THEMEDARK-640** (DEBUGRUN-064) — Columns of Exception Settings: Break When Thrown 933 px, Conditions 466 px
  (observed); Additional Actions 260 px (decision).
- **THEMEDARK-641** — Box of a row in a list with columns: 12 px (observed), 4 px before the text (decision), in the
  colors of THEMEDARK-206. A box for several things of which some are checked holds a filled light square (observed).
- **THEMEDARK-642** — Search box of Exception Settings: 776 px, narrower when there is less room (observed). The line for
  the name of a type is as tall as the toolbar, and its text box is 400 px wide (decision).

### Variables windows

- **THEMEDARK-700** (VARIABLES-002) — Columns of Locals and Autos: Name 618 px (observed), Value 930 px, half of the width of the observed
  window (inferred), Type the rest.
- **THEMEDARK-701** (VARIABLES-006) — The value that changed keeps the color of THEMEDARK-311 in a selected row (decision).
- **THEMEDARK-702** (VARIABLES-003) — Toolbar: search box 222 px, box of the search depth 40 px (observed).
- **THEMEDARK-703** (VARIABLES-123) — Quick Watch: 988 × 595 px, content 23 px from the edges; buttons 100 × 26 px, 10 px between those one below the other, 20 px between the box and them; columns Name 313 px and Value 457 px,
  Type the rest (observed). At least 560 × 320 px (decision).

### Immediate window

- **THEMEDARK-780** (IMMEDIATE-002, IMMEDIATE-026) — Lines 15 px high, the text 3 px from the left edge (observed). Fill,
  text and selection as in the Output window, THEMEDARK-210; the remark behind an agent's input in the dimmer text color
  of lists, one column behind the input (decision).

### Call Stack

- **THEMEDARK-720** (DEBUGRUN-041) — The call of another current frame has black text on the fill #71928E of THEMEDARK-312
  (observed). Its bent arrow is #5FB878 with a border #D5E5D8, a drawing of our own (decision).
- **THEMEDARK-721** (DEBUGRUN-110, DEBUGRUN-111) — Columns of Call Stack: marks 17 px (observed), Name what the others
  leave, Language 120 px (decision). Its search box is 222 px wide (observed).
- **THEMEDARK-723** (DEBUGRUN-167) — The next statement in another program or thread than before: fill #AFA380 (observed), the
  text and the arrow of THEMEDARK-312; the mark at the arrow is a disc #4AA3F0 with an edge #1E1E1E (decision).
- **THEMEDARK-724** (PROCESSES-003) — Columns of Processes: mark 20 px and State 75 px (observed), Name 160 px, ID 56 px, Debugging
  and Connection 90 px each, and Path what the others leave (decision).
- **THEMEDARK-725** (DEBUGRUN-011) — The boxes on the second row of the toolbar: Process and Thread 200 px, Stack Frame 240 px (observed).
- **THEMEDARK-722** (DEBUGRUN-119, VARIABLES-089) — Column headings that are dimmed while the program runs, with their sort
  mark, have the faded text of lists, THEMEDARK-420: in the captures they have the color of the dimmed rows (observed).

### Exception window

- **THEMEDARK-760** (DEBUGRUN-061) — Fill #1F1F1F and border #707070 of 1 px (measured on the captures), text and links as in
  dialogs. 414 px wide at first (observed), at least 240 × 80 px (decision); 9 px of room at its sides (observed).
- **THEMEDARK-761** (DEBUGRUN-060, DEBUGRUN-061) — The round mark stands 14 px behind the line (observed). The tip of the
  window is 12 px high (observed) and as wide (decision), in the colors of the window, whose border is open there. The left
  edge of the window is 11 px left of the round mark (observed).
- **THEMEDARK-762** (DEBUGRUN-061, DEBUGRUN-062) — At most 160 px of text are in view before it scrolls (decision). The corner
  that changes the size is 12 px wide and high (decision), and so are check boxes (observed).

### Diagnostic Tools

Measured by the observer on 2026-12-25; the table in `specs/debugger/diagnostic-tools.md` says how. THEMEDARK-741 to
THEMEDARK-759 are kept for this window and not used yet.

- **THEMEDARK-730** — Ruler (DIAGTOOLS-022): 24 px high, lines above and below #555555; marks #474747, the short ones
  5 px high and the longer ones 9 px; a label 2 px at the right of its line.
- **THEMEDARK-731** — Handles of the selection (DIAGTOOLS-030): 5 px wide, #F1F1F1.
- **THEMEDARK-732** — Cover outside the selection (DIAGTOOLS-031): #C7C7C7 at 50% opacity.
- **THEMEDARK-733** — Graphs of memory and processor (DIAGTOOLS-040): 70 px high with a border of 1 px #555555, 37 px of
  room at each side for the numbers, headings 25 px high. Grid lines #333337, over the filled area #5E8295.
- **THEMEDARK-734** — Filled area #577B8C, the line on it and its dots #70A4BD (DIAGTOOLS-041, DIAGTOOLS-047): the dot
  under the pointer 7 px, that of the legend 12 px, that of a single value 5 px (decision).
- **THEMEDARK-735** — Mark of a garbage collection (DIAGTOOLS-043): #FCCB58, 6 px wide at the top, narrower below, 10 px
  high.
- **THEMEDARK-736** — Track Events (DIAGTOOLS-050): 23 px high with its border, bars 14 px high, #717171.
- **THEMEDARK-737** — Colored edge of a bar (DIAGTOOLS-051): 3 px, 5 px under the pointer; Break All #117AD1, a step
  #FCB714, a breakpoint and an exception #BF3F00.
- **THEMEDARK-738** — Line under the pointer (DIAGTOOLS-047): 1 px #707070. The box beside it has the colors of
  THEMEDARK-340.
- **THEMEDARK-739** — Splitter between the graphs and the tabs (DIAGTOOLS-011): 4 px, #424242, with a line of 1 px
  #555555 above it.
- **THEMEDARK-740** — Sizes of the window: information 28 px high, headings of Summary 23 px and its links 29 px
  (DIAGTOOLS-016, DIAGTOOLS-060). Rows of Events 19 px. The graphs have half of the height that they share with the tabs
  until the splitter is dragged (decision). Columns of Events: the mark 24 px, Event 180 px, Time 70 px, Duration 75 px, Thread
  70 px; search box 200 px (decisions).

### Containers window

Observed in the operator's captures of 2026-12-22 (CONTAINERS-003, CONTAINERS-004). THEMEDARK-508 to THEMEDARK-539 are
kept for this feature and not used yet.

- **THEMEDARK-500** — Left pane of the Containers window (CONTAINERS-003): 238 px wide, then a line of 1 px in the
  color of a tool window's border, #3D3D3D (THEMEDARK-002).
- **THEMEDARK-501** — Frame around the selected tab of a tab strip inside a tool window (CONTAINERS-004): #999999,
  1 px. The other tabs have no frame and no fill.
- **THEMEDARK-502** — Tab of a tab strip inside a tool window: 23 px high with its frame; its text stands 6 px from
  the frame at each side.
- **THEMEDARK-503** — Text of such a tab: #FAFAFA while it is selected, #B2B2B2 otherwise, the colors of
  THEMEDARK-019.
- **THEMEDARK-504** — Columns of Environment and Labels (CONTAINERS-046): Name 240 px (decision, not observed).
- **THEMEDARK-505** — Columns of Ports: 120 px each (decision, not observed).
- **THEMEDARK-506** — Columns of Volumes: Type 80 px, Source and Destination 280 px each, Permissions 100 px
  (decision, not observed).
- **THEMEDARK-507** — Columns of Layers: # 40 px, Size 80 px (decision, not observed).

### Windows slid into view

Observed in the captures of 2026-12-23 (DOCK-060, answers 21 and 27 of `specs/shell/docking.md`). THEMEDARK-542 to
THEMEDARK-549 are kept for docking and not used yet.

- **THEMEDARK-540** — Splitter between docked panes (DOCK-019) and beside a window slid into view (DOCK-060): the frame
  background, #1F1F1F (THEMEDARK-036), and #0F0F0F while the button is held on it.
- **THEMEDARK-541** — Line that follows the pointer while such a splitter is dragged: black at 50% opacity, which gives
  #0F0F0F over the editor's background (THEMEDARK-046). That it lets text show through was seen beside a window slid into
  view only; between docked panes it is the same (decision). Beside a window slid into view at the left edge it is black
  at 25%, which gives #171717.

### Unnecessary code

- **THEMEDARK-550** — Faded text of unnecessary code (SYNTAX-085, SYNTAX-090): 67% opaque, whatever its color (decision,
  2026-12-24, from the measured colors).

### Sticky scroll

- **THEMEDARK-560** — Line below the sticky lines (STICKY-010): #3D3D3D, 1 px thick, inside the lower edge of the last of
  them (decision, not observed).

### Brackets that belong together

- **THEMEDARK-562** — Mark behind the bracket at the caret and its partner (BRACKET-013): #4B4B4B, border #8C8C8C, 1 px. That
  it is a gray box is documented; the values are our own. Brackets in the color of punctuation can be read well on it.
- **THEMEDARK-563** — Brackets by their level (BRACKET-020), from the outermost on: #FFC83D, #E060FF, #7CE03A and #00D7FF, then
  the same again. Our own choice: strong colors, while those of code are pale, so that none looks like a kind of code.

### Overwriting

- **THEMEDARK-580** — Caret over the character that typing replaces (OVERWRITE-020): the color of the caret
  (THEMEDARK-057) at 45% opacity, so that the character stays readable through it (decision, 2026-12-24).

### Invisible characters

- **THEMEDARK-595** — Dots and arrows of visible white space (INVISCHAR-001): #5A5A5A, darker than comments and line
  numbers, so that code stays in front (decision, 2026-12-24).
- **THEMEDARK-596** — Code and box of a placeholder for a character that cannot be seen (INVISCHAR-011): #D7A65A, a color
  no kind of code has, so that it stands out (decision, 2026-12-24).

### Errors, warnings and messages in the text

The wavy lines of DIAG-024. The lines under errors and warnings have colors of their own, not those of the severity glyphs
(THEMEDARK-216), as observed; the line under a message has the color of its glyph until it is observed (decision).

- **THEMEDARK-590** — Line under an error: #FB3E37 (observed 2026-12-25).
- **THEMEDARK-591** — Line under a warning: #95DA7C (observed 2026-12-25).
- **THEMEDARK-592** — Line under a message: #51B4FF.
- **THEMEDARK-593** — Mark of a message in the vertical scroll bar (DIAG-060): #A5A5A5 (observed 2026-12-28). The marks of errors
  and warnings have the colors of their lines, from which the observed ones differ by one step.

## Measurements

| Item | Value | How measured |
|---|---|---|
| All colors above | as listed | single-pixel samples of the operator's PNG captures |
| Capital letter height, menu and tree text | 9 px | glyph rows; suggests a 9-point UI font at 100% scaling, unconfirmed |
| Code coloring, THEMEDARK-066 to THEMEDARK-091 | as listed | most common color inside each token's glyphs at 200% zoom, our own captures; spot checks at 400% |
| Selection fill behind colored code | #264F78, as THEMEDARK-056 | same method, our own capture of a selection over colored code |
| Completion list, THEMEDARK-092 to THEMEDARK-102 | as listed | pixel runs for fills and lines, per-channel maximum for text, most common pixels for icons, our own captures at 100% |
| Toolbar states and navigation glyphs, THEMEDARK-103 to THEMEDARK-107 | as listed | pixel runs for fills and lines, fully covered glyph pixels for the blue, darkest sample for tooltip text, operator's captures |
| File command glyphs, THEMEDARK-110 to THEMEDARK-113 | as listed | fully covered glyph pixels, operator's captures |
| Solution Explorer search, THEMEDARK-114 to THEMEDARK-122 | as listed | pixel runs for fills and lines, per-channel maximum for text, our own captures |
| Home glyph, THEMEDARK-123 | as listed | pixel samples of the glyph, our own captures |
| Undo and Redo, THEMEDARK-140, THEMEDARK-141 and THEMEDARK-144 | as listed | most common color of the fully covered glyph pixels, operator's captures |
| Git, THEMEDARK-160 to THEMEDARK-185 | as listed | pixel runs for fills and lines, brightest sample for text, most common glyph pixels for icons, operator's captures; most common pixels of published screenshots where marked |
| Build system, THEMEDARK-200 to THEMEDARK-203, THEMEDARK-210 and THEMEDARK-211 | as listed | pixel runs for fills and lines, fully covered glyph pixels, operator's captures; most common pixels of published screenshots where marked |
| Build system, the other values up to THEMEDARK-219 | as listed | not measured; taken from the controls they name |
| Output coloring, THEMEDARK-220 to THEMEDARK-222 | as listed | not measured; contrast calculated with the formula for web pages (WCAG 2) |
| Options window, THEMEDARK-240 to THEMEDARK-248 | as listed | not measured; taken from the controls they name, THEMEDARK-248 decided |
| File operations, THEMEDARK-280 to THEMEDARK-283 | as listed | THEMEDARK-280 and THEMEDARK-281: pixels of our own captures; the others taken from the controls they name |
| Document tab colors, THEMEDARK-290 | as listed | teal: pixel runs, operator's captures; the others: center pixel of each swatch in a published screenshot |
| Document tabs and the tab list under the pointer, the additions of 2026-12-24 to THEMEDARK-038, THEMEDARK-063 and THEMEDARK-064 | as listed | the observer's captures of 2026-12-23 (see the open questions of `specs/shell/document-well.md`); the label under the pointer was seen, not measured |
| Change marks, THEMEDARK-291 | as listed | blue and dark stripes: pixel columns, operator's capture; green #107C10 and red #DF6262: pixel runs of the operator's capture of the product, 2026-12-21 |
| Search box in the editor, THEMEDARK-324 to THEMEDARK-327 | as listed | pixel runs, operator's captures; the opacity of THEMEDARK-324 calculated from the two values, which agree in all three channels |
| Area that a search is limited to, THEMEDARK-328 | as listed | pixel runs, operator's capture; the opacity is calculated from a second capture, where the fill lies over the frame of the current line. The border lies between pixels in most places; the value is that of a fully covered pixel |
| Marks of a symbol and of a selected text, THEMEDARK-329 to THEMEDARK-332 | as listed | pixel runs, operator's captures; the borders are approximate; the opacity of THEMEDARK-331 calculated from its look on two backgrounds |
| Box about a symbol, THEMEDARK-333 | as listed | pixel runs, operator's captures; the space above and below the lines calculated from the height of a box |
| Search box and Project column of the results of Go To Implementation, THEMEDARK-339 | as listed | pixel runs along rows, operator's capture |
| Groups, guide and code in a list, THEMEDARK-336 to THEMEDARK-338 | as listed | pixel runs along rows and columns, operator's capture; the expander's box is placed so that the triangle of our own icon stands where the captured one does |
| Code coverage, THEMEDARK-260 to THEMEDARK-262 | as listed | #108718 and #FFA500: pixels of the margin bars in a published picture; the others not measured |
| Dark tooltip and the boxes of the options pages, THEMEDARK-340 and THEMEDARK-341 | as listed | not measured; taken from the controls they name |
| Peek view, THEMEDARK-400 to THEMEDARK-405 | as listed | pixel runs and pixel rows of the operator's three captures of 2026-12-22, which agree; the ring of a dot is between 1 and 2 px wide |
| Task List, THEMEDARK-480 and THEMEDARK-481 | as listed | sizes: pixel rows of the operator's capture of 2026-12-22; glyphs: captures of 2026-12-23; the other colors not measured, taken from the controls they name |
| Containers window, THEMEDARK-500 to THEMEDARK-503 | as listed | pixel runs along rows and columns and the brightest pixel of the glyphs, operator's capture of 2026-12-22 |
| Containers window, THEMEDARK-504 to THEMEDARK-507 | as listed | not measured; decisions |
| Exception Settings, THEMEDARK-640 to THEMEDARK-642 | as listed | pixel columns, operator's captures of 2026-12-24 |
| Immediate window, THEMEDARK-780 | as listed | pixel rows and columns of the observer's captures of 2026-12-25, but for what is marked as a decision |
| Diagnostic Tools, THEMEDARK-730 to THEMEDARK-740 | as listed | pixel rows and columns of the observer's captures of 2026-12-25, but for what is marked as a decision |
| Call Stack, THEMEDARK-720 and THEMEDARK-721 | as listed | pixel columns, the observer's captures of 2026-12-23 |
| Windows slid into view, THEMEDARK-540 and THEMEDARK-541 | as listed | pixel runs, the observer's captures of 2026-12-23; the opacities calculated |
| Sticky scroll, THEMEDARK-560 | as listed | not measured; decision |
| Faded text, THEMEDARK-550 | as listed | calculated: the one opacity over the editor's background that comes nearest to the five measured pairs of SYNTAX-085; no opacity gives them exactly, and single channels differ by up to 13 |
| Brackets that belong together, THEMEDARK-562 and THEMEDARK-563 | as listed | not measured; decisions, checked by the contrast formula for web pages (WCAG 2) |
| Caret while overwriting, THEMEDARK-580 | as listed | not measured; decision |
| Invisible characters, THEMEDARK-595 and THEMEDARK-596 | as listed | not measured; decisions |
| Lines under errors and warnings, THEMEDARK-590 and THEMEDARK-591 | as listed | measured in captures of 2026-12-25 |
| Line under messages, THEMEDARK-592 | as listed | not measured: decided |
| Mark of messages in the scroll bar, THEMEDARK-593 | as listed | measured in captures of 2026-12-28 |

## Edge cases

- Hover, pressed, focused and selected states are not yet measured (see open questions).

## Out of scope

- Light, Blue and Blue (extra contrast) themes, and high-contrast modes (backlog).
- Code coloring for languages other than C#.

## Open questions

1. Please capture the hover and pressed states of a toolbar button, a menu item, a tree row and a tab, so their colors
   can be measured. *Partly answered (2026-12-18):* a toolbar button under the pointer and with its drop-down open,
   THEMEDARK-103 and THEMEDARK-104; (2026-12-23) a toolbar button held down with the mouse and a checked one under the
   pointer, THEMEDARK-124 and THEMEDARK-125.
2. Answered (2026-12-18): THEMEDARK-016 with focus, THEMEDARK-122 without.
3. Answered (2026-12-18): THEMEDARK-114 to THEMEDARK-116.
4. Please give the UI font name and size (Tools > Options shows the environment font; the OS shows the system font),
   since the font name cannot be measured from a capture. Rustide will bundle an OFL font and use the OS font when
   present (AGENTS.md rule 18).
5. Answered by the main window capture: see THEMEDARK-036 to THEMEDARK-049. (The menu row highlight is now measured
   too, THEMEDARK-041 and THEMEDARK-048.)
6. Display scaling: the main window capture is 1920 × 1040, a maximized window on a 1920 × 1080 screen with a 40 px
   taskbar, which points to 100% (inferred, not confirmed).
7. Which color has the square where the vertical and the horizontal scroll bar meet, in the editor and in the Solution
   Explorer?
   **Observed 2026-12-29** (100% display scale; captures in `plan/inspiration/observer-2026-12-29/`):
   - **Solution Explorer: #666666,** plain, 17 × 17 px, so as wide as the vertical bar and as high as the horizontal
     one, and lighter than the tracks (#2E2E2E) and the thumbs (#4D4D4D). Both bars end with their arrows before it
     (2026-12-29-23-10-49.png). With only one bar there is no square and that bar goes to the end
     (2026-12-29-23-10-35.png). THEMEDARK-126 says so since 2026-12-30.
   - **Editor: there is no such square.** The horizontal bar is a part of the bottom bar and ends before the items at
     its right end; below the vertical bar the bottom bar goes on, in #2E2E2E, with the line ending in it
     (2026-12-29-23-10-08.png, a file with word wrap, whose horizontal bar has no thumb).
