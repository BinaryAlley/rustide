# Solution Explorer tree

Observed in: Visual Studio 2022 (version not recorded), Windows, Dark theme as captured
Observer: agent session, 2026-12-17; revised by an agent session, 2026-12-18, from the capture of the options page and
the operator's decision on the defaults (SETREE-033, SETREE-034)
Sources: operator-provided captures of the product (not kept in the repository);
https://learn.microsoft.com/en-us/visualstudio/ide/use-solution-explorer ;
https://learn.microsoft.com/en-us/visualstudio/ide/default-keyboard-shortcuts-in-visual-studio

## Summary

Solution Explorer is the tool window that shows the open solution as a tree: the solution at the root, then solution
folders, projects, the folders and files of each project, and the dependency groups of each project. A user keeps it
open all the time to find files, see how the solution is organized and start file and project commands from its
context menus. This spec covers the window's layout, the tree's rows, node kinds, icons, order and selection look.
The toolbar, search box, context menus and file nesting have their own specs in this folder.

Examples in this spec use a neutral solution: `SampleSolution` with a web project `Sample.App`, a class library
`Sample.Library` and a test project `Sample.Library.Tests`, folders `Models` and `Services`, and a file `Customer.cs`.

## Requirements

### Window

- **SETREE-001** — The tool window's title is "Solution Explorer".
- **SETREE-002** — By default the window is docked as a pane at the upper right of the main window (public
  documentation).
- **SETREE-003** — **View > Solution Explorer** and the shortcut Ctrl+Alt+L show the window when it is hidden
  (public documentation).
- **SETREE-004** — From top to bottom the window shows: its title bar (see `specs/shell/docking.md`), the toolbar
  (see `toolbar.md`), the search box (see `search.md`), then the tree, which fills the rest of the window.
- **SETREE-005** — The tree's background is the same color as the toolbar and title bar background (see
  Measurements); there are no grid lines and no alternating row colors.

### Rows

- **SETREE-006** — Every node is one row of the same height. A row shows, from left to right: indentation for its
  depth, an expand chevron slot, a status glyph slot, the node's icon, a small gap, and the node's text.
- **SETREE-007** — Each level of depth indents the row by the same fixed step (see Measurements).
- **SETREE-008** — Rows at the same depth start their icon and text at the same horizontal position, whether or not
  the row shows a chevron or a status glyph. The chevron and status glyph slots are reserved even when empty.
- **SETREE-009** — A node that has children shows a chevron. A collapsed node's chevron is a hollow (outlined)
  triangle pointing right. An expanded node's chevron is a filled triangle pointing down and to the right.
- **SETREE-010** — A node with no children shows no chevron, only the empty slot.
- **SETREE-011** — The root row (the solution) shows no chevron. Its children start one indentation step to the
  right of it.
- **SETREE-012** — Node text is drawn in the regular UI font, in near-white. The solution row's text is bold.
- **SETREE-013** — Text that does not fit is cut off at the right edge of the tree, with no ellipsis.
- **SETREE-014** — When the rows are taller than the tree, a vertical scroll bar appears at the right edge of the tree.
  It has an arrow button at each end (a small filled triangle pointing up or down), a track and a thumb whose length
  is proportional to the visible fraction of the rows.

### Root node

- **SETREE-015** — The root row is the solution. Its text is `Solution '<solution name>' (<n> of <m> projects)`, for
  example `Solution 'SampleSolution' (3 of 3 projects)`. The solution name is the solution file's name without its
  extension. (What `n` counts is an open question.)
- **SETREE-016** — The root row's icon is the solution icon (see Icons).

### Node kinds and their text

- **SETREE-017** — A solution folder shows its name and the folder icon. Solution folders can contain projects, other
  solution folders and files.
- **SETREE-018** — A project shows its name without the project file's extension, and an icon that depends on the
  kind of project (see Icons): class library, web application, test project.
- **SETREE-019** — A folder inside a project shows its name and the folder icon.
- **SETREE-020** — A folder icon looks the same whether the folder is expanded or collapsed. This holds for solution
  folders and for project folders.
- **SETREE-021** — A file shows its full file name, including its extension, and an icon that depends on its type
  (see Icons).
- **SETREE-022** — A .NET SDK-style project shows a **Dependencies** node as its first child (after any nodes listed as
  out of scope below). Its children are groups, in this order where present: **Analyzers**, **Frameworks**,
  **Packages**, **Projects**.
