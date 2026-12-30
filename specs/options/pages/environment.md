# Options: Environment

Observed in: Visual Studio 2022 (version not recorded), Windows; the options dialog is drawn light whatever the theme
Observer: agent session, 2026-12-18
Sources: operator-provided captures of every page of the section (not kept in the repository). Public documentation, as
of December 2026, under https://learn.microsoft.com/en-us/visualstudio/ide/: general-environment-options-dialog-box,
autorecover-environment-options-dialog-box, fonts-and-colors-environment-options-dialog-box, trust-settings,
customizing-window-layouts-in-visual-studio and finding-and-using-visual-studio-extensions; for the page Documents the
one about an older version,
https://learn.microsoft.com/en-us/previous-versions/visualstudio/visual-studio-2019/ide/reference/documents-environment-options-dialog-box

## Summary

The section Environment holds what concerns Rustide as a whole: its looks, windows and tabs, documents, fonts, keyboard,
updates and security. This file is a catalog: it records what the captured pages contain and what Rustide should do with
each. It decides no behavior beyond that. Each page is built in a round of its own, which turns its entry into
requirements of its own.

**How to read the tables.** Rows are in the order of the page, from top to bottom. "Value seen" is the value in the
captures; it is the operator's, and not always the product's default. "—" means that nothing is known. Choices of a list
are given only where a capture shows them or the public documentation names them (marked "documentation"). The kinds of
controls are those of OPTIONS-041; a kind marked "new" is described under "New kinds of controls". Labels that were
sentences or held a product name are in our own words. "↳" marks a setting that is indented below the one above it.

**Proposal:** keep, with the changes named at the pages.

## Requirements

### Environment > General

**Proposal:** keep; without the option about the assistant's badge, because agents work through MCP.

- **OPTENV-001** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | Visual Experience | Color Theme: | list | Dark | documentation: Blue, Blue (Extra Contrast), Dark, Light, the system's setting | — | OPTIONS-075; only Dark exists ([../../theme/dark.md](../../theme/dark.md)) |
  | Visual Experience | Separate font settings from color theme selection | check box | on | — | choosing a theme leaves the fonts as they are | not decided |
  | Visual Experience | Use Windows High Contrast settings (requires restart) | check box | on | — | follows the system's high contrast mode | not decided; the label should say "the system's", since Rustide runs on three systems |
  | Visual Experience | Apply title case styling to menu bar | check box | on | — | off shows the menu titles in capitals | setting `environment.title-case-menu-bar` (OPTENV-021) |
  | Visual Experience | Use compact menu and search bar (requires restart) | check box | on | — | menu strip and search share one row | as on (MAINWIN-005, MAINWIN-009) |
  | Visual Experience | left out: about the product's coding assistant | check box | off | — | — | — |
  | Visual Experience | Optimize rendering for screens with different pixel densities (requires restart) | check box | on | — | sharp on every screen, also with several screens of different scaling | not decided |
  | Visual Experience | Automatically adjust visual experience based on client performance | check box | on | — | chooses by itself between full and reduced effects | not decided |
  | Visual Experience | ↳ Enable rich client visual experience | check box | on, disabled | disabled while the one above is on (documentation) | gradients and animations | not decided |
  | Visual Experience | ↳ Use hardware graphics acceleration if available | check box | off, disabled | disabled while the one above is on | — | not decided |
  | Visual Experience | a line that says how the program is drawing at the moment, and that this follows the computer | text | — | changes with the state | — | — |
  | none | Items to show in Window menu: | number | 10 | 1 to 24 (documentation) | how many open windows the Window menu lists | setting `environment.window-menu-item-count` (DOCK-037, OPTENV-026) |
  | none | Items to show in recently used files list: | number | 10 | 1 to 24 (documentation) | length of the lists of recent projects and files in the File menu | setting `environment.recent-item-count` for the recent solutions (RECENTSLN-003, OPTENV-020); Recent Files does not exist yet |
  | none | Show status bar (requires restart) | check box | on | — | — | always shown (MAINWIN-033) |
  | none | Close button affects active tool window only | check box | on | — | off closes the whole tab group | setting `docking.close-button-affects-active-tool-window-only` (OPTENV-022) |
  | none | Auto Hide button affects active tool window only | check box | off | — | off hides the whole tab group | as off (DOCK-041) |
  | none | On startup, open: | list | Start window | documentation: start window, most recent solution, empty environment | — | not decided; the start window is only a row of the File menu (MENUBAR-020) |

  The choice of light or dark tooltips is added here (OPTIONS-079): OPTENV-023.

