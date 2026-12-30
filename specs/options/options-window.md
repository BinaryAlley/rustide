# Options window

Observed in: Visual Studio 2022 (version not recorded), Windows, Dark theme as captured
Observer: agent session, 2026-12-18
Sources: operator-provided captures of the product (not kept in the repository): the Tools menu, the options dialog in
three sizes, with all sections collapsed and with some expanded, and one or more captures of nearly every page, whose
contents are in the specs in [pages/](pages/). Public documentation, as of December 2026:
https://learn.microsoft.com/en-us/visualstudio/ide/general-environment-options-dialog-box,
https://learn.microsoft.com/en-us/visualstudio/ide/how-to-change-fonts-and-colors-in-visual-studio,
https://learn.microsoft.com/en-us/visualstudio/ide/personalizing-the-visual-studio-ide and
https://learn.microsoft.com/en-us/visualstudio/ide/default-keyboard-shortcuts-in-visual-studio; for saving and
cancelling, the page about an older version,
https://learn.microsoft.com/en-us/previous-versions/visualstudio/visual-studio-2017/ide/reference/options-dialog-box-visual-studio;
for the search box and resizing,
https://learn.microsoft.com/en-us/archive/blogs/zainnab/visual-studio-2013-preview-options-dialog-changes; for dialogs,
https://learn.microsoft.com/en-us/visualstudio/extensibility/ux-guidelines/application-patterns-for-visual-studio,
https://learn.microsoft.com/en-us/visualstudio/extensibility/ux-guidelines/layout-for-visual-studio and
https://learn.microsoft.com/en-us/visualstudio/extensibility/ux-guidelines/common-control-patterns-for-visual-studio.
The documentation of single pages is named in the specs of the pages.

## Summary

The options window is where a user changes how Rustide behaves. On the left is a tree of sections and pages with a
search box above it, on the right the settings of the selected page. OK keeps the changes of all pages, Cancel drops
them. This spec covers the window, its tree, the kinds of controls on its pages, and what a feature hands over to get a
page of its own. Each page has its own spec; the first is [mcp-page.md](mcp-page.md), the MCP section that decides what
AI agents may do. The settings themselves are stored as ADR 0004 says. Which settings belong to a feature is in
[settings-index.md](settings-index.md).

Each requirement names its **stage** in brackets after its id, and its source: **capture**, **public documentation**,
**operator**, **inferred** (a reading of the evidence that a capture or the operator should confirm) or **decision** (a
choice of this project).

## Stages

| Stage | Name | What the user can do after it |
|---|---|---|
| 1 | The window with MCP | open the window, see all sections, choose on the MCP pages what agents may do, change the settings that already work |
| 2 | Find and fill in | search, controls for choices from a list, numbers and texts, a size that outlasts a restart, settings changed by agents |
| 3 | Section by section | each further section, after its own spec; the window gets only the kinds of controls of OPTIONS-044 that a page needs |

## Requirements

### Opening and closing

- **OPTIONS-001** (stage 1) — **Tools > Options...** opens the window (capture). It is the last row of the Tools menu,
  has a gear icon and no shortcut (capture; the public list of shortcuts has none either). Where it stands in the menu
  is MENUBAR-033. The command is `tools.options`.
- **OPTIONS-002** (stage 1) — **At a given page.** The command takes an optional page, so that a menu row or link of a
  feature can open the window there, as Git > Settings does (public documentation). The page's section is then expanded
  and the page selected. An unknown page is refused with a message and no window opens (decision).
- **OPTIONS-003** (stage 1) — **Without a page** it opens at the page selected when it was last closed, as long as
  Rustide runs, and after a start at the first page, MCP > General (decision; what the product does is open question 4).
- **OPTIONS-004** (stage 1) — **Only one.** There is never a second options window. If the command runs while it is
  open, the window comes to the front and goes to the given page, if any; changes made so far stay (decision).
- **OPTIONS-005** (stage 1) — **Modal.** While it is open, the main window and all floating windows take no clicks or
  keys (public documentation for dialogs in general). Everything behind it goes on: documents are drawn, builds, Git
  operations and agents keep working (AGENTS.md rule 24; decision). An agent's command that would open another dialog,
  such as the save prompt, is refused with a message that says which window is open (decision). That holds for every
  dialog, also those of features, and a refused command leaves nothing of its dialog behind. A dialog that would open
  later for what an agent started, such as the one for the author of commits after Git refused a commit (GITBASE-043),
  does not open either: what the agent started ends as after Cancel in that dialog. The user's own dialogs, and those
  that Rustide opens by itself, open as always (decision, 2026-12-23).
- **OPTIONS-006** (stage 1) — When Rustide has to close while the window is open, for example because the computer shuts
  down, the window's changes are dropped as with Cancel (decision). A wish to close it that can wait, such as the close
  row of the taskbar button, closes nothing while the window is open and brings the window to the front, as with any
  dialog that waits for the user (decision, 2026-12-19).

### Look and size

- **OPTIONS-010** (stage 1) — **In the active theme.** The captured dialog is white because the product reuses an old
  dialog that ignores its theme. Rustide draws the window, its title bar and every control with theme tokens, and no
  surface of it is light in the Dark theme (operator; BUILDBASE-010 and BUILDBASE-011 apply). Colors: THEMEDARK-240 to
  THEMEDARK-246.
- **OPTIONS-011** (stage 1) — **Layout** (capture): a title bar with "Options" and a close button; at the left the
  search box and, right below it, the tree, which reaches down to just above the buttons; at the right the page area; at
  the bottom right "OK" and "Cancel". OK is the default button. The captured "?" button is left out, as in
  BUILDBASE-012. Sizes are under Measurements.
- **OPTIONS-012** (stage 1) — **Size and place.** The window opens centered over the main window (public documentation
  for dialogs). It can be resized at its edges and corners (public documentation; capture: several sizes, and a grip in
  the lower right corner). It has no minimize or maximize button (capture). At first it is 900 × 600 px, and never
  smaller than 640 × 420 px or larger than the screen's free area (decision).
- **OPTIONS-013** (stage 1) — **When resized**, the tree keeps its width and grows in height (capture: the same width in
  all sizes), the page area takes the rest, and the buttons stay in the corner (capture).