- **SETREE-023** — The **Projects** group lists each project the project references, by project name, each with the
  project reference icon. The referenced projects are listed alphabetically.
- **SETREE-024** — A project shows a **Properties** node, with the properties folder icon (a folder with a wrench),
  directly after **Dependencies**. It expands to the files the project keeps in its properties folder.
- **SETREE-025** — A web project shows a **wwwroot** node, with a globe icon, directly after **Properties** and before
  the project's other folders.
- **SETREE-026** — A file that has dependent (nested) files shows a chevron and expands to them. The nested files
  appear one indentation step deeper than the file they belong to. Which files nest under which is set by file
  nesting (see `file-nesting.md`).

### Order

- **SETREE-027** — Under the solution, solution folders come first, then projects. Each group is in alphabetical
  order, ignoring case (for example `build`, `docs`, `Solution Items`, `src`).
- **SETREE-028** — Under a project, the special nodes come first in this order: **Dependencies**, **Properties**,
  **wwwroot** (where present). Then the project's folders in alphabetical order, then its files in alphabetical order.
- **SETREE-029** — Under a folder, subfolders come first, then files, each group in alphabetical order ignoring case.
  For example, in a folder holding `Models/`, `Services/`, `Customer.cs` and `appsettings.json`, the order is
  `Models`, `Services`, `appsettings.json`, `Customer.cs`.

### Status glyphs

- **SETREE-030** — The status glyph slot sits between the chevron slot and the icon. In the captures it holds one of
  four small glyphs: a blue padlock, a red check mark, a green plus sign, or a red disc with a dark bar across it. The
  solution row's glyph sits just left of the solution icon. (The glyphs come from source control, which is outside
  the milestone; see Out of scope.)

### Selection

- **SETREE-031** — The row a context menu was opened on is drawn with a gray fill spanning the full width of the tree
  and a lighter one-pixel border around it (see Measurements). (How selection looks in other situations is an open
  question.)
- **SETREE-032** — A selected row with no context menu open looks the same as the row of an open context menu
  (SETREE-031): the same gray fill spanning the full width of the tree, the same lighter one-pixel border, and the
  node's text in its usual near-white (see Measurements). Seen in one capture, on an expanded node at depth one with
  its children shown below it. That capture does not show whether the tree had keyboard focus; how a selected row looks
  without keyboard focus is an open question.
- **SETREE-033** — **Keys and double click.** While the tree has the keyboard focus, Up Arrow and Down Arrow select the
  row above or below and scroll it into view, stopping at the first and the last row (Down Arrow observed in the
  searched tree, SESEARCH-024, which behaves like the full tree by SESEARCH-026; the rest inferred). Enter, and a double
  click on a row, do this:

  | Node | Enter or double click |
  |---|---|
  | File | opens it in its editor, which gets the focus (observed, SESEARCH-021 and SESEARCH-050) |
  | Project | opens its project file (SETREE-034) |
  | Any other node with children | expands or collapses it (Enter on a folder observed, SESEARCH-021; the rest inferred) |
  | The solution, and a node without children | nothing (inferred) |

  The other keys are open question 6.
