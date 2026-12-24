# Options: Debugging

Observed in: Visual Studio 2022 (version not recorded), Windows; the options dialog is drawn light whatever the theme
Observer: agent session, 2026-12-18
Sources: operator-provided captures of the pages (not kept in the repository). Public documentation, as of December
2026: https://learn.microsoft.com/en-us/visualstudio/debugger/how-to-specify-debugger-settings,
https://learn.microsoft.com/en-us/visualstudio/debugger/hot-reload,
https://learn.microsoft.com/en-us/visualstudio/debugger/cpp-dynamic-debugging,
https://learn.microsoft.com/en-us/visualstudio/debugger/create-custom-views-of-native-objects,
https://learn.microsoft.com/en-us/visualstudio/debugger/debug-using-the-just-in-time-debugger,
https://learn.microsoft.com/en-us/visualstudio/debugger/specify-symbol-dot-pdb-and-source-files-in-the-visual-studio-debugger,
https://learn.microsoft.com/en-us/visualstudio/xaml-tools/inspect-xaml-properties-while-debugging,
https://learn.microsoft.com/en-us/visualstudio/xaml-tools/xaml-hot-reload and
https://learn.microsoft.com/en-us/previous-versions/visualstudio/visual-studio-2019/debugger/output-window-debugging-options-dialog-box.

## Summary

The section Debugging holds how programs are run with the debugger: when it breaks, what it steps into, where it finds
symbols and sources, what it reports, and how changes reach a running program. This file is a catalog: it records what
the captured pages contain and what Rustide should do with each. It decides no behavior beyond that. Each page is built
in a round of its own, which turns its entry into requirements of its own.

**How to read the tables.** Rows are in the order of the page, from top to bottom. "Value seen" is the value in the
captures; it is the operator's, and not always the product's default. "—" means that nothing is known or nothing is to
be said. Choices of a list are given only where a capture shows them or the public documentation names them (marked
"documentation"). The kinds of controls are those of OPTIONS-041; a kind marked "new" is described under "New kinds of
controls". Labels that were sentences or held a product name are in our own words. "↳" marks a setting that is indented
below the one above it. On pages captured as a grid of names and values, the kind is the one Rustide would use for the
value ("grid" in brackets says so), the group is the grid's category, and an asterisk after a value means that it is
bold, which such grids use for values that differ from the default (inferred).

**Proposal:** keep, without what only concerns the C++ compiler, the old .NET Framework or frameworks of one vendor that
are no longer supported. Debugging itself does not exist in Rustide yet; what its debugger can do decides which of these
options can work at all (AGENTS.md rules 4 and 27).

## Requirements

### Debugging > General

**Proposal:** keep; leave out the options marked "Native only" and "C++ only" until Rustide debugs C++, and the two
about application domains and partial trust, which only the old .NET Framework has.