The page was built on 2026-12-22, from the entry above and the operator's two captures of the page. These are its
requirements. What a row does beyond its label is from the public documentation of the page (Sources) or a decision,
as marked.

- **OPTENV-017** (stage 1) — **The page.** Environment > General is the first page of the section Environment and has
  the id `environment.general` (OPTIONS-076). From top to bottom it holds (capture for the order):
  1. a group with the heading "Visual Experience" (OPTIONS-040) that holds, in this order: "Color Theme:" (choice),
     "Tooltip colors:" (choice, OPTENV-023), "Separate font settings from color theme selection", "Use the system's
     high contrast settings" (requires restart; the captured label names one operating system, Rustide runs on three),
     "Apply title case styling to menu bar" (OPTENV-021), "Use compact menu and search bar" (requires restart),
     "Optimize rendering for screens with different pixel densities" (requires restart), "Automatically adjust visual
     experience based on client performance", and indented below that one "Enable rich client visual experience" and
     "Use hardware graphics acceleration if available". Those without a kind are check boxes;
  2. outside any group: "Items to show in Window menu:" (number, OPTENV-026), "Items to show in recently used files list:"
     (number, OPTENV-020), "Show status bar" (check box, requires restart), "Close button affects active tool window
     only" (check box, OPTENV-022), "Auto Hide button affects active tool window only" (check box) and "On startup,
     open:" (choice).
- **OPTENV-018** (stage 1) — **Left out** (OPTIONS-019; AGENTS.md rule 19): the check box about the badge of the
  product's coding assistant, because Rustide has no such assistant and agents work through MCP; and the line of text
  below the group, which says how the product is drawing at the moment, because it describes a state Rustide does not
  have. Nothing on the page is about an account, a cloud or another outside service.
- **OPTENV-019** (stage 1) — **Not implemented yet.** These rows are on the page in the not-implemented red, show no
  value and cannot be changed (AGENTS.md rule 30; OPTIONS-033), because no spec has their behavior yet. The red goes
  by itself when a feature brings the setting:

  | Row | What is missing |
  |---|---|
  | Color Theme: | only the Dark theme exists; choosing a theme needs the themes of extensions and the preview of OPTIONS-053 (OPTIONS-075) |
  | Separate font settings from color theme selection | follows the choice of a theme |
  | Use the system's high contrast settings | no spec for a high contrast look |
  | Use compact menu and search bar | no spec for the look with two rows (MAINWIN-005, MAINWIN-009 describe the compact one) |
  | Optimize rendering for screens with different pixel densities | Rustide always draws sharp on every screen; there is nothing to switch off |
  | Automatically adjust visual experience based on client performance, and the two rows below it | Rustide has no reduced effects |
  | Show status bar | the status bar holds the mark that says MCP is on (ADR 0006); whether it may be hidden is the operator's decision (question 1 of this page) |
  | Auto Hide button affects active tool window only | docking hides whole tab groups (DOCK-041, DOCK-048); hiding one window of a group has no spec |
  | On startup, open: | Rustide has no start window (MENUBAR-020), and no spec says what it opens at the start |

- **OPTENV-020** (stage 1) — **Items to show in recently used files list:** is the number of the setting
  `environment.recent-item-count` (RECENTSLN-003): a whole number from 1 to 24 (public documentation), 10 at first.
  After OK the File menu's "Recent Projects and Solutions" lists that many solutions at once. Agents may change it
  (OPTIONS-081). The label is the captured one, also while Rustide has no list of recent files.
- **OPTENV-026** (stage 1) — **Items to show in Window menu:** is the number of the setting
  `environment.window-menu-item-count`: a whole number from 1 to 24, 10 at first (public documentation). The Window menu
  lists at most that many open documents (DOCK-037), from the next time it opens. Agents may change it (OPTIONS-081).
- **OPTENV-021** (stage 1) — **Apply title case styling to menu bar** is the setting
  `environment.title-case-menu-bar`, on at first (MENUBAR-001). Off, the titles of the menu strip are drawn in capitals,
  "FILE" for "File" (public documentation); the rows of the menus, the shortcuts and the access keys stay as they are.
  The change shows at once after OK. In the state `shell.menus` each menu has its `title` as the strip draws it beside
  its `label`, which never changes (decision). Agents may change it.
