# Removing and sorting using directives

Observed in: Visual Studio 2022, Windows 10, only the rows of the menus and the page of the options window, as captured
Observer: none for the behavior; it comes from public documentation and from Roslyn's public API
Sources: public documentation (https://learn.microsoft.com/en-us/visualstudio/ide/reference/sort-usings and
https://learn.microsoft.com/en-us/dotnet/fundamentals/code-analysis/style-rules/dotnet-formatting-options); what Roslyn 5.12, which
the language host uses, does with small files of our own; the operator's request of 2026-12-30

## Summary

The user cleans up the `using` directives of a C# file: Remove and Sort Usings takes out those that nothing in the file needs and puts
the rest in order, Sort Usings only puts them in order. Nothing else in the file changes.

Each requirement names its source: **operator**, **documented** (public documentation), **Roslyn** (what its public API does) or
**decision**.

## Requirements

### The commands

- **USINGS-001** — **Commands** (operator; the rows are those of EDCTX-001 and MENUBAR-031). `edit.remove-and-sort-usings`
  "Remove and Sort Usings", Ctrl+R, Ctrl+G, is a row of the text editor's context menu and of Edit > Completion List;
  `edit.sort-usings` "Sort Usings", without a shortcut, is a row of the latter only. Both take the optional argument `path`, act on the
  whole file whatever is selected, and need no permission for agents, since undo takes them back. A file that is closed to an agent stays
  closed.
- **USINGS-002** — **When they are enabled** (decision): while the active document can be changed, its language can do this, which at
  first only C# can, and the file belongs to a loaded project of the open solution. In any other case the rows are gray: for a file
  that is not C#, for a C# file in no project, for one whose project is unloaded, still loading or could not be loaded, and for a
  text that is read-only, such as the one of a peek view (PEEK-007). Run anyway, they fail with the reason and change nothing.
  A generated file that can be changed is treated as any other, since the user asked for it.
- **USINGS-003** — **Where they act** (decision). In a split editor, in a document in a window of its own and in a comparison whose
  text can be changed they act on the document, and all views of it show the result.

### What is removed

- **USINGS-010** — **Not needed** (Roslyn; as "Remove unnecessary usings" of the quick actions does, by the same way) is a directive that
  the compiler reports as unnecessary: `using`, `using static` and aliases that nothing in the file uses, and the second of two equal ones.
  A `global using` is needed when any file of its project uses it. A name in the `cref` of a documentation comment uses a directive too.
  An `extern alias` is never removed.
- **USINGS-011** — **Errors** (observed 2026-12-30: unnecessary directives go also while the file has errors that have nothing to do with
  them). Only a directive that the compiler itself marks with an error stays, though nothing needs it, for example when its namespace is
  not found: the compiler calls it unnecessary because it cannot know better, and a package that is not restored yet must not cost
  anybody their directives. That differs from the observation, where such a directive went too (decision, 2026-12-30). The same holds for a
  `global using`, whatever errors the other files of its project have. Warnings do not count, also those that the project treats as errors.
  The other directives are removed and sorted, and the status bar says that some stayed (USINGS-032).
- **USINGS-012** — **An unknown project** (decision). Nothing is removed when the host has not loaded the project of the file, or when the
  project lacks the library with the basic types, as before its packages are restored. The directives are sorted all the same, and the
  status bar says why none was removed (USINGS-032).
- **USINGS-013** — **A file of several projects or target frameworks** (decision). A directive goes only when it is unnecessary in all of
  them. A directive that is marked with an error in any of them stays, as in USINGS-011. When none of them has a list of unnecessary
  directives that is part of the lists of all others, nothing is removed.
- **USINGS-014** — **Code that `#if` switches off** (Roslyn) is not read: a directive that only such code needs is unnecessary, unless
  another project or target framework of the file switches the code on (USINGS-013). A directive inside a part that is switched off is text
  and stays.

### The order

- **USINGS-020** — **Order** (Roslyn; documented for `System`): `extern alias`, then `global using`, `using`, `using static` and aliases;
  within the `global` ones the same order again. Each kind is in the order of its names without regard to case, a lower-case name first
  where only the case differs, and a namespace before those inside it; aliases go by the alias. With `System` first, `System` and the names
  that begin with `System.` come before the others of their kind; `Systemic` is not one of them.
- **USINGS-021** — **Empty lines** (documented). With separate groups there is an empty line between directives of different kinds and
  between those whose names begin with different words. Without them, directives whose order changes are written without empty lines
  between them, and directives that are in order already keep the empty lines that they have.
- **USINGS-022** — **Settings** (documented; rule 57 of AGENTS.md). The first that says something counts: the `.editorconfig` files that
  apply to the file, as they are on the disk now, with `dotnet_sort_system_directives_first` and
  `dotnet_separate_import_directive_groups`; then the settings of the page Text Editor > C# > Advanced (OPTCSHARP-004), group
  "Using Directives":

  | Setting | Label | Default |
  |---|---|---|
  | `csharp.sort-system-usings-first` | Place 'System' directives first when sorting usings | on |
  | `csharp.separate-using-groups` | Separate using directive groups | off |

  The defaults are the documented ones of the two `.editorconfig` options. The capture of the page shows the first box off, which may be a
  choice of the operator. A change holds for the next run. Agents may change both.
- **USINGS-023** — **Places** (Roslyn). The directives at the top of the file and those of each namespace, also of several and of nested ones,
  are sorted by themselves. None moves from one place to another.
- **USINGS-024** — **Preprocessor directives** (Roslyn). Where one, such as `#if` or `#region`, stands between directives of one place,
  these keep their order, and the status bar says so (USINGS-032). One above the first or below the last does not matter: a `#region`
  around all of them stays around them. Unnecessary directives are removed in every case, and the lines with `#` stay. The status bar speaks
  of them only when something really stayed undone: when the directives that are left would be in another order without the lines with `#`
  (decision).

### What stays

- **USINGS-025** — **Nothing else changes** (decision). Only using directives, comments among them and the empty lines between and
  directly below them change. Everything else keeps its text and its white space, also where it is not in style. A directive that stays is
  written as before, with its spaces.
- **USINGS-026** — **Comments** (Roslyn). The comment at the top of the file stays at the top, also when it touches the first
  directive. A comment above another directive moves with it. When that directive is removed the comment stays, and from then on belongs to
  the directive or the code below it. A comment behind a directive in its
  line moves with it and goes with it.
- **USINGS-027** — **All of them gone** (Roslyn): the empty lines that were below them go too, so the file begins with its header or its code.
- **USINGS-028** — **Line ends and encoding** (decision). New line ends are those of the first line of the document. The encoding and
  the byte order mark stay.
- **USINGS-029** — **A directive with an error of syntax** (decision), such as a missing `;`: the file stays as it is, and the command
  fails with a message that says so, since the parts could be put together wrongly.

### In the editor

- **USINGS-030** — **Caret, selection and view** (decision). They stay at the same place in the code, and the first line on the screen stays
  the first where it still exists. A caret in a directive that moved or went away goes to the nearest place that is left.
- **USINGS-031** — **Undo** (decision). All of it is one step with the name of the command. The document is changed and not saved. When nothing
  has to change there is no step, and the document does not count as changed.
- **USINGS-032** — **The status bar** (decision) says while the command waits "Sorting using directives..." or "Removing and sorting using
  directives...", and then how it went: "No using directive had to be changed.", "The using directives were sorted.",
  "1 using directive was removed." or "3 using directives were removed.". When something was left undone, a sentence with the
  reason follows, one for each of USINGS-011, USINGS-012, USINGS-013 and USINGS-024. Of the message of an answer that `failed` it shows
  the first line, cut as other messages of the language host are (DIAG-042).
- **USINGS-033** — **While it waits** (decision; AGENTS.md rules 24 and 25) the editor stays usable. The commands share their place with
  Format Document (FORMAT-016): a new run of any of them in a document takes the place of the one that waits, and a change of
  the text cancels it. The answer is used only for the text that it was made for. When it fails, nothing changes and the
  status bar says why.
- **USINGS-034** — **Automation** (decision). Each command returns the number of its operation at once. The state `editor.formatting`
  (FORMAT-017) has these operations too, with `changedLineCount` and with two more fields once they are finished: `removedCount`, how many
  directives were removed, and `leftUndone`, a list of the reasons of USINGS-042. As for Format Document, an agent also reads there how a
  person's run on a file that is closed to it ended: the counts and reasons name no file and quote nothing.

### Messages of the language host

All of this is a decision (AGENTS.md rules 25, 26 and 48). Places are UTF-16 offsets. The request to format cannot carry this, because its
answer may change only white space (FORMAT-022).

- **USINGS-040** — `organizeUsingsRequest` asks for the edits of one open document. It has `requestId`, `path`, `version`, and
  - `action`: `sort` or `removeAndSort`; any other text is answered `failed`;
  - `systemFirst` and `separateGroups`, both `true` or `false`: what the settings of USINGS-022 say. They count only as far as no
    `.editorconfig` file says something, which is the host's to find.
- **USINGS-041** — `organizeUsingsResponse` has `requestId` and an `outcome`, whose `kind` is one of:
  - `organized`, with `edits`, in order and not overlapping, in the offsets of the version that the request named, each with `start`, `end` and
    `text`; `removedCount`, how many directives the edits remove, always 0 for `sort`; and `leftUndone`, a list of names of USINGS-042, each at
    most once. No edits mean that nothing has to change;
  - `cancelled`, also for a version that the host does not have and for a document that is not open;
  - `failed`, with a `message`, as in USINGS-029.
- **USINGS-042** — **What was left undone**, in this order:

  | Name | Meaning | Only for |
  |---|---|---|
  | `noProject` | none removed: the file is in no project that the host has loaded (USINGS-012) | `removeAndSort` |
  | `missingReferences` | none removed: the project lacks the library with the basic types (USINGS-012) | `removeAndSort` |
  | `errors` | some not removed: they are marked with an error themselves (USINGS-011) | `removeAndSort` |
  | `otherProjects` | none removed: the projects of the file need different ones (USINGS-013) | `removeAndSort` |
  | `preprocessorDirectives` | some not sorted: preprocessor directives stand between them (USINGS-024) | both |

  At most one of the first four is there; `missingReferences` goes before `errors`, and `otherProjects` too, since nothing is removed then. A file without directives has nothing left undone. A file in no project is still sorted by the host; only the editor asks for a project.
- **USINGS-043** — **Bad answers** (as FORMAT-022). The frontend applies an answer as a whole or not at all. It refuses one with an edit that does
  not fit the text of its version, that overlaps another or is out of order, or that lies inside a character. The text stays as it is then,
  and the status bar says that the directives could not be changed. An answer nobody asked for is ignored.
  - An answer that contradicts itself is refused in the same way: a `removedCount` above 0 for `sort` or beside `noProject`,
    `missingReferences` or `otherProjects`, one of the first four names of USINGS-042 after `sort`, more than one of these four, and names in `leftUndone` that are there twice or in
    another order than there.
  - Whether the edits touch using directives only is not checked. The host is a part of Rustide and is trusted here as it is for formatting.
- **USINGS-044** — **Large files** (decision). A file of 100,000 lines and one with 1,000 directives are answered as any other. A request can be
  cancelled at any time, and work in the background of the host gives way to it.

## Measurements

None: the feature draws nothing. Capture of the options: the one that OPTCSHARP-004 names.

## Edge cases

- An empty file, and one without directives: nothing changes.
- Several directives in one line: each gets a line of its own when their order changes.
- A script (`.csx`) is in no project: the rows are gray.
- Collapsed regions stay collapsed where their code is still there.

## Out of scope

- Both commands for a project or a solution, and as a part of code cleanup or of saving.
- Moving directives into or out of a namespace; making them global.
- The other settings of the group "Using Directives": they are about adding directives.

## Open questions

1. The product may remove directives in a file with errors too. Not observed. Default: USINGS-011, which cannot lose a directive that is needed.
   **Observed 2026-12-30** (Visual Studio 2022, a sample of our own; Ctrl+R, Ctrl+G; captures in
   `plan/inspiration/observer-2026-12-30-afternoon/`): yes. Three files with the same four directives, one of them
   unnecessary and all out of order, were treated alike, although one had an error that has nothing to do with
   directives (a text assigned to an `int`) and one an unknown type name in a method: the unnecessary one was removed,
   the others were sorted, within a second, and nothing was said, not in the status bar either (2026-12-30-15-08-12.png
   without an error, 2026-12-30-15-08-32.png and 2026-12-30-15-08-35.png with the first, 2026-12-30-15-08-50.png and
   2026-12-30-15-08-52.png with the second).
   A directive for a namespace that does not exist, marked as an error, was removed as well, and the error was gone
   (2026-12-30-15-09-18.png, 2026-12-30-15-09-22.png).
   Those of `System` did not come first: `Alder.Core.Trees` stood before `System` and `System.Text`. This may be a
   setting of the operator's.
   Decided 2026-12-30: USINGS-011 follows this, but for a directive that is itself marked with an error, which stays.