- **OPTDEBUG-001** (stage: its own round) — The page is one long list of check boxes in a frame "General", all visible
  in the capture:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | General | Ask before deleting all breakpoints | check box in a list (new) | on | — | — | `debug.ask-before-deleting-all-breakpoints` (BREAKPOINT-057) |
  | General | Break all processes when one process breaks | check box in a list (new) | on | — | — | not decided |
  | General | Break when exceptions cross AppDomain or managed/native boundaries (Managed only) | check box in a list (new) | off | — | — | not decided |
  | General | Enable address-level debugging | check box in a list (new) | on | — | disassembly, registers and breakpoints at addresses | not decided |
  | General | ↳ Show disassembly if source is not available | check box in a list (new) | off | depends on the one above (inferred) | — | not decided |
  | General | Enable breakpoint filters | check box in a list (new) | on | — | limits a breakpoint to certain processes, threads or computers | not decided |
  | General | Use the new exception window | check box in a list (new) | on | — | — | not decided |
  | General | Enable My Code Only | check box in a list (new) | on | — | steps into and shows only the user's own code | not decided |
  | General | ↳ Warn if no user code on start debugging (Managed only) | check box in a list (new) | on | depends on the one above (documentation) | — | not decided |
  | General | Automatically deoptimize debugged functions when possible | check box in a list (new) | on | for .NET 8 and later, and for C++ | — | not decided |
  | General | Suppress JIT optimization on module load (Managed only) | check box in a list (new) | off | — | easier to debug, slower to run | not decided |
  | General | Prevent using precompiled images on module load (Managed only, resets on restart) | check box in a list (new) | off | — | — | not decided |
  | General | Step over properties and operators (Managed only) | check box in a list (new) | on | — | — | not decided |
  | General | Enable property evaluation and other implicit function calls | check box in a list (new) | on | — | the variables windows run code of the program to show values | not decided |
  | General | ↳ Call string-conversion function on objects in variables windows | check box in a list (new) | on | depends on the one above (inferred) | shows an object as its text instead of its type; for C# only | not decided |
  | General | Enable source server support | check box in a list (new) | off | — | fetches sources from a server named by the symbol file | not decided |
  | General | ↳ Print source server diagnostic messages to the Output window | check box in a list (new) | off, disabled | depends on "Enable source server support" | — | not decided |
  | General | ↳ Allow source server for partial trust assemblies (Managed only) | check box in a list (new) | off, disabled | as above | — | not decided |
  | General | ↳ Always run untrusted source server commands without prompting | check box in a list (new) | off, disabled | as above | switches off a question | not decided |
  | General | Enable Source Link support | check box in a list (new) | on | — | downloads sources from the web address in the symbol file | not decided |
  | General | ↳ Fall back to the credential helper for all Source Link requests | check box in a list (new) | off | depends on the one above (documentation) | used when a download is refused | not decided |
  | General | Highlight entire source line for breakpoints and current statement (C++ only) | check box in a list (new) | off | — | — | not decided |
  | General | Require source files to exactly match the original version | check box in a list (new) | on | — | asks for the right file when the source is not the one that was built | not decided |
  | General | Redirect all Output window text to the Immediate window | check box in a list (new) | off | — | — | not decided |
  | General | Show raw structure of objects in variables windows | check box in a list (new) | off | — | ignores all views made for a type | not decided |
  | General | Enable JavaScript debugging for ASP.NET in the browser | check box in a list (new) | off | — | — | not decided |
  | General | Load dll exports (Native only) | check box in a list (new) | off | — | — | not decided |
  | General | Ignore GPU memory access exceptions if the data written didn't change the value | check box in a list (new) | off | — | — | not decided |
  | General | Warn when using custom debugger visualizers against potentially unsafe processes (Managed only) | check box in a list (new) | on | — | a visualizer runs code in the program | not decided |
  | General | Enable Windows debug heap allocator (Native only) | check box in a list (new) | off | — | — | not decided |
  | General | Enable Diagnostic Tools while debugging | check box in a list (new) | on | — | opens a window with memory, processor use and events | not decided |
  | General | Show elapsed time in the editor while debugging | check box in a list (new) | on | — | how long the last step took | `debug.show-elapsed-time` (DEBUGRUN-042) |
  | General | Enable Hot Reload | check box in a list (new) | on | the same setting as on the page Hot Reload (inferred) | — | not decided |
  | General | ↳ Automatically apply changes on continue (Native only) | check box in a list (new) | on | depends on the one above (inferred) | — | not decided |
  | General | ↳ Warn about stale code (Native only) | check box in a list (new) | on | as above | — | not decided |
  | General | Show Run To Click button while debugging | check box in a list (new) | off | — | — | not decided |
  | General | Automatically close the console when debugging stops | check box in a list (new) | off | — | — | not decided |
  | General | Load debug symbols in external process (Native only) | check box in a list (new) | on | — | saves memory | not decided |
  | General | Bring Rustide to the foreground when breaking in the debugger | check box in a list (new) | on | — | — | `debug.bring-to-front-on-pause` (DEBUGRUN-004) |
  | General | Enable fast expression evaluation (Managed only) | check box in a list (new) | on | — | works out simple properties without running them in the program | not decided |
  | General | Enable the External Sources node in Solution Explorer | check box in a list (new) | off | — | shows decompiled code there | not decided |
  | General | Keep expanded data tips open until clicked away | check box in a list (new) | off | — | — | not decided |
  | General | Automatically decompile to source when needed (Managed only) | check box in a list (new) | on | — | when stepping into code without sources | not decided |
  | General | Highlight current statement and statements with breakpoints | check box in a list (new) | on | — | — | `debug.highlight-breakpoints` for the breakpoints (BREAKPOINT-057) |
  | General | Show variable values inline in editor while debugging | check box in a list (new) | on | — | — | not decided |

  For the user only (OPTIONS-081, proposal): the option that runs commands of source servers without asking, the two
  that fetch sources from servers, and the warning about visualizers, because they protect the user.

  Names changed: "My Code Only", "exception window", "elapsed time in the editor" and "credential helper" stand for
  product names.

### Debugging > .NET / C++ Hot Reload

**Proposal:** keep, with the name ".NET Hot Reload" while there is no C++.