- **OPTIONS-014** (stages 1 and 2) — **The size is remembered** (public documentation for resizable dialogs), the place
  is not: until Rustide exits in stage 1, over a restart from stage 2 on. It is window layout, so it does not go into
  the settings file (ADR 0004; decision).
- **OPTIONS-015** (stage 1) — **A page taller than its area** has a scroll bar at its right, as tall as the search box
  and the tree together; tree, search box and buttons stay in place (capture). It is there only when needed (capture).
  Long texts wrap at the width of the area. Nothing is cut off at the smallest size (decision).

### The tree

- **OPTIONS-019** (stage 1) — **The product's sections are a reference, not a list to copy** (operator, 2026-12-18).
  What only makes sense with a Microsoft service, account or product is left out, such as the section for its coding
  assistant, since agents work through MCP. What is useful but tied to one vendor gets a general form and name, such as
  one section for the databases of all vendors. What belongs to C# and .NET stays. A section, group or page that is left
  out is not in the tree at all, not even in red. **What is planned is visible, what was decided against is absent**: a
  section, group or page that Rustide will only fill once something needs it stands in the tree from the start, in red,
  also while it does nothing and has no settings (operator, 2026-12-18). Which is which is said in the line "Proposal"
  of each page's spec ([pages/](pages/)); the result is OPTIONS-030 and OPTIONS-036.
- **OPTIONS-020** (stage 1) — **Sections, groups and pages.** The tree lists sections; inside them are pages and groups
  of pages, which can hold groups again (capture: up to three levels of groups, as in Text Editor > C# > Code Style >
  Formatting > Indentation). An entry with something inside shows a chevron. Pages and groups of one level start at the
  same place, the group's chevron standing before its name (capture). Rows are 18 px tall, without icons (capture).
- **OPTIONS-025** (stage 1) — **The selected row** is filled over the tree's whole width, up to the scroll bar
  (capture). It looks different with and without the keyboard focus in the tree (capture; the colors are ours,
  THEMEDARK-241).
- **OPTIONS-021** (stage 1) — **MCP comes first**, before Environment, and is expanded when the window opens for the
  first time (operator for the place). All other sections start collapsed (decision). Which ones are expanded is
  remembered like the page (OPTIONS-003).
- **OPTIONS-022** (stage 1) — **Selecting** a page shows it at the right. Selecting a section shows its first page,
  while the section stays the selected row (capture: Environment, Projects and Solutions, and Text Editor show their
  page General, as the public documentation describes these pages, and Source Control shows its first page). A group
  does the same with its first page (capture), which can be in a group inside it (inferred). A click on the chevron, or
  a double click on the row, expands and collapses without changing the page (inferred).
- **OPTIONS-023** (stage 1) — Going to another page keeps what was changed on the one before (public documentation: OK
  and Cancel apply to all pages).
- **OPTIONS-024** (stage 1) — When the rows do not fit, the tree has the scroll bar of other trees (capture for the
  scroll bar; SETREE-014). It is the same tree control as in the rest of Rustide (AGENTS.md rule 58).

### Sections to come

- **OPTIONS-030** (stage 1) — **The tree** holds these sections, in this order (operator for planning all sections, for
  the place of MCP and for what is left out; capture for the order of the rest). Each page is built in a round of its
  own, from its spec. ▸ marks a group; its pages follow in parentheses. Order, groups and pages are from the captures,
  the names are ours where OPTIONS-037 says so.

  | # | Section | Groups and pages, in their order | Specs |
  |---|---|---|---|
  | 1 | MCP | General, Dangerous Actions | [mcp-page.md](mcp-page.md) |
  | 2 | Environment | General, AutoRecover, Documents, Extensions, Find and Replace, Fonts and Colors, Import and Export Settings, International Settings, Keyboard, Preview Features, Product Updates, Security, Tabs and Windows, Task List, Terminal | [environment.md](pages/environment.md) |
  | 3 | Projects and Solutions | General, ASP.NET Core, Cloud Functions, Build And Run, Locations, SDK-Style Projects, Service Dependencies ▸ (General), VB Defaults, Web Package Management ▸ (External Web Tools, Package Restore), Web Projects | [projects-and-solutions.md](pages/projects-and-solutions.md) |
  | 4 | Source Control | Git Global Settings, Git Repository Settings ▸ (General, Remotes) | [source-control.md](pages/source-control.md) |
  | 5 | Text Editor | OPTIONS-034 | there |
  | 6 | Debugging | General, .NET Hot Reload, Value Views, Crashed Programs, Output Window, Symbols, XAML Hot Reload | [debugging.md](pages/debugging.md) |
  | 7 | Linux Debugging | General | [linux-debugging.md](pages/linux-debugging.md) |
  | 8 | Cloud | Accounts | [cloud.md](pages/cloud.md) |
  | 9 | Code Coverage | General, Editor Marks, Included Code, Report | [code-coverage.md](pages/code-coverage.md) |
  | 10 | Container Tools | General, Single Project, Containers Window, Compose | [container-tools.md](pages/container-tools.md) |
  | 11 | Cross Platform | Connection Manager, Logging and Diagnostics | [cross-platform.md](pages/cross-platform.md) |
  | 12 | Database Tools | General, Data Connections, Query and View Designers, Table and Database Designers ▸ (Table and Diagram Options, Column Options), SQL Editor ▸ (General, Query Execution ▸ (General, Advanced), Query Results ▸ (General, Results To Grid, Results To Text), Editor Tab and Status Bar), Data Compare | [database-tools.md](pages/database-tools.md), [database-server-tools.md](pages/database-server-tools.md) |
  | 13 | F# Tools | F# Interactive | [fsharp-tools.md](pages/fsharp-tools.md) |
  | 14 | NuGet Package Manager | General, Configuration Files, Package Sources, Package Source Mapping | [nuget-package-manager.md](pages/nuget-package-manager.md) |
  | 15 | Output Coloring | General | [output-coloring.md](pages/output-coloring.md) |
  | 16 | Test | General | [test.md](pages/test.md), [web-performance-test-tools.md](pages/web-performance-test-tools.md) |
  | 17 | Text Templating | General | [text-templating.md](pages/text-templating.md) |
  | 18 | Web Live Preview | General | [web-live-preview.md](pages/web-live-preview.md) |
  | 19 | Windows Forms Designer | General, Data UI Customization | [windows-forms-designer.md](pages/windows-forms-designer.md) |
  | 20 | XAML Designer | General | [xaml-designer.md](pages/xaml-designer.md) |

  All of this is confirmed (operator, 2026-12-18), in particular:
  - The database tools of all vendors are one section, red until Rustide has any. The pages of the product's second
    database section stand after those of the first.
  - Cloud, Cloud Functions and Service Dependencies are in general form, for any vendor, and red and empty
    (OPTIONS-031, OPTIONS-032) until something uses them.
  - Linux Debugging and Crashed Programs are red until Rustide can do it.

  Code Coverage and Output Coloring come from extensions in the product and are built-in features of Rustide (operator,
  2026-12-18). Their place is the one their names have in the alphabet, as for the sections around them (decision).

  A section with a single page, such as Test, still shows the page below it, as the product does (capture).