- **OPTENV-022** (stage 1) — **Close button affects active tool window only** is the setting
  `docking.close-button-affects-active-tool-window-only`, on at first (DOCK-025). Off, the close button of the title
  bar of a tab group closes every open tool window of that group, docked or floating (public documentation: all of the
  tool windows in the docked set). **Close** in the window position menu and Shift+Esc close one window in either case,
  because the setting is about the button (decision). An auto-hidden window that is slid into view is alone in its
  pane (DOCK-048), so there the button closes that window only (decision). The command `window.close-tool-window` takes
  `wholeGroup`, as `window.dock-tool-window` does, so that an agent can do what the button does (AGENTS.md rule 61).
  Agents may change the setting.
- **OPTENV-023** (stage 1) — **Tooltip colors:** is a choice of "Light" and "Dark", the setting
  `environment.tooltip-colors` with the values `light` and `dark`, light at first (GITBASE-064, OPTIONS-079). It stands
  in the group "Visual Experience", below "Color Theme:" (decision). Dark, every tooltip of Rustide is drawn in the
  colors of THEMEDARK-340 instead of THEMEDARK-105; sizes and places stay. The change shows with the next tooltip after
  OK. Agents may change it.
- **OPTENV-024** (stage 1) — **The two kinds of controls that come with this page** (OPTIONS-041, there at stage 2)
  are the window's, for all pages (AGENTS.md rule 58):
  - **Number.** The label at the left, the box at its right: 30 px wide and 21 px tall, the digits right-aligned
    (OPTIONS-041; sizes from the Measurements of [../options-window.md](../options-window.md)). The limits are those of
    the setting's own type. What is typed stays in the box as it was typed, "07" for 7 too; a text that is no whole
    number within the limits is wrong input (OPTIONS-054): once the box has lost the focus it has the warning border
    (THEMEDARK-244) and a line below it says "Enter a whole number from 1 to 24.", with the setting's limits. OK then
    saves nothing, keeps the window open, goes to the first page with wrong input, focuses the box, scrolls the page
    until the box can be seen, and shows the line. A number that changes elsewhere while the window is open stands in
    the box at once, unless the user has changed it there (OPTIONS-043). Enter in the box presses OK, Esc closes the
    window as Cancel does.
  - **Choice from a list.** The label at the left, a drop-down box at its right, 21 px tall and as wide as its longest
    entry needs (OPTIONS-041), but never narrower than a button of the window (THEMEDARK-341; decision). A click on
    the box, or Space while it has the focus, opens its list below it; the list
    is the one of the other drop-down boxes of Rustide (THEMEDARK-205), with a check mark before the present choice.
    Opening the list changes nothing; choosing an entry does, and waits for OK like every other change (OPTIONS-052).
    The page gives the name that the list shows for each value of the setting.
  - **Rows that follow each other** with a label and a box have their boxes in one line below each other: the labels
    take the width of the longest of them, and the box follows after 12 px (decision). Such rows are 25 px apart
    (Measurements).
  - A page that gives a setting a control that does not fit its values, such as a number box for an on/off setting or
    a list without a name for one of the values, is refused when it is registered, with the setting's name
    (OPTIONS-071).
  - `options.set-value` takes the text of a number box, or the value of a choice. In the state `options.window` a
    number has the kind `number`, its `minimum` and `maximum`, and as `value` the number, or the text as typed while it
    is wrong input, with the `message`; a choice has the kind `choice`, its `value` and its `choices`, each with
    `value` and `name` (OPTIONS-083).
- **OPTENV-025** (stage 1) — **A row that is not implemented and stands below another one** is indented like a
  dependent setting (OPTIONS-041), so that the page has its final shape before the settings exist (decision).

### Environment > Accounts

**Proposal:** leave out, because it is about signing in with one vendor's account and registering that vendor's clouds.

- **OPTENV-002** (stage: none) — The page holds how to sign in, whether settings are synchronized through that account,
  and a list of the vendor's clouds; Rustide has no accounts.

### Environment > AutoRecover

**Proposal:** keep.

