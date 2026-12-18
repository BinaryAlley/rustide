# Menu bar

Observed in: Visual Studio 2022 (version not recorded), Windows, Dark theme as captured
Observer: agent session, 2026-12-17
Sources: operator-provided captures of the product (not kept in the repository);
https://learn.microsoft.com/en-us/visualstudio/ide/default-keyboard-shortcuts-in-visual-studio;
https://learn.microsoft.com/en-us/visualstudio/ide/customizing-window-layouts-in-visual-studio

## Summary

The menu bar is the strip of top-level menus at the top of the main window (File, Edit, View and so on). Clicking a
menu name, or pressing Alt and its access key, opens a drop-down menu of commands; items with an arrow open a
submenu to the side. This spec records the strip, its item states, the File menu with its Open submenu, and the View
menu, exactly as captured. The View menu is where a user goes to show a tool window again after closing it, such as
Solution Explorer. Where the menu bar sits in the window is in [main-window.md](main-window.md). Context menus
elsewhere share the same drop-down look ([context-menu.md](context-menu.md)). How tool windows dock, close and come
back is in [docking.md](docking.md).

The File menu names the active document in some items; this spec writes it as Customer.cs.

## Requirements

### Strip

- **MENUBAR-001** — The strip shows these top-level menus, left to right: "File", "Edit", "View", "Git", "Project",
  "Build", "Debug", "Test", "Analyze", "Tools", "Extensions", "Window", "Help".
- **MENUBAR-002** — Each top-level item is its label with 10 px of space on each side; items sit directly next to each
  other with no gap or separator. The first item starts 34 px from the window's left edge in the capture, after the
  product logo. Rustide omits the logo from this row (MAINWIN-006), so its first item starts 6 px from the row's left
  edge, in line with the dock area (inferred).
- **MENUBAR-003** — Each top-level menu has an access key. When the strip is activated from the keyboard (Alt), the
  access key letter of every label is underlined with a 1 px line two rows below the baseline, and the first item
  ("File") is highlighted. The access keys are: File F, Edit E, View V, Git G, Project P, Build B, Debug D, Test s,
  Analyze n, Tools T, Extensions x, Window W, Help H. When a menu is opened with the mouse, no underlines are shown.
- **MENUBAR-004** — At rest, an item is just its label in light gray, with no box.
- **MENUBAR-005** — A highlighted item (keyboard focus, or under the mouse pointer; that hover looks the same is
  inferred) is drawn as a box 18 px tall, vertically centered on the label, as wide as the item: filled with a
  lighter gray, with a 1 px lighter border, and its label in near-white.
- **MENUBAR-006** — While an item's menu is open, the item's box takes the drop-down's own fill and border color. The
  box has a border on its top, left and right sides but none at the bottom: it flows straight into the drop-down,
  whose top border starts at the item's right edge. The label stays light gray.
- **MENUBAR-007** — While a menu is open, moving the pointer to another top-level item closes the open menu and opens
  that item's menu (inferred; standard menu bar behavior). Clicking the open item again, pressing Esc, or clicking
  outside closes it (inferred).

### Drop-down menu

- **MENUBAR-008** — The drop-down opens directly below its top-level item, its left border aligned with the item's
  left edge, its top border on the item box's bottom row. It has the same fill, border and shadow as a context menu
  (THEMEDARK-020, THEMEDARK-021, THEMEDARK-025): a 4 px shadow along the right and bottom sides only.
- **MENUBAR-009** — Inside the border there are 2 px of space above the first row and below the last row. Each item row
  is 22 px tall.
- **MENUBAR-010** — Each row has, left to right: an icon column 30 px wide with an optional 16 px icon centered in it;
  the label, starting 4 px after the icon column; the shortcut text, all shortcuts starting at the same x; and, for
  items that open a submenu, a submenu arrow near the right edge.
- **MENUBAR-011** — The shortcut column starts 38 px after the end of the longest label in the menu. The menu's right
  border is 20 px after the end of the longest shortcut text. So the menu's width follows its content: 315 px for
  the File menu and 280 px for the Open submenu in the capture.
- **MENUBAR-012** — The submenu arrow is a filled triangle pointing right, 4 px wide and 7 px tall, vertically centered
  in the row, its right edge 11 px inside the menu's right border. Items with a submenu show no shortcut text.
- **MENUBAR-013** — A separator is a slot 5 px tall with a 1 px line in its middle. The line starts at the end of the
  icon column (4 px before the labels) and ends 4 px before the right border; it does not cross the icon column.
- **MENUBAR-014** — A highlighted row (under the pointer, or the parent of the open submenu) is drawn as a box the full
  height of the row, inset 3 px from the menu's left and right borders, with a lighter fill and a 1 px lighter border
  (THEMEDARK-048). Its label and shortcut text turn near-white; the submenu arrow keeps its color.
