# Options: NuGet Package Manager

Observed in: Visual Studio 2022 (version not recorded), Windows; the options dialog is drawn light whatever the theme
Observer: agent session, 2026-12-18
Sources: operator-provided captures of the pages (not kept in the repository). Public documentation, as of December
2026: https://learn.microsoft.com/en-us/nuget/consume-packages/nuget-visual-studio-options,
https://learn.microsoft.com/en-us/nuget/consume-packages/package-restore and
https://learn.microsoft.com/en-us/nuget/consume-packages/package-source-mapping.

## Summary

The section NuGet Package Manager holds how packages are restored and installed, and where they come from. Most of it is
not stored in Rustide but in the NuGet configuration files, which other tools read too. This file is a catalog: it
records what the captured pages contain and what Rustide should do with each. It decides no behavior beyond that. Each
page is built in a round of its own, which turns its entry into requirements of its own.

**How to read the tables.** Rows are in the order of the page, from top to bottom. "Value seen" is the value in the
captures; it is the operator's, and not always the product's default. "—" means that nothing is known or nothing is to
be said. Choices of a list are given only where a capture shows them or the public documentation names them (marked
"documentation"). The kinds of controls are those of OPTIONS-041; a kind marked "new" is described under "New kinds of
controls". Labels that were sentences or held a product name are in our own words. "↳" marks a setting that is indented
below the one above it.

**Proposal:** keep, because NuGet is the package manager of .NET (AGENTS.md rule 4).

## Requirements

### NuGet Package Manager > General

**Proposal:** keep.

- **OPTNUGET-001** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | Package Restore | Allow NuGet to download missing packages | check box | on | — | also switches the command that restores packages on or off | `packages.download-missing` (RESTORE-030) |
  | Package Restore | Automatically check for missing packages during build in Rustide | check box | on | — | restores them when a build starts | `packages.restore-before-build` (RESTORE-031) |
  | Binding Redirects | Skip applying binding redirects | check box | off | — | off lets NuGet write them into app.config and web.config | not decided |
  | Package Management | Default package management format: | list | Packages.config | documentation: PackageReference, Packages.config | references in the project file, or in a file of their own as in old projects | not decided; PackageReference is the better default, SDK-style projects need it (proposal) |
  | Package Management | Prompt for format selection on first package install | check box | off | — | asks which of the two formats to use | not decided |
  | none | Clear All NuGet Storage | button | — | — | deletes the downloaded packages and other temporary files of NuGet | not decided |

  The button deletes files at once and cannot wait for OK; its round has to decide how (OPTIONS-041). The first two
  settings decide about downloads, so they are for the user only (OPTIONS-081, proposal).

### NuGet Package Manager > Configuration Files

**Proposal:** keep.

- **OPTNUGET-002** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | none | Configuration Files: | list of names to choose one from | three files: the user's own (path left out: private) and two that the product's installer put there for the whole computer | — | the files that count for the open solution | not decided |
  | none | a note that the first file has the highest priority | text | — | — | — | — |
  | none | a link to the manual about how the files work together | link | — | — | — | — |
  | none | Open | button | disabled | enabled with a file selected | opens the file in the editor | not decided |

### NuGet Package Manager > Package Sources

**Proposal:** keep; leave out the offline folder that the product's installer adds.

- **OPTNUGET-003** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | none | Package sources: | checklist to edit (new) | nuget.org with the address of its public index, on | each entry has a name and an address or folder | off keeps the entry but does not use it | not decided |
  | none | (a green plus, a red cross) | icon buttons over the list (new) | — | add and remove; the cross looked dimmed | — | not decided |
  | none | Machine-wide package sources: | checklist (new) | one entry, on: a folder with packages that came with the product | can only be switched on and off (documentation) | — | not decided |
  | none | Name: | text box | nuget.org | belongs to the selected entry | — | — |
  | none | Source: | text box | the address of the selected entry | a "..." button beside it picks a folder (inferred) | — | — |
  | none | Update | button | — | takes over the two texts (inferred) | — | not decided |

  Newer versions also let each source allow connections without encryption, have separate sources for reports about
  vulnerable packages, and a least age for packages (documentation). Where packages come from decides what code runs on
  the computer, so this page and the next are for the user only (OPTIONS-081, proposal).

### NuGet Package Manager > Package Source Mapping

**Proposal:** keep.

- **OPTNUGET-004** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | none | Package Source Mappings: | list to edit (new) | empty | each entry has a pattern for package names and one or more sources (documentation) | a package is only taken from the sources its pattern names | not decided |
  | none | Add | button | — | opens a window (documentation); not captured | — | not decided |
  | none | Remove; Remove All | buttons | disabled | enabled with an entry selected, or with any entry (inferred) | — | not decided |

## New kinds of controls

Not in OPTIONS-041. Sizes in image pixels at what is likely 100% display scaling, read from pixel rows and columns of
the captures.

| Kind | Pages (capture) | Look |
|---|---|---|
| Checklist to edit | Package Sources (0203) | a framed white list with two lines per entry, 35 px tall, the name above the address and a check box before both; the selected entry is filled over the whole width; below the list two text boxes for its parts and the button that takes them over |
| Icon buttons over a list | Package Sources (0203) | buttons of 28 × 28 px, 5 px apart, at the right above the list: a green plus, a red cross |
| List to edit | Package Source Mapping (0204) | a framed white list, the buttons below it, 86 × 24 px, one of them at the right end |

## Out of scope

- What the settings do beyond the short sentences in the tables; the round of each page decides it.
- The window behind Add on the page Package Source Mapping, which was not captured.