- **OPTENV-003** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | none | Save AutoRecover information every: | check box | on | — | copies of unsaved files are written at this interval, to get them back after a crash | `recovery.keep-unsaved-work` (RECOVER-060) |
  | none | ↳ (no label; ours says "Interval:", so that it has a name, decision), unit "minutes" after the box | number with arrows (new) | 5 | stands under the check box; 1 to 60 | — | `recovery.interval-minutes` (RECOVER-060) |
  | none | ↳ Keep AutoRecover information for: | number with arrows (new), unit "days" | 7 | stands under the check box, and stays enabled without it, because what was left behind is still kept (RECOVER-060); 1 to 365 | copies older than this are deleted | `recovery.days-kept`, counted as RECOVER-050 says |

### Environment > Documents

**Proposal:** keep.

- **OPTENV-004** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | none | Detect when file is changed outside the environment | check box | on | — | tells the user when another program changed an open file | as on (OUTSIDE-090) |
  | none | ↳ Reload modified files unless there are unsaved changes | check box | on | depends on the one above | loads such a file without asking | as on (OUTSIDE-010, OUTSIDE-090) |
  | none | Allow editing of read-only files; warn when attempting to save | check box | on | — | — | as on (OUTSIDE-043, OUTSIDE-090) |
  | none | Open file using directory of currently active document | check box | on | — | off starts the open dialog in the folder used last | not decided by FILECMD-015 |
  | none | Check for consistent line endings on load | check box | off | — | looks for different kinds of line breaks in one file and says so | not decided |
  | none | Display warning when global undo will modify edited files | check box | on | — | asks before an undo over several files drops later edits in them | as on (UNDOREDO-050) |
  | none | Show Miscellaneous files in Solution Explorer | check box | off | — | a node for open files that belong to no project | not decided |
  | none | ↳ Items saved in the Miscellaneous files project: | number | label disabled, its box not visible | 0 to 99 (documentation); depends on the one above | how many of these files stay listed after they are closed | not decided |
  | none | Save documents as Unicode when data cannot be saved in codepage | check box | off | — | — | not decided |
  | none | Automatically save files when Rustide is in the background | check box | off | — | — | not decided |
  | none | Save files with a specific encoding | check box | off | — | — | Rustide keeps a file's encoding (OUTSIDE-016) |
  | none | ↳ (no label) | list | a Western European code page, disabled | depends on the one above | — | not decided |

### Environment > Extensions

**Proposal:** keep for extensions of Rustide, once it can load them from outside; leave out the list of registries of
MCP servers, because in Rustide MCP is the other way round: Rustide is the server.

- **OPTENV-005** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | Extension Updates | Install updates automatically (may require administrator privileges) | check box | on | — | — | not decided |
  | frame without heading | Extensions excluded from automatic updates: | list that fills another one (new) | left out: extension | the installed extensions | these extensions are only updated by hand | not decided |
  | same frame | (the list below it) | list to edit (new) | empty | buttons Add, Remove (disabled without a selection) | — | not decided |
  | frame without heading | Additional Extension Galleries: | list to edit (new) | empty | buttons Add, Delete, Move Up, Move Down; all but Add disabled without a selection | further places to find extensions | not decided |
  | same frame | Name: | text box | empty, disabled | belongs to the selected entry | — | — |
  | same frame | URL: | text box | empty, disabled | belongs to the selected entry | — | — |
  | same frame | Apply | button | disabled | takes over Name and URL for the selected entry (inferred) | — | — |
  | none | Load per user extensions when running as administrator (requires restart) | check box | on | — | — | not decided |
  | none | Allow synchronous autoload of extensions (not recommended, requires restart) | check box | off | — | — | leave out: the UI thread never waits (AGENTS.md rule 24) |
  | frame without heading | left out: the registries of MCP servers | list to edit (new), as for the galleries | empty | — | — | — |

### Environment > Find and Replace

**Proposal:** keep.

- **OPTENV-006** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | none | Display informational messages | check box | on | — | — | not decided |
  | none | Display warning messages | check box | on | — | — | not decided |
  | none | Automatically populate Find What with text from the editor | check box | on | — | — | not decided |
  | none | Automatically limit search to selection | check box | on | — | — | not decided |
  | none | Use editor background in the Find All References tool window | check box | off | — | — | not decided |
  | none | Keep search results by default | check box | off | — | — | not decided |

### Environment > Fonts and Colors

**Proposal:** keep.