- **OPTDEBUG-002** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | none | Enable Hot Reload | check box | on | — | — | not decided; the command is STARTBAR-030 |
  | none | Enable Hot Reload when starting without debugging | check box | on | — | for programs for .NET 6 and later | not decided |
  | none | Apply Hot Reload on File Save | check box | off | — | — | not decided |
  | none | Logging verbosity | list | Minimal | documentation also names Detailed and Diagnostic; the list was not captured open | more detail in the Output window | not decided |
  | none | a link to the part of the manual about it | link | — | — | — | — |

### Debugging > C++ Dynamic Debugging

**Proposal:** leave out, because it only works with one vendor's C++ compiler.

- **OPTDEBUG-003** (stage: none) — The page holds a single limit for that compiler's way of debugging optimized C++
  code.

### Debugging > C++ Expression Evaluator

**Proposal:** make general: "Value Views", how deep the debugger follows the views that describe how values of a type
are shown; useful once Rustide debugs C++ or Rust.

- **OPTDEBUG-004** (stage: its own round) — The page holds two limits, which make sense for any format of such views:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | none | View recursion limit | number | 100 | — | — | not decided |
  | none | View complexity limit | number | 400 | — | — | not decided |

  The captured labels carry the name of one vendor's file format for views; ours do not.

### Debugging > Just-In-Time

**Proposal:** make general: "Crashed Programs", whether Rustide offers to debug a program that crashes outside of it; on
each system in the way that system allows. The page is in the tree in red until Rustide can do it, which comes late
(operator, 2026-12-18).

- **OPTDEBUG-005** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | Just-In-Time Debugging | Enable Just-In-Time debugging for these types of code: | checklist (new) | all three on | Managed (.NET Framework), Native, Script | a window offers to debug a program that crashed; changing it needs administrator rights | not decided |

  In general form one check box is enough, "Offer to debug programs that crash". It changes a setting of the whole
  computer, so it is for the user only (OPTIONS-081, proposal).

### Debugging > Output Window

**Proposal:** keep.

- **OPTDEBUG-006** (stage: its own round) — The page is a grid with two categories, which choose what the debugger
  writes to the Output window:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | General Output Settings | All debug output | check box (grid) | on | — | off silences everything the program writes to the debugger | not decided; the window is [output-window.md](../../build/output-window.md) |
  | General Output Settings | Exception Messages | check box (grid) | on | — | — | not decided; the window is [output-window.md](../../build/output-window.md) |
  | General Output Settings | Module Load Messages | check box (grid) | on | — | — | not decided; the window is [output-window.md](../../build/output-window.md) |
  | General Output Settings | Module Symbol Search Messages | check box (grid) | on | — | — | not decided; the window is [output-window.md](../../build/output-window.md) |
  | General Output Settings | Module Unload Messages | check box (grid) | on | — | — | not decided; the window is [output-window.md](../../build/output-window.md) |
  | General Output Settings | View diagnostic messages (C++ only) | check box (grid) | off | — | — | not decided; the window is [output-window.md](../../build/output-window.md) |
  | General Output Settings | Process Exit Messages | check box (grid) | on | — | — | not decided; the window is [output-window.md](../../build/output-window.md) |
  | General Output Settings | Step Filtering Messages | check box (grid) | on | — | — | not decided; the window is [output-window.md](../../build/output-window.md) |
  | General Output Settings | Thread Exit Messages | check box (grid) | on | — | — | not decided; the window is [output-window.md](../../build/output-window.md) |
  | WPF Trace Settings | Animation | list (grid) | Off | levels from Critical to All, and Off (documentation) | — | not decided |
  | WPF Trace Settings | Data Binding | list (grid) | Warning | as above | — | not decided |
  | WPF Trace Settings | Dependency Properties | list (grid) | Off | as above | — | not decided |
  | WPF Trace Settings | Documents | list (grid) | Off | as above | — | not decided |
  | WPF Trace Settings | Freezable | list (grid) | Off | as above | — | not decided |
  | WPF Trace Settings | HWND hosting | list (grid) | Off | as above | — | not decided |
  | WPF Trace Settings | Markup | list (grid) | Off | as above | — | not decided |
  | WPF Trace Settings | Name Scope | list (grid) | Off | as above | — | not decided |
  | WPF Trace Settings | Resource Dictionaries | list (grid) | Off | as above | — | not decided |
  | WPF Trace Settings | Routed Events | list (grid) | Off | as above | — | not decided |

  The values of the first category are shown as "On" and "Off".

### Debugging > Symbols

**Proposal:** keep, without the button that adds a symbol server of one vendor's build service.

