# Options: NuGet Package Manager

Observed in: Visual Studio 2022 (version not recorded), Windows; the options dialog is drawn light whatever the theme
Observer: agent session, 2026-12-18
Sources: operator-provided captures of the pages (not kept in the repository). Public documentation, as of December
2026: https://learn.microsoft.com/en-us/nuget/consume-packages/nuget-visual-studio-options,
https://learn.microsoft.com/en-us/nuget/consume-packages/package-restore and
https://learn.microsoft.com/en-us/nuget/consume-packages/package-source-mapping. Also
https://learn.microsoft.com/en-us/nuget/reference/nuget-config-file and
https://learn.microsoft.com/en-us/nuget/consume-packages/configuring-nuget-behavior.

## Summary

The section NuGet Package Manager holds how packages are restored and installed, and where they come from. Most of it is
not stored in Rustide but in the NuGet configuration files, which other tools read too. OPTNUGET-001 to OPTNUGET-004 are a
catalog of what the captured pages contain. The requirements from OPTNUGET-010 on say how the pages work; where neither a
capture nor the documentation decides, they are decisions of 2026-12-29.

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
  | none | Clear All NuGet Storage | button | — | — | deletes the downloaded packages and other temporary files of NuGet | not implemented, so red |

  The button deletes files at once and cannot wait for OK; its round has to decide how (OPTIONS-041). The first two
  settings decide about downloads, so they are for the user only (OPTIONS-081, proposal).

### NuGet Package Manager > Configuration Files

**Proposal:** keep.

- **OPTNUGET-002** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | none | Configuration Files: | list of names to choose one from | three files: the user's own (path left out: private) and two that the product's installer put there for the whole computer | — | the files that count for the open solution | OPTNUGET-012, OPTNUGET-030 |
  | none | a note that the first file has the highest priority | text | — | — | — | — |
  | none | a link to the manual about how the files work together | link | — | — | — | not implemented, so red: there is no manual yet |
  | none | Open | button | disabled | enabled with a file selected | opens the file in the editor | OPTNUGET-030 |

### NuGet Package Manager > Package Sources

**Proposal:** keep; leave out the offline folder that the product's installer adds.

- **OPTNUGET-003** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | none | Package sources: | checklist to edit (new) | nuget.org with the address of its public index, on | each entry has a name and an address or folder | off keeps the entry but does not use it | OPTNUGET-017 |
  | none | (a green plus, a red cross) | icon buttons over the list (new) | — | add and remove; the cross looked dimmed | — | OPTNUGET-014, OPTNUGET-016 |
  | none | Machine-wide package sources: | checklist (new) | one entry, on: a folder with packages that came with the product | can only be switched on and off (documentation) | — | OPTNUGET-017 |
  | none | Name: | text box | nuget.org | belongs to the selected entry | — | OPTNUGET-015 |
  | none | Source: | text box | the address of the selected entry | a "..." button beside it picks a folder (inferred) | — | OPTNUGET-015 |
  | none | Update | button | — | takes over the two texts (inferred) | — | OPTNUGET-015 |

  Newer versions also let each source allow connections without encryption, have separate sources for reports about
  vulnerable packages, and a least age for packages (documentation). Rustide keeps such entries of a file and does not show
  them. Where packages come from decides what code runs on the computer: OPTNUGET-041.

### NuGet Package Manager > Package Source Mapping

**Proposal:** keep.

- **OPTNUGET-004** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | none | Package Source Mappings: | list to edit (new) | empty | each entry has a pattern for package names and one or more sources (documentation) | a package is only taken from the sources its pattern names | OPTNUGET-031 |
  | none | Add | button | — | opens a window (documentation); not captured | — | OPTNUGET-031, without a window |
  | none | Remove; Remove All | buttons | disabled | enabled with an entry selected, or with any entry (inferred) | — | OPTNUGET-032 |

### How the three pages work

- **OPTNUGET-010** — **Nothing is written before OK.** The pages Configuration Files, Package Sources and Package Source Mapping show
  the files as they were read when the first of them was shown, and share one set of changes (OPTIONS-077). OK writes them in
  the background, Cancel forgets them. Until the files are read, a page says so; if they cannot be read, it says why.
- **OPTNUGET-011** — **Text in the boxes that was not taken over** with Update or Add is taken over when another entry is selected, a new
  one is begun or OK is chosen. If it is wrong, the reason stands below the box, the text stays, and the window stays open. A new source
  without an address is given up without a word.
- **OPTNUGET-012** — **Which files count** is NuGet's answer, which the host gives (`listPackageFilesRequest`, NUGET-063): for the folder of
  the open solution, or without one for the user and the computer. The file with the highest priority comes first. The host names only the
  paths and which files are for the whole computer; Rustide reads the files itself, so that no account goes through the
  protocol. The host is one of its own, which ends after its answer.