- **OPTIONS-034** (stage 1) — **Text Editor** holds these entries, in this order (capture; names as in OPTIONS-037):

  | Entry | Pages inside | Spec |
  |---|---|---|
  | General, Advanced, Code Cleanup, File Extension, Inlay Hints, Reference Hints | six pages | [text-editor.md](pages/text-editor.md) |
  | All Languages ▸ | General, Scroll Bars, Tabs | [text-editor.md](pages/text-editor.md) |
  | C# ▸ | General, Scroll Bars, Tabs, Advanced, Code Style ▸ (General, Formatting ▸ (General, Indentation, New Lines, Spacing, Wrapping), Naming), Completion List | [text-editor-csharp.md](pages/text-editor-csharp.md) |
  | CSS ▸ | General, Scroll Bars, Tabs, Advanced | [text-editor-css.md](pages/text-editor-css.md) |
  | Dockerfile ▸ | General, Scroll Bars, Tabs | [text-editor-dockerfile.md](pages/text-editor-dockerfile.md) |
  | F# ▸ | General, Scroll Bars, Tabs, Advanced, Code Fixes, Formatting, Completion List, Performance, Quick Info | [text-editor-fsharp.md](pages/text-editor-fsharp.md) |
  | HTML ▸ | General, Scroll Bars, Tabs, Advanced | [text-editor-html.md](pages/text-editor-html.md) |
  | JavaScript/TypeScript ▸ | General, Scroll Bars, Tabs, Advanced ▸ (General), Code Validation ▸ (JavaScript Errors), Formatting ▸ (General, New Lines, Spacing), Completion List ▸ (General), Language Service ▸ (General), Linting ▸ (General), Project ▸ (General) | [text-editor-javascript-typescript.md](pages/text-editor-javascript-typescript.md) |
  | JSON ▸ | General, Scroll Bars, Tabs, Advanced, Schema | [text-editor-json.md](pages/text-editor-json.md) |
  | LESS ▸ | General, Scroll Bars, Tabs, Advanced | [text-editor-less.md](pages/text-editor-less.md) |
  | Plain Text ▸ | General, Scroll Bars, Tabs | [text-editor-plain-text.md](pages/text-editor-plain-text.md) |
  | Razor (ASP.NET Core) ▸ | General, Scroll Bars, Tabs, Advanced | [text-editor-razor.md](pages/text-editor-razor.md) |
  | Rest ▸ | General, Scroll Bars, Tabs, Advanced | [text-editor-rest.md](pages/text-editor-rest.md) |
  | SCSS ▸ | General, Scroll Bars, Tabs, Advanced | [text-editor-scss.md](pages/text-editor-scss.md) |
  | SQL ▸ | General, Scroll Bars, Tabs, Completion List | [text-editor-sql.md](pages/text-editor-sql.md) |
  | Visual Basic ▸ | General, Scroll Bars, Tabs, Advanced, Code Style ▸ (General, Naming), Completion List | [text-editor-visual-basic.md](pages/text-editor-visual-basic.md), [text-editor-visual-basic-code-style.md](pages/text-editor-visual-basic-code-style.md) |
  | XAML ▸ | General, Scroll Bars, Tabs, Formatting ▸ (General, Spacing), Miscellaneous | [text-editor-xaml.md](pages/text-editor-xaml.md) |
  | XML ▸ | General, Scroll Bars, Tabs, Formatting, Miscellaneous | [text-editor-xml.md](pages/text-editor-xml.md) |
  | YAML ▸ | General | [text-editor-yaml.md](pages/text-editor-yaml.md) |

  There is one group SQL for all databases, and Visual Basic stays in the tree; both are red until Rustide serves these
  files (operator, 2026-12-18). Of the product's section for coding suggestions only the repeated edits stay
  (OPTSUGGEST-001; operator, 2026-12-18), as a group on Text Editor > C# > Advanced with the heading "Repeated Edit
  Suggestions" (decision).
- **OPTIONS-036** (stage 1) — **Left out of the tree** (OPTIONS-019; operator, 2026-12-18), each with the reason in its
  spec:
  - because they serve one vendor's account, service or product: Accounts in Environment
    ([environment.md](pages/environment.md)), Modernization in Projects and Solutions
    ([projects-and-solutions.md](pages/projects-and-solutions.md)), the section Work Items
    ([work-items.md](pages/work-items.md)), the section for a code hosting service, which only holds a coding assistant
    ([code-hosting.md](pages/code-hosting.md)), Coding Suggestions except its repeated edits
    ([coding-suggestions.md](pages/coding-suggestions.md)), C++ Dynamic Debugging in Debugging
    ([debugging.md](pages/debugging.md)), and the pages General, ANSI and Online Editing of the second database section
    ([database-server-tools.md](pages/database-server-tools.md));
  - because ASP.NET Web Forms exists only in the old .NET Framework: its group in Text Editor
    ([text-editor-asp-net-web-forms.md](pages/text-editor-asp-net-web-forms.md)) and the section Web Forms Designer
    ([web-forms-designer.md](pages/web-forms-designer.md));
  - because Git is the only system for source control: Plug-in Selection ([source-control.md](pages/source-control.md));
  - because three of its options fit on Test > General and the rest belongs to one kind of project: the section Web
    Performance Test Tools ([web-performance-test-tools.md](pages/web-performance-test-tools.md));
  - what installed extensions added, except the two that became built-in features: Code Coverage and Output Coloring
    (OPTIONS-030).