- **OPTENV-007** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | none | Show settings for: | list | Text Editor | documentation, among others: the text editor, printing, the completion list, editor tooltips, the environment, all tool windows with text | the part of the program the rest of the page is about | not decided |
  | none | Use Defaults | button | enabled | — | puts fonts and colors of that part back | not decided |
  | none | Font (bold type indicates fixed-width fonts): | list, its entries bold for fixed-width fonts (new) | Cascadia Mono | the installed fonts (documentation) | — | as seen (EDITOR-026) |
  | none | Size: | list that also takes typing (new) | 10 | — | in points, for all display items of that part | as seen (EDITOR-026) |
  | none | Display items: | list of names to choose one from (new) | Plain Text | see below | the settings at the right belong to the chosen item | — |
  | none | Item foreground: | list of colors, each with a sample (new) | Default | — | — | the colors are theme tokens ([../../theme/dark.md](../../theme/dark.md)) |
  | none | Custom... (beside the foreground) | button | enabled | what it opens was not captured | — | — |
  | none | Item background: | list of colors, each with a sample (new) | Default | — | — | as above |
  | none | Custom... (beside the background) | button | enabled | as above | — | — |
  | none | Bold | check box | off | — | — | not decided |
  | none | Strikethrough | check box | off | stands right of Bold | — | not decided |
  | none | Italic | check box | off | below Bold | — | not decided |
  | none | Underline | check box | off | stands right of Italic | — | not decided |
  | none | Sample: | preview (new) | a short line of code in the chosen font and colors | — | — | — |

  **Display items of the text editor**, in the captured order: Plain Text, Selected Text, Inactive Selected Text,
  Indicator Margin, Line Number, Visible White Space, and from there by name: Active Statement, API Usage Examples
  Highlight, Auto Completed Brace, Bidirectional Text Control Character, Bookmark, Bookmark (Disabled), Bookmark (Scroll
  Bar), Brace Matching, Brace Matching - Level 1, 2 and 3, Brace Matching (Highlight), Brace Matching (Rectangle),
  Breakpoint - Advanced and Breakpoint - Mapped (each with Disabled, Enabled, Error and Warning), Breakpoint - Selected,
  Breakpoint (Disabled, Enabled, Error, Scroll Bar, Warning), Breakpoint Group - Dependent (Disabled, Enabled),
  Breakpoint Group (Disabled, Enabled), Call Return, Call Return (Historical Debugging), Call Return New Context, Caret
  (Primary), Caret (Secondary), Code Analysis Key Line, Code Analysis Selected Key Line, Code Analysis Trace, Code
  Analysis Warning, Code Review - Selected Comment Anchor Point, Code Review - Unselected Comment Anchor Point, Code
  Review Comments, Code Review Comments (filtered), Code Snippet Dependent Field, Code Snippet Field.

  **Incomplete:** the scroll bar shows that the list is several times longer, and no capture shows the rest. Rustide's
  list comes from its own theme tokens in any case.

### Environment > Import and Export Settings

**Proposal:** keep.