- **OPTNUGET-013** — **Where a change is written.** An entry that exists is changed in the file that has it. A new one goes to the file of the
  user, or to the closest file that clears the entries of all files below it (`<clear />`), because it would not count anywhere
  else. A file for the whole computer is never written. Everything else in a file stays byte for byte: comments, line ends, encoding and unknown entries.
- **OPTNUGET-014** — **Add** (the plus) empties the boxes for a new source with the name "Package source", or the next free name with a
  number. Update puts it into the list, switched on. A source needs a name that no other one has, in whatever capitals, and an address with
  `http` or `https` or a full path of a folder.
- **OPTNUGET-015** — **Name and Source** change the selected source with Update. A new name is also changed where the file switches the source off, in
  its account and in the mapping. The "..." button chooses a folder with the dialog of the system.
- **OPTNUGET-016** — **Remove** (the cross) takes the selected source out of its file. An account that the file has for it stays there, so that nothing
  secret is lost, and is told to nobody.
- **OPTNUGET-017** — **The check box** switches a source on and off, also one for the whole computer, which is written where new entries go (OPTNUGET-013). This is
  the only change that such a source allows.
- **OPTNUGET-018** — **The order** is that of the entries in the files. Two arrows beside the cross, and Ctrl+Up and Ctrl+Down, move the selected source past
  its neighbor in the same file. They are disabled where there is none.
- **OPTNUGET-019** — **A file is never written blindly.** A file that is not valid, that cannot be read or written, that another program has
  changed since it was read, or that has unsaved changes in a tab stays as it is. The status bar says why, or the page if it cannot be
  read. If a change needs several files and one cannot be written, the others get their former text back. Messages name a file, never its contents.
- **OPTNUGET-020** — **Accounts.** An address with an account and password in it is shown without them, and they stay in the file when anything else is changed.
  Changing the server of a source that has an account is refused, and so is giving a source a name for which a file still holds
  one: otherwise the password would go to another server. Accounts appear in no message, log or state.
- **OPTNUGET-021** — **The open NuGet windows follow**: once a change is written, they list the sources again and ask those that count now.
- **OPTNUGET-022** — **The gear** of the NuGet window (NUGET-005) opens Package Sources.
- **OPTNUGET-030** — **Configuration Files** lists the full paths. Open opens the selected one in an ordinary tab, behind the options window.
- **OPTNUGET-031** — **A mapping** has a pattern, the box "Pattern:", and at least one ticked source in the list below it. Selecting an entry fills both.
  Add takes them over; a pattern that is in the list already gets the ticked sources instead of its former ones. A pattern is a
  name, a beginning followed by a star, or a star alone (documentation).
- **OPTNUGET-032** — **Remove** takes the selected pattern out, **Remove All** all of them.

### Commands and agents

- **OPTNUGET-040** — **Commands that change the files at once**, without the options window, each of them headless and through MCP:
  `packages.add-source`, `packages.change-source`, `packages.remove-source`, `packages.switch-source`, `packages.move-source`,
  `packages.map-source` and `packages.unmap-pattern`. They return a number; the state `packages.sources` says under that number whether
  the change still runs or why nothing was changed. One change is written at a time. `packages.read-sources` only reads the files.
- **OPTNUGET-041** — **Permissions.** A new or changed source decides from where code comes that a build runs, so each of the changes needs Run Programs
  and Ask Package Sources, as a change of packages does (NUGET-043). An agent changes only files in the folders it may use, so usually not
  the file of the user. Reading needs none. The commands of the pages are for the user only (OPTIONS-080).
- **OPTNUGET-042** — **The state `packages.sources`** has the sources in their order with name, place, whether they are on and whether they are for the
  whole computer, and the mapping, as Rustide has read or written them last. A place is a folder, or the scheme, host and port of a server, because
  the rest of an address can hold a key (NUGET-061); a name that is an address is told in the same way. In `options.window` an address that is being typed is
  withheld, and a configuration file has only its name, because its folder can tell who uses the computer.

## New kinds of controls

Not in OPTIONS-041. Sizes in image pixels at what is likely 100% display scaling, read from pixel rows and columns of
the captures.

| Kind | Pages (capture) | Look |
|---|---|---|
| Checklist to edit | Package Sources (0203) | a framed white list with two lines per entry, 35 px tall, the name above the address and a check box before both; the selected entry is filled over the whole width; below the list two text boxes for its parts and the button that takes them over |
| Icon buttons over a list | Package Sources (0203) | buttons of 28 × 28 px, 5 px apart, at the right above the list: a green plus, a red cross |
| List to edit | Package Source Mapping (0204) | a framed white list, the buttons below it, 86 × 24 px, one of them at the right end |

## Out of scope

- What the red settings do beyond the short sentences in the tables; the round that builds them decides it.
- The window behind Add on the page Package Source Mapping, which was not captured. OPTNUGET-031 does without it.
- Signing in to a source, and storing accounts: Rustide only keeps those that a file has (NUGET-059).