- **OPTIONS-037** (stage 1) — **Our own names** (AGENTS.md rule 19; decision): "Reference Hints" for the notes above the
  code, "Completion List" for the pages about completion, "SQL" for the two groups of SQL scripts, "Linux Debugging" for
  debugging .NET programs in the Linux system inside Windows, ".NET Hot Reload" (shorter, while there is no C++), "Value
  Views" for the views the debugger has of a type's values, "Crashed Programs" for debugging a program after it crashed,
  "Compose" for running several containers together, and "Repeated Edit Suggestions". Names of languages, file types,
  frameworks and open tools stay as they are, because they say what the page is about.
- **OPTIONS-035** (stage 1) — **Languages.** An entry of a language belongs to the feature that brings the language. A
  language that Rustide gets and OPTIONS-034 does not have, such as Rust or C++, is sorted in by name after All
  Languages (capture for the order; decision).
- **OPTIONS-031** (stage 1) — **Marked in red.** A page on which nothing works yet has its name in the not-implemented
  red (THEMEDARK-108), and so has a section or group in which no page works; the chevron takes the red too (operator;
  AGENTS.md rule 30, as NOTDONE-002). A page works when one of its settings, buttons or links does, and also
  when it only has texts (decision, 2026-12-19). A section or group that was announced without a page, such as one of an
  extension, has no chevron.
- **OPTIONS-032** (stage 1) — **Selecting a red entry** shows its name as a heading and one sentence: "These settings
  are not available in Rustide yet." There are no controls, not even disabled ones (decision). An
  entry that has no settings at all yet, such as Cloud, shows the same (OPTIONS-019). A red section shows this for
  itself, not for its first page.
- **OPTIONS-033** (stage 1) — **The red goes by itself** as soon as a feature registers the page with a setting that
  works (NOTDONE-005). On a page where some settings work and others do not yet, the labels of the others are red and
  their controls disabled (NOTDONE-004).

### Page contents

- **OPTIONS-040** (stage 1) — **All pages are drawn the same way** by the window, from what the feature hands over
  (OPTIONS-070). A page is a column of settings and groups. A group is a thin frame around its settings, with a heading
  in its top line or without one, and can hold further groups (capture: "Sticky scroll" inside "Settings"). Settings
  outside any group stand above, between or below the frames (capture). Where the product sets a heading with a line
  beside it instead of a frame (capture, Source Control and others), and where it uses a grid of names and values
  (OPTIONS-045), Rustide uses the frame, so that all pages look alike (decision). Controls and texts are the window's,
  so no feature draws its own (AGENTS.md rule 58; decision).
- **OPTIONS-041** (stages 1 and 2) — **The kinds of controls** the window starts with:

  | Kind | Stage | Look and behavior |
  |---|---|---|
  | Check box | 1 | box at the left, label at its right (capture). A click on the box or the label switches it, and so does Space while it has the focus (inferred). It never opens a window (public documentation) |
  | Dependent setting | 1 | indented below the one it depends on, and disabled, label included, while that one does not allow it; its value still shows (capture) |
  | Check box as a heading | 1 | a check box in the top line of a frame, in the heading's place; the settings in the frame depend on it (capture: "Track changes" with its tracking mode; that they are disabled while it is off is inferred) |
  | Text | 1 | one or more lines of information that cannot be changed (capture) |
  | Choice from a list | 2 | label at the left, a drop-down box at the right, or label above and the box below it (capture); wide enough for its longest entry (public documentation), also where the captured one is as wide as the page (decision). Built with the label at the left: OPTENV-024 |
  | Number | 2 | label at the left, a narrow box at the right (capture); the digits right-aligned (capture on one page; on another they are left-aligned, and Rustide has one kind, decision). Built: OPTENV-024 |
  | Text box | 2 | label at the left or above, a box for one line; for a folder or file with a "Browse..." button that opens the operating system's picker (public documentation). Built with the label at the left, buttons at the right and a line below it for what is wrong: OPTNUGET-015 |
  | Button | 1 | changes settings of its page or opens a question; what it changes waits for OK like any other change (decision) |
  | Link | 1 | opens something to read, such as a part of the manual (public documentation) |
  | Description | 1 | one to three sentences under a label, dimmer than the label (THEMEDARK-243; decision) |

  The kinds that some later page needs are in OPTIONS-044. There are no others: a page that seems to need one changes
  this spec first (AGENTS.md rule 58; decision).