- **OPTENV-008** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | none | Automatically save my settings to this file: | text box | left out: private (a file in the user's own settings folder) | — | — | ADR 0004 decides where the settings file is; that the user can move it is not decided |
  | none | Browse... | button | enabled | opens the operating system's picker (OPTIONS-041) | — | — |

  An import must not change what agents may do (MCPOPTIONS-050).

### Environment > International Settings

**Proposal:** keep, once Rustide is translated.

- **OPTENV-009** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | none | Language: | list | English | — | — | Rustide is in English only |
  | none | a sentence that says how to add further languages | text | — | — | — | — |

### Environment > Keyboard

**Proposal:** keep.

- **OPTENV-010** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | none | Apply the following additional keyboard mapping scheme: | list | a scheme for C# of an older version | — | — | not decided; Rustide has one scheme |
  | none | Reset | button | enabled | — | — | — |
  | none | Show commands containing: | text box | empty | narrows the list below (inferred) | — | — |
  | none | (the list of commands) | list of names to choose one from (new) | the first command | all commands by name, written as "Menu.Command" | — | commands come from the command registry (AGENTS.md rule 22) |
  | none | Shortcuts for selected command: | list | "Shift+F2 (Global)" | the shortcuts of the chosen command, each with the place where it holds | — | — |
  | none | Remove | button | enabled | takes the shown shortcut away (inferred) | — | — |
  | none | Use new shortcut in: | list | Global | — | — | — |
  | none | Press shortcut keys: | box that takes a key combination (new) | empty | stands right of the one above | — | — |
  | none | Assign | button | disabled | enabled once keys were pressed (inferred) | — | — |
  | none | Shortcut currently used by: | list | empty, disabled | the commands that have the pressed keys already (inferred) | — | — |

  The names of the commands are not recorded: Rustide shows its own.

### Environment > Preview Features

**Proposal:** keep the page for Rustide's own unfinished features; leave out most of its present entries, which are
about that product's development.

- **OPTENV-011** (stage: its own round) — The page starts with two sentences about what preview features are and that
  the search box finds them. Below is one entry for each feature (a new kind of control): a check box with a bold label,
  "(requires restart)" where it applies, under it a description that is cut off after one line, and, where it was cut, a
  link "Expand Description"; one entry has a link "Give Feedback" as well. Sixteen entries were captured, twelve of them
  on. The features register their entries (OPTIONS-070).

  These of the captured entries name something Rustide may want, as an ordinary feature:

  | Label | Kind | Value seen | What its description says, in short | Rustide today |
  |---|---|---|---|---|
  | Enable Build Acceleration by default | check box | on | makes repeated builds faster | BUILD-012 is close to it |
  | Enable Multi-Project Launch Profiles | check box | on | profiles that start several projects | [../../build/start-toolbar.md](../../build/start-toolbar.md) |
  | Load projects faster (some features may be delayed) | check box | on | the user can work while the language services still start | always so (AGENTS.md rule 24) |
  | Pull Request Comments (requires restart) | check box | on | comments of a pull request in the editor | not decided |
  | Solution Load Cancellation | check box | on | loading a solution can be cancelled | not decided |
  | Support for Multi-root Workspaces | check box | on | opens several folders at once | not decided |
  | Use previews of the .NET SDK (requires restart) | check box | on | preview versions of the SDK are used too | not decided |
  | Use the project cache to speed up solution load | check box | on | projects are read from a cache where possible | not decided |

  The other eight are about faults, editors, designers and debuggers of that product under development; they are not
  listed.

### Environment > Product Updates

**Proposal:** keep, for updates of Rustide itself.

- **OPTENV-012** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (from the page) | Rustide today |
  |---|---|---|---|---|---|---|
  | Update settings | Automatically download updates | check box | on | — | only over connections without a data limit, and while the computer is idle | not decided; Rustide does not update itself |
  | Update settings | Always update on close | check box | off | — | an update is installed when the program closes | not decided |
  | Update settings | Installation mode: | list | Install while downloading | the note below names a second one: Download all, then install | — | not decided |
  | Update settings | a note: the second mode has to be completed in another program | text | — | — | — | not needed |
  | Update settings | Change update settings | link | — | what it opens was not captured | — | — |

### Environment > Security

**Proposal:** keep; it fits ADR 0006, because opening a solution can run commands.

- **OPTENV-013** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | Trust Policies | Require a trust decision: | check box with a list in the same row (new) | on, "When opening content from the web" | documentation: also always, for everything that is not trusted yet | asks before files from a doubtful source are opened | not decided for the user; for agents see ADR 0006 |
  | Trust Policies | Skip trust checks for temporary locations Rustide creates automatically | check box | off | only matters when the question always comes (documentation) | — | not decided |
  | Trust Policies | Trusted locations: | table (new) with the columns Type, Location, Trusted By | left out: private | Trusted By says whether the user or the program added it (documentation) | — | not decided |
  | Trust Policies | Add a Folder | button | enabled | opens the operating system's folder picker (documentation) | — | — |
  | Trust Policies | Remove | button | disabled without a selection | several at once (documentation) | — | — |

  These settings protect the user, so an agent can never change them (OPTIONS-081).

### Environment > Tabs and Windows

**Proposal:** keep.

- **OPTENV-014** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | Document Tabs | Set tab layout: | list | Top | — | — | as seen (DOCWELL-001) |
  | Document Tabs | Tab sorting | radio buttons (new) | Alphabetical, disabled | Alphabetical, Most recently opened tabs first, Most recently opened tabs last; likely disabled because the tabs are at the top (inferred) | — | not decided |
  | Document Tabs | Group tabs by project/path | check box | on, disabled | as above | — | not decided |
  | Document Tabs | Insert new tabs to the right of existing tabs | check box | off | — | off: a new tab takes the first place, on: the last (observed for off, [../../shell/document-well.md](../../shell/document-well.md), question 1) | setting `document-well.insert-new-tabs-to-the-right` (DOCWELL-004) |
  | Document Tabs | Show tabs in multiple rows | check box | off | — | — | setting `document-well.show-tabs-in-multiple-rows` (DOCWELL-062, OPTIONS-079) |
  | Document Tabs | Toggle multiple rows with mouse wheel | check box | on | — | — | setting `document-well.toggle-multiple-rows-with-mouse-wheel` (DOCWELL-062) |
  | Document Tabs | Bold text on selected tabs | check box | on | — | — | as on (DOCWELL-024) |
  | Document Tabs | Minimum tab width: | number | 60 | — | — | as seen (DOCWELL-008) |
  | Document Tabs | Maximum tab width: | number | 215 | — | — | as seen (DOCWELL-008) |
  | Document Tabs | Show Close button on document tabs | check box | on | — | — | as on (DOCWELL-010) |
  | Document Tabs | Show Close button in the document well | check box | off | — | — | as off (DOCWELL-015) |
  | Document Tabs | Show invisible tabs in italic in tab dropdown menu | check box | off | — | — | as off (DOCWELL-031) |
  | Document Tabs | Dirty indicator: | list | Default (*) | a larger dot as well (DOCWELL-009) | the mark of a document with unsaved changes | as seen (DOCWELL-009) |
  | Document Tabs | Colorize document tabs by: | check box with a list in the same row (new) | on, File extension | project, file extension, regular expression (DOCWELL-013) | — | as seen (DOCWELL-013, DOCWELL-039); regular expression in the not-implemented red |
  | Pinned Tabs | Show pinned tabs in a separate row | check box | off | — | — | as off (DOCWELL-027) |
  | Pinned Tabs | Show Pin button on unpinned tabs | check box | on | — | — | as on (DOCWELL-011) |
  | Pinned Tabs | Maintain pin status if document is removed from well | check box | off | — | — | setting `document-well.keep-pinned-when-floating` (DOCWELL-075) |
  | Preview Tab | Allow new files to be opened in the preview tab | check box | on | — | — | setting `document-well.open-new-files-as-preview` (DOCWELL-053) |
  | Preview Tab | ↳ Preview selected files in Solution Explorer (Alt+click to avoid previewing) | check box | off | depends on the one above | — | setting `solution-explorer.preview-selected-files` (SETOOL-014), on by default in Rustide |
  | Preview Tab | ↳ Preview selected files in Find Results | check box | on | as above | — | setting `document-well.preview-files-in-find-results` (DOCWELL-053) |
  | Preview Tab | ↳ Preview selected files in Navigate To | check box | on | as above | — | nothing to decide: the results open ordinary tabs (GOTOALL-015) |
  | Tool Windows | Show auto-hidden windows on mouse over | check box | off | — | — | as off (DOCK-033) |
  | Tool Windows | Keep the auto-hide flyout open when it loses focus | check box | off | — | — | as off (DOCK-033) |
  | Tool Windows | Show sidebar tabs after changing window layouts | check box | on | — | — | not decided |
  | Tool Windows | Confirm before applying custom window layout | check box | on | — | — | not decided |
  | Floating Windows | Floating tab wells always stay on top of the main window | check box | off | — | — | setting `document-well.floating-documents-stay-on-top` (DOCWELL-075) |
  | Floating Windows | ↳ Floating tool windows always stay on top of the main window | check box | on | indented below the one above, but enabled while that one is off | — | as on (DOCK-031) |

### Environment > Task List

**Proposal:** keep.

- **OPTENV-015** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | Task List Tokens | Token list: | list to edit (new) | HACK, TODO, UNDONE, UnresolvedMergeConflict; the last with a red exclamation mark before it | — | — | setting `task-list.tokens` (TASKLIST-070); the page waits for the control (TASKLIST-071) |
  | Task List Tokens | Priority: | list | Normal | stands right of the list, as does Name | — | — |
  | Task List Tokens | Name: | text box | empty | — | — | — |
  | Task List Tokens | Add, Delete, Change | three buttons below the list | disabled | — | — | — |

### Environment > Terminal

**Proposal:** keep.

- **OPTENV-016** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | none | Profiles: | list to edit (new), each entry two lines: the name in bold, below it the command line | two entries, one for each of the system's two shells, set up for development; the first marked "(Default)" | long lines are cut off, and the list scrolls sideways | — | not decided; Rustide has no terminal |
  | none | Add | button | enabled | — | — | — |
  | none | Remove | button | disabled | needs a selection (inferred) | — | — |
  | none | Set as Default | button | disabled | needs a selection (inferred) | — | — |
  | none | Restore | button, at the right | enabled | — | — | — |
  | none | Name: | text box | empty, disabled | belongs to the selected entry (inferred) | — | — |
  | none | Shell Location: | text box with a "..." button | empty, disabled | as above | — | — |
  | none | Arguments: | text box | empty, disabled | as above | — | — |
  | none | Apply | button | disabled | takes over the three texts for the selected entry (inferred) | — | — |

  A profile is a command that runs on the user's computer, so an agent must not be able to change one (OPTIONS-081).

## New kinds of controls

Not in OPTIONS-041. Sizes in image pixels at what is likely 100% display scaling, read from the captures by eye, so to
within 2 px.

| Kind | Pages | Look |
|---|---|---|
| Number with arrows | AutoRecover | a number box, 55 × 23 px, the digits left-aligned (ours right-aligned, OPTIONS-041), with two small arrow buttons above each other at its right end, 17 px wide; the unit stands after the box |
| List to edit | Extensions, Task List, Terminal | a framed list, one entry per row, with buttons beside it (86 × 23 px, 29 px apart) or below it; boxes for the parts of the selected entry, and an Apply button where it has several parts |
| List that fills another one | Extensions | a drop-down box over a list to edit; its Add button puts the chosen entry into the list |
| List of names to choose one from | Fonts and Colors, Keyboard | a framed list with scroll bars, rows 15 px tall, one row selected over the whole width; the controls beside or below belong to the selected row |
| List of colors | Fonts and Colors | a drop-down box, 128 × 23 px, with a 13 px square in the color before its name; a "Custom..." button beside it |
| List that also takes typing | Fonts and Colors (size) | looks like a drop-down box with a white field; that it takes typing is inferred |
| List with entries in different weights | Fonts and Colors (font) | fixed-width fonts are bold |
| Preview | Fonts and Colors | a framed area, 231 × 54 px, that shows a sample with the settings of the page |
| Box that takes a key combination | Keyboard | looks like a text box |
| Feature entry | Preview Features | a check box with a bold label, a description below it at the label's start, cut off after one line, and a link below that; entries 45 px apart, 62 px with a link |
| Check box with a list in the same row | Security, Tabs and Windows | the check box and its label, then the drop-down box right after the label |
| Radio buttons | Tabs and Windows | a label without a control, below it one round button for each choice, 13 px wide, rows 19 px apart, indented |
| Table | Security | a framed table with column headings, rows 20 px tall, an icon before the first column, buttons at its right |

## Out of scope

- What the settings do beyond the short sentences in the tables; the round of each page decides it.
- The dialogs that buttons and links of these pages open.

## Open questions

1. Environment > General, "Show status bar": may the user hide the status bar? It holds the mark that says MCP is on
   (ADR 0006), which must stay visible. Default: the row stays red and the status bar always shows.
2. Environment > General, "Auto Hide button affects active tool window only": shall the pin button be able to hide one
   window of a tab group and leave the others docked? Docking hides whole groups (DOCK-041, DOCK-048). Default: the
   row stays red until the docking spec says how one window of a group hides and comes back.
3. Environment > General, "On startup, open:": what shall Rustide be able to open when it starts, now that it has no
   start window (MENUBAR-020)? Default: the row stays red and Rustide starts as it does now.
4. Environment > General, "Items to show in Window menu:": shall the Window menu list the open documents? *Answered
   (observed 2026-12-23, docking.md, answer 15):* yes (DOCK-037, OPTENV-026).
5. Environment > General, "Color Theme:": which themes shall the list offer while only the Dark theme exists? Default:
   the row stays red until a second theme and the preview of OPTIONS-053 exist.
6. Environment > General, "Tooltip colors:": are the place of the row (below "Color Theme:") and the dark colors
   (THEMEDARK-340, those of the description box) right? Default: yes.
7. The drop-down box of a page is at least as wide as a button of the window, 86 px (THEMEDARK-341). Please capture a
   page with a list whose entries are short, at 100% display scaling, so that the least width can be measured.
   Default: 86 px.