- **SETREE-034** — **Opening project files.** Enter and a double click on a project open its project file as text in the
  editor, which gets the focus, exactly as "Edit Project File" in its context menu does (SECTX-012) (capture: the
  options page has "Open project files with double-click or the Enter key when supported", on).
  - It is the setting `solution-explorer.open-project-files-with-enter-or-double-click`, on by default (operator,
    2026-12-18), which agents may change. Off, both expand or collapse the project (inferred).
  - **Expanding a project** is done with its chevron, and with the keyboard: Right Arrow expands the selected node, or
    goes to its first child if it is expanded; Left Arrow collapses it, or goes to its parent if it is collapsed or has
    no children. Both work on every node but the solution, which is always expanded, and with either value of the
    setting (decision, as in the options window's tree, OPTIONS-066). Opening the project file does not change whether
    the project is expanded.
  - "When supported": Rustide edits a project file while the project is loaded, so it works for every project, also for
    one that failed to load (decision). If the file is missing or cannot be opened, the message is that of opening any
    file (decision).
  - In the searched tree it is the same (SESEARCH-026). `solution-explorer.open` goes on to refuse nodes that are no
    files; a project's file is opened by `solution-explorer.edit-project-file` (decision).

## Icons

Rustide draws every icon itself (AGENTS.md rule 16). This table records the metaphor and dominant colors seen; the
drawings must be our own and visibly different in detail.

| Node | Metaphor and dominant colors |
|---|---|
| Solution | A small window outline (light gray) with a violet product emblem in its lower right corner. Our emblem must be our own, not the observed product's logo. |
| Solution folder, project folder | A folder with a tab at top left, closed; light gold outline, muted tan fill. The same icon when expanded. |
| Class library project (C#) | A light gray rectangular frame with a green "C#" mark inside. |
| Web application project | A window outline (light gray, with a title strip) with a blue globe over its lower left corner. |
| Test project | A window outline (light gray) with a green laboratory flask over its lower left corner. |
| Dependencies | Three small light gray boxes joined by connector lines, like a tiny dependency graph. |
| Analyzers group | A few short horizontal light gray lines with a small marker, like a checklist. |
| Frameworks group | A small light gray box with a dotted row inside. |
| Packages group | A cluster of round dots, light gray and white. |
| Projects group, project reference | A light gray window outline with a header strip. |
| Properties folder | The folder icon with a white wrench over its lower left corner. |
| wwwroot folder | A blue globe. |
| C# file | A green "C#" mark, no page outline. |
| C# file with a corner badge | The C# mark partly covered by a small page with an arrow at its lower left. Seen on one file in a Properties folder; meaning unknown (open question). |
| JSON file | A light gray page with a folded corner and curly braces on it. |
| YAML file inside a project | A light gray page with a folded corner and a brace-like mark. |
| Nested YAML file with arrow | A light gray page with a folded corner and a small blue arrow at its left. Meaning unknown (open question). |
| Image file (`.ico`) | A small picture glyph. |
| Chevron, collapsed | A hollow light gray triangle pointing right. |
| Chevron, expanded | A filled light gray triangle pointing down and right. |
| Status: padlock | A small blue padlock. |
| Status: check | A small red check mark. |
| Status: plus | A small green plus sign. |
| Status: disc | A small red disc with a dark horizontal bar. |

## Measurements

The display scaling of the captures is unknown (the image files carry the default 96 DPI tag, and menu capital letters
are 9 image pixels tall, which suggests 100% scaling, but this is not confirmed). All sizes are in image pixels, as
measured in the captures. Colors were sampled from single pixels of the PNG captures with a script (System.Drawing
GetPixel); text is drawn with subpixel antialiasing, so text colors are the brightest sampled value, not an exact
value.

| Item | Value | How measured |
|---|---|---|
| Row height | 19 px | distance between the same feature on consecutive rows, several captures |
| Indentation step per depth | 18 px | text start of parent and child rows |
| Icon box | 16 × 16 px | extent of drawn icons (folder drawn 14 × 12 inside it) |
| Text start relative to icon box | icon box ends about 6 px before the text | project row |
| Status glyph | about 6–9 px wide, centered about 28 px left of the text start | padlock and check rows |
| Chevron | about 6 px wide, centered about 39 px left of the text start | collapsed and expanded rows |
| Tree background, Dark | #1F1F1F | pixel sample |
| Node text, Dark | near-white, brightest sample #FAFAFA | brightest pixel of glyphs |
| Chevron, collapsed, Dark | #CBCBCB | pixel sample |
| Chevron, expanded, Dark | #D6D6D6 | pixel sample |
| Row with open context menu: fill, Dark | #3D3D3D | pixel sample |
| Row with open context menu: border, Dark | #707070, 1 px | pixel sample |
| Selected row, no context menu: fill, Dark | #3D3D3D, across the whole width of the capture | pixel sample along the row |
| Selected row, no context menu: border, Dark | #707070, 1 px (only the bottom edge is inside the capture) | pixel sample |
| Selected row, no context menu: text, Dark | brightest sample #FAFAFA, same as an unselected row | brightest pixel of glyphs |
| Scroll bar width | 17 px | track extent |
| Scroll bar track, Dark | #2E2E2E | pixel sample |
| Scroll bar thumb, Dark | #4D4D4D, 9 px wide, centered in the track | pixel sample |
| Scroll bar arrows, Dark | #999999 filled triangles | pixel sample |
| Folder icon, Dark | outline #FFDE91, fill #8F7E58 | pixel sample |
| C# mark | green, about #7EE07E | pixel sample |
| Project frame | light gray, about #B2B2B2 | pixel sample |
| Solution emblem | violet, about #6A41B1 | pixel sample |
| Globe, wwwroot and web project | blue, about #51B4FF | pixel sample |
| Status padlock | #55AAFF | pixel sample |
| Status check and disc | #F44B56 | pixel sample |
| Status plus | #73D073 | pixel sample |

## Edge cases

- A file with no children (for example a JSON file with nothing nested) shows no chevron (SETREE-010).
- A C# file shows a chevron in the captures, except one that has no code elements to show (see Out of scope and the
  open questions).
- Long names are cut at the tree's edge (SETREE-013).
- A project whose project file lies outside the folder of the solution file, so that the solution names it with a path
  that goes up (`../tests/...`), shows its folders and files like any other project (SETREE-019, SETREE-029; observed,
  the operator's side-by-side comparison of 2026-12-22).

## Out of scope

These appear in the captures but belong to features outside milestone 1 (see the roadmap's backlog). Only their
appearance is recorded here.

- **Code elements under C# files.** The product shows a collapsed chevron on most C# files, which expands to the
  types and members in the file. That needs the language host.
- **Source control status glyphs** (SETREE-030 records only their look and position).
- **A source-hosting integration node** at the top of the solution, above the solution folders, with the hosting
  service's logo. It lists workflow files with their own icon (a page with a red "YML" label). Rustide must not use
  that service's logo.
- **A connected services node** at the top of a web project, above **Dependencies**, with a blue cloud-like icon,
  listing configured services (one child seen: a secrets entry with a gold key icon and the text
  `<name>.json (Local)`).
- **Container orchestration project nodes** with a blue whale-like icon, and container build files with the same
  icon. Rustide must draw its own container metaphor and must not use the container vendor's logo.
- Selection behavior with the keyboard and mouse, expanding and collapsing behavior, type-to-select, and keeping
  expanded nodes between sessions: not shown in the captures (see open questions).

## Open questions

1. In `Solution '<name>' (<n> of <m> projects)`, what does `n` count: loaded projects, or projects shown? Please
   capture a solution with one unloaded project.
2. Does the root solution row ever show a chevron? Can the user collapse the root? Please try double-clicking it and
   pressing Left Arrow on it.
3. SETREE-032 records a selected row with no context menu, but its capture does not show where keyboard focus was.
   Please capture: a row selected with a click, so the tree has focus; the same row after clicking into the document
   area, so the tree has lost focus; and a hovered row with no selection. For comparison, a capture of another tool
   window's tree (the source control changes window), taken while that window's title bar was not highlighted, draws
   its selected row with a #383838 fill spanning the tree's width, no border and near-white text. Whether Solution
   Explorer's unfocused selection looks like that is not known. *Answered (2026-12-18), except for hover:* with focus the
   row looks as in SETREE-031; without it, it is filled #383838 with no border (THEMEDARK-122), like the other tree.
4. How does multiple selection look (Ctrl+click, Shift+click)?
5. Which mouse actions expand and collapse a node? *Answered (2026-12-18):* a click on the chevron always; a double
   click except on files, and on projects by default (SETREE-033, SETREE-034).
6. Keyboard (Right and Left Arrow are decided, SETREE-034): what do numpad `+`, numpad `-`, numpad `*`, Home, End, Page
   Up and Page Down do? Does typing letters jump to a matching row (type to select), and how long is the typing pause
   before it restarts?
7. Is there a horizontal scroll bar when names are wider than the tree, or is text only clipped?
8. Are expanded nodes and the scroll position restored when the solution is opened again?
9. How does the tree look with no solution open, and while a solution is loading?
10. How do unloaded projects and projects that failed to load look (icon, text suffix)?
11. Does a row show a tooltip on hover (for example the full path, or the full name when it is cut off)?
12. Do numbers in names sort naturally (`File2` before `File10`) or character by character? Please capture a folder
    with `Item1`, `Item2` and `Item10`.
13. Do files and folders that start with a dot, or with an underscore, sort before letters?
14. What does the corner badge on a C# file (a small page with an arrow) mean? Is it a file linked from outside the
    project folder?
15. What does the small blue arrow on a nested YAML file mean?
16. What do the four status glyphs mean (padlock, check, plus, disc)? Recorded only for later; source control is
    outside the milestone.
17. A C# file in a Properties folder shows no chevron while other C# files do. Until code elements are supported,
    should Rustide show no chevron on any C# file? (Operator decision.)
18. Does a classic (non-SDK-style) C# project show **References** instead of **Dependencies**? Please capture one.
19. Does the Dependencies node look different when a package fails to restore (warning glyph)?