- **OPTIONS-044** (stage: with the first page that needs it) — **Further kinds**, which together with OPTIONS-041 are
  enough for every page in the tree. Each is added to the window, for all pages, in the work on the first page that
  needs it, and not before (AGENTS.md rule 35; decision). "First needed by" is the first such page in the tree's order;
  if another one is built earlier, the kind comes with that one. Sizes are in the specs of the pages, under "New kinds
  of controls".

  | Kind | First needed by | Look and behavior |
  |---|---|---|
  | Number, with more | Environment > AutoRecover (OPTENV-003) | the number of OPTIONS-041 with two small arrow buttons above each other at its right end, which add and take away one step, as do Up and Down (capture for the arrows, the rest inferred); a unit after the box (capture); may be empty, where empty has a meaning the page names, first on Text Editor > F# > Quick Info (OPTFSHARP-009) |
  | Setting behind another | Environment > Security (OPTENV-013) | a drop-down or number box in the same row as the check box or radio button it depends on, right after the label; disabled while that is off (capture) |
  | Radio buttons | Environment > Tabs and Windows (OPTENV-014) | one choice of a few that are all visible: a label or group heading, below it a round button with a label for each; arrow keys move the choice (capture for the look, the keys inferred). With a number box behind one of them: Text Editor > Advanced (OPTEDITOR-002) |
  | List | Environment > Extensions (OPTENV-005) | OPTIONS-046 |
  | Color | Environment > Fonts and Colors (OPTENV-007) | a drop-down box whose entries show a small square in the color before its name, and a "Custom..." button (capture). Where a page only shows a color field with its name, it is this kind too |
  | List for fonts and sizes | Environment > Fonts and Colors (OPTENV-007) | the drop-down box of OPTIONS-041 with two additions: an entry can be drawn bold, as the fixed-width fonts are (capture), and a value can be typed as well, such as a size (inferred); wrong input as OPTIONS-054 |
  | Example | Environment > Fonts and Colors (OPTENV-007) | a framed area that shows what the settings of the page do: there a line of sample text, on the pages of C# code style a read-only editor with code for the selected row, first Text Editor > C# > Code Style > General (OPTCSHARP-005) (capture). It follows the choices on the page at once, also before OK (inferred). It is Rustide's own editor (AGENTS.md rule 58) |
  | Key combination | Environment > Keyboard (OPTENV-010) | looks like a text box; takes the keys pressed in it, chords included, and shows them by name instead of acting on them (inferred). Tab and Esc keep their meaning in the window |
  | Text with a link to change it | Source Control > Git Global Settings (OPTSOURCE-002) | one row: label, present value dimmed, a thin vertical line, a link (capture) |
  | Check box with three states | Text Editor > All Languages > General (OPTEDITOR-007) | a filled square in the box when the languages differ; a click sets it on for all, the next one off; the third state cannot be chosen (capture for the look, the rest inferred). Other kinds show differing values as empty |
  | Link that opens a window | Text Editor > Code Cleanup (OPTEDITOR-003) | the link of OPTIONS-041, which opens a dialog of the feature in front of this window; what is chosen there waits for OK here (decision). A link to another page of this window was captured only on a page that is left out, so it is not built |

- **OPTIONS-045** (stage: with the first page that needs it) — **No property grids** (decision). Where the product shows
  a grid of names and values, its categories become groups, its sentence for the selected row becomes the description of
  the setting, and its values become the controls of OPTIONS-041 and OPTIONS-044: "True" and "False" a check box, two
  numbers in one row two numbers, a list of entries a list. The same holds for long lists of check boxes in a frame,
  such as Debugging > General: they are ordinary check boxes on the page. A number whose label stands after it, as on
  Projects and Solutions > Build And Run, gets its label at the left like every other.
- **OPTIONS-046** (stage: with the first page that needs it) — **List.** All lists, checklists and tables of the pages
  are one kind of control with the parts a page asks for (decision; AGENTS.md rule 58). It is a frame with a scroll bar
  and rows that can be selected with the mouse and the arrow keys, and it draws only its visible rows. Each part is
  added when the page named here, or an earlier built one, needs it. Built for Package Sources (OPTNUGET-010 to OPTNUGET-018): rows with one or two
  lines, check boxes in rows (Space switches), icon buttons above the list, and Ctrl+Up and Ctrl+Down to move a row:

  | Part | First needed by | Look and behavior |
  |---|---|---|
  | Adding, changing and removing rows | Environment > Extensions (OPTENV-005) | buttons at the right of the list or below it, such as "Add" and "Remove", and boxes for the parts of the selected row; buttons that need a row are disabled without one (capture). What is added can also come from a drop-down box above the list (capture) |
  | Controls that belong to the selected row | Environment > Fonts and Colors (OPTENV-007) | the list holds names; selecting one fills the controls beside or below it, and they change that entry only (capture) |
  | Columns | Environment > Security (OPTENV-013) | headings above the rows; a row can have an icon (capture) |
  | Check box in each row | Projects and Solutions > Web Package Management > External Web Tools (OPTPROJ-010) | before the row's text; Space switches it (capture for the look, the key inferred). Without adding rows it is a checklist, as on Debugging > Crashed Programs (OPTDEBUG-005). Where only one row can be chosen, the list has radio buttons instead, as on Cross Platform > Connection Manager (OPTCROSS-001) |
  | Order | Environment > Extensions (OPTENV-005) | buttons that move the selected row up and down, also with Ctrl+Up and Ctrl+Down (capture; public documentation for the keys). Where the buttons have glyphs instead of words, they stand above the list at the right |
  | Choices in the cells | Text Editor > C# > Code Style > General (OPTCSHARP-005) | a drop-down list in a cell, such as a preference and its severity; rows under headings that fold; the example below belongs to the selected row (capture). With the part Order it is the table of naming rules (OPTCSHARP-011) |
  | Numbers | Output Coloring > General (OPTOUTCOLOR-001) | a first column "#" with the row's place, from 1, which follows every move at once (capture; there from 0) |
  | Row with wrong input | Output Coloring > General (OPTOUTCOLOR-001) | the warning border of OPTIONS-054 around the row, also while another row is selected; OK goes to the first such row, selects it and focuses the box that is wrong (decision) |

  What is added, changed, removed or moved waits for OK like everything else (OPTIONS-052).
- **OPTIONS-047** (stage: with the first page that needs it) — **Use Defaults** is a button that puts the settings of
  its page, or of the part of it that its place shows, back to their defaults (capture for the button, first on
  Environment > Fonts and Colors, OPTENV-007; what it covers inferred). The product also says "Reset to Default";
  Rustide uses one name. The change is visible at once on the page and waits for OK. There is no such button for all
  pages together.
- **OPTIONS-042** (stage 1) — **Restart.** A setting that only works after a restart says so after its label, "(requires
  restart)" (capture). When OK changed such a setting, the status bar says "Some changes take effect after Rustide is
  restarted." Rustide does not restart by itself (decision).
- **OPTIONS-048** (stage: with the first page that needs it) — **Opening the solution again.** A setting that only works
  once the solution is opened again says "(requires solution reload)" after its label (capture; first on Source Control
  > Git Global Settings, OPTSOURCE-002). When OK changed such a setting while a solution is open, the status bar says
  "Some changes take effect when the solution is opened again." Rustide does not open it again by itself (decision). It
  is the mechanism of OPTIONS-042 with another condition.
- **OPTIONS-043** (stage 1) — **What a setting shows** when the window opens is its value in force. If a setting the
  user has not touched in this window changes meanwhile, such as by an agent, the window shows the new value. A setting
  the user has touched keeps the user's choice (decision).

### OK, Cancel and when changes count