- **OPTDEBUG-007** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | Symbols | Symbol search preferences: Automatically choose what module symbols to search for; Search for all module symbols unless excluded | radio buttons (new) | the first | — | the second is thorough but slow | not decided |
  | Symbols | Specify module filters | link that opens a window | — | not captured; a list of modules to include or exclude, with * as a wildcard, for the first choice also whether symbols next to a module are loaded and whether more are loaded when needed (documentation) | — | not decided |
  | Symbols | Symbol file (.pdb) search locations: | checklist to edit (new) | two servers, both off | the public servers of the system's vendor, which also has the symbols of .NET, and of nuget.org | folders and servers, searched in this order | not decided |
  | Symbols | add a server of a build service; add; remove; move up; move down | icon buttons over the list (new) | — | Ctrl+Up and Ctrl+Down also move, F2 or a double click edits (documentation) | — | not decided |
  | Symbols | a warning that symbol files from places one does not trust can do harm | text | — | — | — | — |
  | Symbols | Cache symbols in this directory: | text box with "Browse..." | a folder for temporary files | — | downloaded symbols are kept here | not decided |
  | Symbols | Load all symbols | button | disabled | enabled while a program is debugged (inferred) | — | not decided |
  | Symbols | Empty Symbol Cache | button | — | — | — | not decided |

  Symbol files can hold code that runs (documentation), so the list of locations is for the user only (OPTIONS-081,
  proposal).

  "Empty Symbol Cache" deletes files. If it is a change like any other, it waits for OK (OPTIONS-041); that fits badly,
  so its round has to decide it.

### Debugging > XAML Hot Reload

**Proposal:** keep; leave out everything about Xamarin.Forms, which is no longer supported.

- **OPTDEBUG-008** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | none | Enable XAML Hot Reload | check box | on | — | — | not decided |
  | none | ↳ WPF | check box | on | depends on the one above (inferred) | — | not decided |
  | none | ↳ UWP (including Xamarin.Forms) | check box | on | as above | — | not decided |
  | none | ↳ WinUI (including .NET MAUI) | check box | on | as above | — | not decided |
  | none | ↳ Android and iOS (Xamarin.Forms) | check box | on | as above | — | left out of the proposal |
  | none | ↳ Android and iOS (.NET MAUI) | check box | on | as above | — | not decided |
  | Common | Apply XAML Hot Reload on document save or via Hot Reload button | check box | off | — | — | not decided |
  | Common | Enable My XAML Only in the live visual tree | check box | on | — | hides elements that are not in the user's own XAML | not decided |
  | Common | Preview selected elements in the live visual tree while debugging | check box | off | — | — | not decided |
  | Common | Turn off selection mode once an element is selected | check box | on | — | — | not decided |
  | Common | Enable in-app toolbar | check box | off | — | a small bar in the running program, for picking elements | not decided |
  | Xamarin.Forms | a choice between reloading changes only and the full page, and a link that helps to choose | radio buttons (new) | changes only | — | — | left out of the proposal |
  | none | two links to the manual, one for desktop programs, one for Xamarin.Forms | links | — | — | — | — |

## New kinds of controls

Not in OPTIONS-041. Sizes in image pixels at what is likely 100% display scaling, read from pixel rows and columns of
the captures.

| Kind | Pages (capture) | Look |
|---|---|---|
| Check box in a list | General (0172) | a framed white list that fills the page, with a check box and label per row, rows 18 px apart, dependent ones 19 px further in. Rustide can draw these as ordinary check boxes on the page (proposal), so no new control is needed |
| Checklist | Just-In-Time (0176) | a framed white list with a check box per entry, rows 16 px apart |
| Checklist to edit | Symbols (0178) | a framed white list with a check box per entry, rows 19 px apart; the entries can be added, removed, renamed and ordered |
| Icon buttons over a list | Symbols (0178) | five buttons of 26 × 28 px, 2 px apart, at the right above the list; each with a glyph only: a list with a plus, a plus, a minus in a circle, an arrow up, an arrow down |
| Grid of names and values | Output Window (0177) | a framed table in two columns, rows 19 px apart; categories are bold rows with a chevron that folds them; names start 25 px from the left edge, values at about half the width; the sentence for the selected row stands in a gray box of 59 px below, 3 px away. Rustide needs no such grid: categories become groups, values become check boxes, lists, numbers and texts, and the sentence becomes the description (proposal) |
| Radio buttons | Symbols, XAML Hot Reload (0178, 0179) | as in [text-editor-xaml.md](text-editor-xaml.md), rows 18 and 20 px apart |
| Link that opens a window | Symbols (0178) | looks like a link |

## Out of scope

- What the settings do beyond the short sentences in the tables; the round of each page decides it.
- The window behind "Specify module filters", which was not captured.