- **MENUBAR-015** — Labels, shortcuts and arrows are light gray (THEMEDARK-023). Disabled items use the disabled text
  color (THEMEDARK-024); no item in the captured File menu is disabled.
- **MENUBAR-016** — Labels that open a dialog end with "...". Shortcut texts are written with "+" between keys, for
  example "Ctrl+Shift+S".

### Submenus

- **MENUBAR-017** — A submenu opens to the right of its parent row. Its top border is level with the top of the
  parent row's highlight box, so its first row sits 3 px lower than the parent row. Its left border lies 2 px inside
  the parent menu's right border, drawn over it.
- **MENUBAR-018** — The parent row stays highlighted while its submenu is open. In the capture the first submenu row
  is highlighted as well, the pointer being on it.
- **MENUBAR-019** — A submenu opens when the pointer rests on its parent row, or when the row is clicked (inferred:
  standard menu behavior; the delay was not observed).

### File menu

- **MENUBAR-020** — The File menu contains, in this order (icon described in brackets; "▸" marks a submenu arrow;
  "—" a separator):

  | Row | Label | Shortcut | Icon |
  |---|---|---|---|
  | 1 | New ▸ | | none |
  | 2 | Open ▸ | | none |
  | 3 | Clone Repository... | | arrow pointing down into a tray, gray with a blue arrow |
  | 4 | Start Window | | small window outline, light gray |
  | — | | | |
  | 5 | Add ▸ | | none |
  | — | | | |
  | 6 | Close | | none |
  | 7 | Close Solution | | window outline with a dark inner area, light gray |
  | — | | | |
  | 8 | Save Customer.cs | Ctrl+S | floppy disk, blue |
  | 9 | Save Customer.cs As... | | none |
  | 10 | Save All | Ctrl+Shift+S | two stacked floppy disks, blue |
  | — | | | |
  | 11 | Page Setup... | | page outline, gray |
  | 12 | Print... | Ctrl+P | printer, gray |
  | — | | | |
  | 13 | Account Settings... | | none |
  | — | | | |
  | 14 | Recent Files ▸ | | none |
  | 15 | Recent Projects and Solutions ▸ | | none |
  | — | | | |
  | 16 | Move Customer.cs into ▸ | | none |
  | — | | | |
  | 17 | Exit | Alt+F4 | none |

- **MENUBAR-021** — Items 8, 9 and 16 name the active document. With no document active, these items name nothing
  and are disabled (inferred). *Revised (2026-12-18):* item 8's label and when it is enabled are FILECMD-023 and
  FILECMD-025 in [file-commands.md](file-commands.md): it can also name an item selected in Solution Explorer, and reads
  "Save Selected Items" for several items or none. It is enabled for an unchanged active document too. Item 10, Save
  All, is enabled as FILECMD-031 says.
- **MENUBAR-022** — The Open submenu contains, in this order:

  | Row | Label | Shortcut | Icon |
  |---|---|---|---|
  | 1 | Project/Solution... | Ctrl+Shift+O | small window outline with a dark inner area, light gray |
  | 2 | Folder... | Ctrl+Shift+Alt+O | open folder, gold |
  | 3 | Workspace... | | open folder, gold |
  | 4 | Web Site... | Shift+Alt+O | globe, blue |
  | — | | | |
  | 5 | File... | Ctrl+O | open folder, gold |

- **MENUBAR-023** — Menu icons are Rustide's own drawings (AGENTS.md rule 16) in the colors of THEMEDARK-049; the
  descriptions above give the metaphor only.

### View menu