- **OPTIONS-050** (stage 1) — **OK** keeps the changes of all pages and closes the window (public documentation). They
  all take effect together, at once, and are then written to the settings file in the background (ADR 0004). Only
  settings whose value the user changed are written, so that OK without changes changes nothing (decision; the MCP pages
  add one case, MCPOPTIONS-034).
- **OPTIONS-051** (stage 1) — **Cancel**, Esc and the title bar's close button close the window and drop the changes of
  all pages (public documentation for Cancel), without asking (inferred). What was changed elsewhere while the window
  was open is not taken back.
- **OPTIONS-052** (stage 1) — Nothing on a page takes effect before OK, with one exception, OPTIONS-053. There is no
  Apply button (capture).
- **OPTIONS-053** (stage 2) — **Shown at once.** A setting can be declared as one that has to be seen to be chosen, the
  color theme above all. Choosing a value then changes all of Rustide at once, the options window included, but only as
  a preview: nothing is written until OK. Cancel, Esc and the close button bring back the value from before the window
  was opened, however many were tried. After a crash the old value is back as well, because nothing was written. Opening
  the drop-down list or moving through its entries changes nothing, only choosing one does (decision; in the product's
  documentation the theme is chosen and then confirmed with OK). A setting that decides what agents may do can never be
  declared so (MCPOPTIONS-051).
- **OPTIONS-054** (stage 2) — **Wrong input.** A number outside its limits, or a text a setting cannot accept, is kept
  in its box. When the box loses the focus, it gets the warning border and a line under it says what is expected, for
  example "Enter a whole number from 1 to 24." (decision). OK with a wrong input anywhere saves nothing and keeps the
  window open: it goes to the first page with one, in the tree's order, focuses the box and shows the line. Cancel works
  as always. Built for numbers with the first page that has one (OPTENV-024). When a box becomes disabled, because the
  setting it depends on no longer allows it, its wrong input is dropped: the box shows the value of its setting again,
  which is the last right one chosen in the window if there is one, and has neither the border nor the line. So a box
  that cannot be corrected never keeps OK from working (decision, 2026-12-23).
- **OPTIONS-055** (stage 1) — When the settings file cannot be written, the choices still hold until Rustide exits (ADR
  0004), and the status bar says "The settings could not be saved. They are lost when Rustide closes." (decision).

### Search

- **OPTIONS-060** (stages 1 and 2) — **The search box** reads "Search Options (Ctrl+E)" while it is empty and does not
  have the focus, and has a magnifier at its right end (capture). With the focus the text is gone and the box has
  another border (capture; SESEARCH-007). Ctrl+E focuses it and selects its text (capture for the key, the rest
  inferred). It does so only in this window; the chords that begin with Ctrl+E in the main window are not affected. In
  stage 1 the box is shown with its placeholder in the red and takes no input (NOTDONE-004).
- **OPTIONS-061** (stage 2) — **What it finds.** Typing narrows the tree to the pages that match and the sections they
  are in, all expanded (public documentation for searching both the tree and the pages; that the tree is narrowed is
  inferred). A page matches when every typed word is found, regardless of case, in its name, the names above it, the
  labels, descriptions and choices of its settings, or the search words the feature gave it. Red pages are found by
  their name (decision).
- **OPTIONS-062** (stage 2) — If the selected page no longer matches, the first that does is selected. On the page the
  matching letters are marked (THEMEDARK-246) and the first match is scrolled into view (decision). With no match the
  tree shows "No settings found." and the page area stays as it was.
- **OPTIONS-063** (stage 2) — Enter in the search box moves the focus to the first match on the page and does not press
  OK. Esc with text in the box empties it and brings the whole tree back; Esc in the empty box closes the window
  (decision). A cross takes the magnifier's place while there is text; clicking it empties the box (inferred from
  SESEARCH-009). The box starts empty each time the window opens.

### Keyboard

- **OPTIONS-065** (stage 1) — When the window opens, the tree has the focus. Tab goes from the search box to the tree,
  the page's controls from top to bottom, OK and Cancel, then around again; Shift+Tab goes back (inferred).
- **OPTIONS-066** (stage 1) — In the tree, Up and Down select, Right expands, Left collapses or goes to the section,
  Home and End go to the first and last row (public documentation for the arrows; the rest inferred). Enter presses OK,
  as everywhere in the window except in the search box, in an open list and on another focused button or link
  (decision).
- **OPTIONS-067** (stage 1) — The focused control has a visible outline (THEMEDARK-245; decision).
- **OPTIONS-068** (stage 2) — **Letters.** Labels can have an underlined letter (capture: on many pages of
  all sections that were captured, such as Environment, Projects and Solutions, Source Control and Text Editor, though
  not on every page and not on every label). Two labels of one page never have the same letter (decision). Alt with the
  letter moves the focus to
  the control and switches a check box (inferred, as BUILDBASE-012). The underlines show while Alt is held (decision).

### What a feature hands over

The contract for pages, an extension point (AGENTS.md rules 57 to 60). All of it is a decision.

- **OPTIONS-070** (stage 1) — **A feature registers** sections, groups of pages, pages and settings; the window holds no
  list of any feature's pages. Adding, removing or filling in a page needs no change to the window.
  - A **section, group or page** has a stable id, a name, the id of what it is in, its place among its neighbors, and
    further search words.
  - A **setting on a page** names a registered setting (ADR 0004) and gives the label, the description if any, the kind
    of control, what is allowed (the choices with their names, or the limits of a number), the setting it depends on,
    whether it requires a restart, whether it is shown at once (OPTIONS-053), and who may change it (OPTIONS-081).
    Default and stored name come from the setting itself.
  - **Text** is fixed or follows something that changes, such as the number of connected agents.
  - A **button** or **link** names a command.
- **OPTIONS-071** (stage 1) — **Announced entries.** A section, group or page can be registered with its name and place
  only. That is how the entries of OPTIONS-030 get into the tree. When a feature later registers its page under the same
  id, it fills the entry in, which keeps its place. Two pages with contents under one id are an error at start-up, which
  a test finds. Entries may arrive in any order: one whose parent is missing is kept and shown as soon as the parent is
  there. An entry may have contents and entries inside; selecting it shows its contents. A page that names a setting that
  is not registered is refused, with the setting's name (decision, 2026-12-19).
- **OPTIONS-072** (stage 1) — **Order.** Entries stand in the order of their places. A section that names no place, such
  as one of an extension, is sorted in by name after Debugging, and a language after All Languages (capture). It is
  compared with the names of all sections there, also those with a place: it stands before the first of them whose name
  comes later in the alphabet, and last if there is none (decision, 2026-12-19).
- **OPTIONS-076** (stage 1) — **Ids** are the English names from the top to the entry, in small letters, joined by a dot,
  with a hyphen for each space: `mcp.dangerous-actions`, `text-editor.c-sharp.tabs`. They stay when a name changes
  (decision, 2026-12-19). `#` becomes `-sharp` and `+` becomes `-plus`; everything else that is no letter or digit
  becomes one hyphen, however many there are in a row, and none stands at the start or the end: `f-sharp`,
  `c-c-plus-plus`, `net`. Two entries never have the same id.
- **OPTIONS-073** (stage 1) — **Removing a feature** removes its settings from the window. An entry that OPTIONS-030
  announces stays and is red again.
- **OPTIONS-074** (stage 2) — Choices that take time to find, such as the installed fonts, may arrive later: the control
  shows the present value and, in its list, "Loading...", and the window never waits (AGENTS.md rule 24).
- **OPTIONS-075** (stage 2) — **The test of this contract is the color theme**, whose page gets its own spec. It must be
  possible to register, without any change to the window: the page General in Environment with the group "Visual
  Experience" and the choice "Color Theme:" (capture), whose entries are the installed themes, including ones that
  extensions add later, and which is shown at once (OPTIONS-053). Choosing another theme redraws all of Rustide, this
  window and its open page included, without losing other changes made in it, the focus or the scroll position. OK keeps
  the theme, Cancel brings back the one from before.

### Settings that exist today

- **OPTIONS-077** (stage 1) — **Values that are no settings**, such as entries of a file that other programs read too, belong to the feature that has the page.
  It registers a draft: the window tells it when the first of its pages is shown, asks it at OK whether something is wrong,
  and then tells it OK or Cancel. If something is wrong, nothing is saved, and the window goes to the page (OPTIONS-054). The
  first such pages are those of OPTNUGET-010 (decision, 2026-12-29).
- **OPTIONS-078** (stage 1) — **Projects and Solutions > General** has the check box "Search within external items", the
  setting of SESEARCH-017, outside any group. Changing it here and in the search box's list is the same. The captured page does not have it, only other check boxes about Solution Explorer, in
  a list without a heading; it is the page where a user looks for it (decision). When the page gets its spec, it goes to
  the end of that list. "Reopen documents on solution load" and "Restore Solution Explorer project hierarchy state on
  solution load" (SOLSTATE-050) stand before it, as captured.
- **OPTIONS-079** (stage 3) — **Other choices that Rustide remembers** get a place when the page named here is built.
  Until then they are not in the window (decision). All settings of the features are in
  [settings-index.md](settings-index.md); these are the ones a spec already asks for. The setting itself is built
  together with its feature and kept in the settings file, also while its page is missing (operator, 2026-12-18;
  AGENTS.md rule 57):

  | Choice | Spec | Page |
  |---|---|---|
  | Completion mode or suggestion mode | COMPLETION-080 | Text Editor > Advanced (capture: "Default completion mode:") |
  | Tabs in several rows | DOCWELL-034 | Environment > Tabs and Windows (capture) |
  | Force push allowed | GITREMOTE-043 | Source Control > Git Global Settings (public documentation) |
  | Commit All includes new files: `git.commit-all-includes-new-files` | GITCHANGES-036 | Source Control > Git Global Settings (decision) |
  | Ask before staging or committing unsaved files: `git.ask-before-using-unsaved-files`, for the user only | GITBASE-053 | Source Control > Git Global Settings (decision) |
  | Show the Output window when a build starts; show the Error List when a build fails. Both are on by default | BUILD-050, BUILD-051 | Projects and Solutions > General (capture) |
  | Light or dark tooltips: `environment.tooltip-colors` | GITBASE-064, OPTENV-023 | Environment > General (decision) |
  | Modifier key for mouse-click navigation: `editor.go-to-definition-click-modifier` | GODEF-007 | Text Editor > General (capture: "Use modifier key:") |

  Choices made with a button of their own window, such as the severities of the Error List (ERRORLIST-012) and word wrap
  in Output (OUTPUT-033), are not repeated here.

### Agents and automation

- **OPTIONS-080** (stage 1) — **The window belongs to the user.** None of its commands can be run by an agent, whatever
  its permissions: not opening it, not changing, searching or selecting in it, not OK and not Cancel. If an agent could
  open it, keys the user is typing at that moment could switch something on; if it could press OK, it could confirm what
  the user is still thinking about. An agent that tries gets the result "This did not run. Only the user can use the
  Options window.", and nothing else happens (decision; ADR 0006, point 7). The text of MCPOPTIONS-053 is for the
  commands `mcp.*` and, from stage 2 on, for `options.change-setting` with a setting of the section MCP (decision, 2026-12-19).
  This holds for every command that is for the user only, also when a harmless command runs it inside.
- **OPTIONS-081** (stage 2) — **Agents change single settings without the window**, with `options.change-setting`, which
  takes a setting's name and its new value, checks it as the window does, takes effect at once and returns the old
  value. It works only for settings declared as harmless for agents. A setting is **for the user only** when it decides
  what agents may do, or switches off a question, a limit or another protection, such as allowing force push. A setting
  whose feature says nothing about this is for the user only (decision, open question 3).
- **OPTIONS-082** (stage 1) — **Other commands do not reach into the window.** A command that acts on the control with
  the focus, such as Paste or Delete (MENUBAR-030), does for an agent what it would do if the window were not open, and
  never changes a control of the window (decision).