- **MENUBAR-024** — The View menu contains, in this order (same notation as MENUBAR-020; "(disabled)" marks a row
  drawn disabled in the capture). The capture was taken with the pointer on Solution Explorer, so that row is
  highlighted (MENUBAR-014). Labels in brackets stand for a product name that Rustide must not use (AGENTS.md rule 19;
  see open questions 2 and 3); the row's place and purpose are recorded instead.

  | Row | Label | Shortcut | Icon |
  |---|---|---|---|
  | 1 | Open | | curved arrow bending over to the right, blue (as Open in the Solution Explorer context menus) |
  | 2 | Open With... | | none |
  | — | | | |
  | 3 | Solution Explorer | Ctrl+W, S | small window outline, light gray, with the violet solution emblem in its lower right corner (as the Solution node icon) |
  | 4 | Git Changes | Ctrl+0, Ctrl+G | small window outline, light gray, with a red-orange diamond source control mark over its lower left corner |
  | 5 | Git Repository | Ctrl+0, Ctrl+R | small archive box outline, light gray, with the same red-orange diamond over its lower left corner |
  | 6 | Team Explorer | Ctrl+\, Ctrl+M | two person outlines, one behind the other, gray |
  | 7 | Server Explorer | Ctrl+W, L | three stacked server units, light gray outlines, each with a small green light at the right |
  | 8 | [database object explorer: browses database servers and their objects] | Ctrl+\, Ctrl+S | a gray vertical bar beside three small violet boxes joined like a tree |
  | 9 | Test Explorer | Ctrl+E, T | a teal laboratory flask in front of a small window showing a green check and a red cross |
  | 10 | [assistant chat: opens the chat window of a third-party AI coding assistant] | Ctrl+\, C | round face with goggles, light gray (the assistant product's mark) |
  | — | | | |
  | 11 | Bookmark Window | Ctrl+W, B | small window outline with a bookmark ribbon hanging at its lower left, light gray |
  | 12 | Call Hierarchy | Ctrl+W, K | a telephone handset above a small triangle of dots, light gray |
  | 13 | Class View | Ctrl+W, C | a gold branching structure of small nodes, with a light gray round badge at its lower left |
  | 14 | Code Definition Window | Ctrl+W, D | small window outline, light gray, with blue angle brackets inside |
  | 15 | Object Browser | Ctrl+W, J | small window outline, light gray, with a gold branching connector over its lower left corner |
  | — | | | |
  | 16 | Error List | Ctrl+W, E | clipboard outline, light gray, with a red disc badge at its lower right |
  | 17 | Output | Ctrl+W, O | box outline, light gray, with a blue arrow pointing right out of it |
  | 18 | Task List | Ctrl+W, T | clipboard with gold text lines |
  | 19 | Toolbox | Ctrl+W, X | toolbox with a handle, red outline |
  | 20 | Notifications | Ctrl+\, Ctrl+N | bell, gold outline with a dark fill |
  | 21 | Terminal | Ctrl+` | small window outline, light gray, with a command prompt mark (">_") inside |
  | 22 | Find Results ▸ | | none |
  | 23 | Other Windows ▸ | | none |
  | — | | | |
  | 24 | Toolbars ▸ | | none |
  | 25 | Full Screen | Shift+Alt+Enter | four small arrows pointing out to the corners, near-white |
  | 26 | All Windows (disabled) | Shift+Alt+M | a stack of overlapping windows |
  | — | | | |
  | 27 | Navigate Backward | Ctrl+- | circle with an arrow pointing left, blue |
  | 28 | Navigate Forward (disabled) | Ctrl+Shift+- | circle with an arrow pointing right |
  | 29 | Next Task | | none |
  | 30 | Previous Task | | none |
  | — | | | |
  | 31 | Properties Window | Ctrl+W, P | wrench, diagonal, light gray (as Properties in the context menus) |
  | 32 | Property Pages (disabled) | Shift+F4 | none |

  In row 4 and row 5 the shortcut's first key is the digit zero, not the letter O. The View menu has the same row
  height, separators, padding, columns and highlight as the File menu (MENUBAR-009 to MENUBAR-014).
- **MENUBAR-025** — A disabled row draws its label and shortcut in the disabled text color (THEMEDARK-024), and its
  icon, if any, in a single dim gray instead of its colors: the blue arrow of Navigate Forward turns as dim as the
  gray stack of All Windows.
- **MENUBAR-026** — Each row from 3 to 21 and row 31 names one tool window. Choosing the row, or pressing its
  shortcut, shows that tool window, also after the user has closed it (public documentation; see DOCK-025).
- **MENUBAR-027** — Row 3, **Solution Explorer** (Ctrl+W, S), shows Solution Explorer. It is the way back to Solution
  Explorer after it has been closed with its close button, its window position menu or Shift+Esc (DOCK-025).

## Measurements

The captures are at the same scale as the main window capture (1920 × 1040, likely 100% display scaling, inferred);
sizes are image pixels. Colors are single-pixel samples (System.Drawing GetPixel).

| Item | Value | How measured |
|---|---|---|
| Top-level item padding | 10 px each side of the label | label extents against the highlight box |
| Top-level highlight box | x 34–71 for "File", y 7–24 (18 px) | pixel row and column |
| Label cap height | 9 px (y 11–19) | glyph rows |
| Access key underline | 1 px at y 21, under the letter only | pixel row |
| Label positions in the strip | File 44, Edit 82, View 122, Git 167, Project 202, Build 259, Debug 306, Test 361, Analyze 401, Tools 462, Extensions 509, Window 585, Help 649 (left edge of the text, x) | pixel extents |
| File drop-down | x 34–348, y 24–443 including the border (315 × 420 px) | pixel row and column |
| Shadow | 4 px right and bottom: #151515, #171717, #1A1A1A, #1D1D1D outward | pixel row and column |
| Padding above first and below last row | 2 px | pixel column |
| Row height | 22 px | row pitch |
| Separator slot | 5 px, line in the middle | row pitch around separators |
| Icon | 16 px box centered in a 30 px column, x 41–56 in the File menu | glyph extents |
| Label start | 35 px from the menu's left border (x 69 in File, x 381 in Open) | glyph extents |
| Shortcut column | x 263 in File, x 514 in Open; 38 px after the longest label | glyph extents |
| Right padding | 20 px from the end of the longest shortcut to the right border | glyph extents |
| Submenu arrow | 4 × 7 px, x 334–337, right edge 11 px inside the border | pixel columns |
| Separator line | from 31 px to 4 px inside the borders (x 65–344 in File) | pixel row |
| Row highlight box | inset 3 px from the side borders, full row height (x 37–345, y 49–70 for Open) | pixel row and column |
| Open submenu | x 346–625, y 49–169 including the border (280 × 121 px) | pixel row and column |
| Strip label, rest | brightest sample #D6D6D6 | pixel sample |
| Strip item highlighted | fill #3D3D3D, border #707070, label #FAFAFA | pixel sample |
| Strip item open | fill #2E2E2E, border #424242, label #D6D6D6 | pixel sample |
| Row highlighted | fill #3D3D3D, border #707070, label and shortcut #FAFAFA, arrow #D6D6D6 | pixel sample |
| View drop-down | 316 × 740 px including the border (separate capture, same scale assumed); 32 rows, 6 separators | pixel row and column; rows × 22 + separators × 5 + 2 × 2 padding + 2 border = 740 |
| View menu shortcut column | 40 px after the end of the longest label ("[database object explorer]" row), within a pixel or two of the File menu's 38 px given glyph edge sampling | glyph extents |
| Disabled row label and shortcut | brightest sample #5C5C5C (same as THEMEDARK-024) | pixel sample |
| Disabled row icon | brightest samples #5B5B5B (All Windows) and #4C4C4C (Navigate Forward), against #E4E4E4 for the enabled Full Screen icon and #5DB9FF for the enabled Navigate Backward icon | pixel sample |
| View menu separator line | #3D3D3D (THEMEDARK-022) | pixel sample |

## Edge cases

- A command Rustide does not support yet is shown disabled, never as a working item (AGENTS.md rule 30).
- A menu taller than the screen, or a submenu with no room on the right: not observed.
- Long document names in "Save Customer.cs" and "Move Customer.cs into": not observed; the menu widens to fit
  (follows from MENUBAR-011).
- View menu rows for tool windows Rustide does not have yet are shown disabled or marked unsupported, never as working
  items (AGENTS.md rule 30).
- Which View menu rows are disabled depends on context: in the capture All Windows, Navigate Forward and Property
  Pages were disabled; when each becomes enabled was not observed.

## Out of scope

- The contents of every other top-level menu and of the New, Add, Recent Files, Recent Projects and Solutions,
  Move into, Find Results, Other Windows and Toolbars submenus.
- What each File menu command does, and what each View menu command does beyond showing a tool window
  (MENUBAR-026).
- Menu customization.

Not visible in the captures: the other menus' contents; mouse hover on a top-level item while no menu is open;
access key underlines inside a drop-down; the View menu's submenus open.

## Open questions

1. The captured shortcuts (for example Ctrl+W, S for Solution Explorer and Ctrl+W, E for Error List) differ from the
   defaults that the public keyboard shortcut list gives for its General profile (Solution Explorer Ctrl+Alt+L,
   Error List Ctrl+\, E, Output Ctrl+Alt+O, Properties Window F4, Toolbox Ctrl+Alt+X, Class View Ctrl+Shift+C, Object
   Browser Ctrl+Alt+J, Server Explorer Ctrl+Alt+S, Call Hierarchy Ctrl+Alt+K, Bookmark Window Ctrl+K, Ctrl+W, Task
   List Ctrl+\, T, Code Definition Window Ctrl+\, D, Notifications Ctrl+W, N; Navigate Backward, Navigate Forward,
   Full Screen, All Windows, Property Pages, Test Explorer and rows 6 and 8 match). The same page says that in the C# profile Ctrl+W
   does not close a document, which fits the captured Ctrl+W chords. Answered by the operator (2026-12-17): Rustide
   uses the shortcuts the capture shows.
2. Row 10 is a third-party AI assistant's chat window; its label is a product name (rule 19). Does Rustide have a row
   here at all, and under which name (docs/feature-names.md)?
3. Row 8's label contains a database product name (rule 19). Row 6 ("Team Explorer") is the product's name for a
   team collaboration window and may be a product-specific name; rows 4, 5 and the "Git" menu use the name of the
   Git version control tool, which the strip already uses (MENUBAR-001). Please confirm which of these labels
   Rustide may use and record our names in docs/feature-names.md.
4. Please capture the Find Results, Other Windows and Toolbars submenus open.
5. The capture shows the View menu with a code document active. Which rows change with no solution or no document
   open (for example Open and Open With...)?