- **OPTIONS-083** (stage 1) — **What agents can read** (AGENTS.md rule 61):
  - `options.window`: null while it is closed; otherwise the selected page, the tree with each entry's name, whether it
    is expanded and `isImplemented` (NOTDONE-006), and the page's settings with label, value shown, whether it was
    changed and not yet confirmed, whether it is enabled, and any message about wrong input. Of a list it has the rows with
    what the feature tells agents about them, and of a text box the text, or that it is withheld because it can be secret;
  - `options.settings`, also while the window is closed: each registered setting with its name, page, label,
    description, value in force, default, what is allowed, whether it requires a restart, and whether an agent may
    change it. `allowed` has a `kind`: `boolean`, `number` with `minimum` and `maximum`, `choice` with `values`, or
    `text` (decision, 2026-12-19). A setting that several pages show is for the user only unless every page that shows
    it declares it as harmless for agents (OPTIONS-081); neither the order of the pages nor their ids decide it
    (decision, 2026-12-23).
- **OPTIONS-084** (stage 1) — **What each command needs** when an agent runs it (ADR 0006):

  | Commands | For an agent |
  |---|---|
  | `tools.options`, and every command of a feature that opens this window, such as `git.show-settings` | not possible, user only |
  | `options.select-page`, `options.expand-section`, `options.collapse-section`, `options.search` | not possible, user only |
  | `options.set-value`: changes a control in the window | not possible, user only |
  | `options.accept` (OK), `options.cancel` | not possible, user only |
  | `options.change-setting` for a setting declared as harmless | harmless |
  | `options.change-setting` for any other setting | not possible, user only |
  | reading `options.window` and `options.settings` | harmless |

- **OPTIONS-085** (stage 1) — The window works headless as well: the commands above do the same without a screen
  (AGENTS.md rule 22). What is refused is everything that comes in through the way open to agents, so tests run these
  commands as a person's actions (ADR 0006, point 5; decision).

## Measurements

From the captures, in image pixels at what is likely 100% display scaling. Colors were not taken (OPTIONS-010).

| Item | Value | How measured |
|---|---|---|
| Captured window, without its border | 1069 × 537 and 1057 × 731 px, of which the title bar is 30 px | pixel row and column |
| Search box | 242 × 21 px, 7 px from the left edge, 8 px below the title bar | pixel row and column |
| Tree | 242 px wide in all captures; 5 px below the search box; 413, 481 and 607 px tall | pixel row and column |
| Space below the tree | 21 px to the top of the buttons | pixel column |
| Tree row | 18 px; names of sections 26 px, names of pages and groups in them 45 px from the tree's left edge; each level 19 px | row pitch, glyph extents |
| Selected row | 18 px tall; starts 2 px inside the tree's left edge and ends at the scroll bar, or without one at the right edge | pixel row and column |
| Scroll bar of the tree | 17 px wide, inside the border; not there when all rows fit | pixel row |
| Page area | 18 to 20 px right of the tree, 15 px from the window's right edge | frame lines |
| Scroll bar of a page | 17 px wide, 14 px from the window's right edge | pixel row and column |
| Group frame | 1 px line; the heading stands in its top line, 8 px from the left; a frame inside another is 6 px further in on both sides | pixel row and column |
| Check box | 13 × 13 px, label 6 px after it; rows 18, 19 and 21 px apart on three pages; dependent ones 10 and 20 px further in on two pages | pixel column and row |
| Drop-down box | 21 to 23 px tall; 92 to 210 px wide for different contents, and 636 px on the page with the label above | pixel row and column |
| Number box | 30 × 21 px, 25 px apart; 56 px wide on another page | pixel row and column |
| Buttons | 86 × 24 px, 9 px apart, 12 px from the right and 15 px from the bottom edge | pixel row and column |

Rustide uses 12 px of space to all edges of the window, as the public layout guidelines say for dialogs, and one set of
sizes for all pages: check box rows 19 px apart, dependent settings 20 px further in, drop-down boxes 21 px tall, and
the measured sizes otherwise (decision).

## Edge cases

- **A remembered page that no longer exists**, because its feature was removed: the first page is shown.
- **The settings file has not been read yet** when the window opens right after the start: it shows the defaults, and
  takes over the values when they arrive, except where the user was faster (OPTIONS-043). The MCP pages wait instead
  (MCPOPTIONS-045).
- **Another Rustide is running**: it keeps its values until it is started again (ADR 0004). For permissions see
  MCPOPTIONS-044.
- **The settings file is edited by hand while Rustide runs**: the window shows the values in force, which are those from
  the start and from this window; what is in the file counts from the next start (ADR 0004). For permissions see
  MCPOPTIONS-044 (decision, 2026-12-19).
- **The focus moves to a control out of view**, with Tab: the page scrolls until it is in view. Red controls, the search
  box too while it does nothing, are left out by Tab (decision, 2026-12-19).
- **A screen smaller than the smallest size**: the window takes the size of the screen, and the page scrolls.

## Out of scope

- The contents of the pages: they are in [mcp-page.md](mcp-page.md) and [pages/](pages/). In this spec is only
  OPTIONS-078.
- Importing, exporting and synchronizing settings. Whatever comes of it, as of the button of OPTIONS-047, must not let
  an agent or a file from elsewhere change the MCP section (MCPOPTIONS-050).
- Opening a page from the Search box in the menu strip (public documentation), until Rustide has that search.

## Open questions

1. *Answered (capture, 2026-12-18):* all sections were captured; the tree is in OPTIONS-030 and OPTIONS-034. Not seen:
   Text Editor > All Languages > Tabs (OPTEDITOR-009).
2. Which of the product's sections and pages belong in the tree? *Answered (operator, 2026-12-18):* those of OPTIONS-030
   and OPTIONS-034, not those of OPTIONS-036; what is planned stands there in red, also while it is empty (OPTIONS-019).
3. May AI agents change ordinary settings, such as those of the editor, by themselves? *Answered (operator,
   2026-12-18):* yes, since they can be set back, but never settings that protect the user, and never the MCP section.
4. Please open the options, go to another page, close them with OK, and open them again: which page is shown? And after
   a restart? Default: the last page, until Rustide is closed.
5. Please type a word into the search box of the options, such as "tab", and capture the window. Default: the tree shows
   only the pages that match.
6. *Replaced (2026-12-18)* by question 2 and OPTIONS-037. Are the names in OPTIONS-037 good? Default: yes; those that
   other parts of Rustide use as well then go into `docs/feature-names.md`.
