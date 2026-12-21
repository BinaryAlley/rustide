# Options: Source Control

Observed in: Visual Studio 2022 (version not recorded), Windows; the options dialog is drawn light whatever the theme
Observer: agent session, 2026-12-18
Sources: operator-provided captures of every page of the section (not kept in the repository). Public documentation, as
of December 2026: https://learn.microsoft.com/en-us/visualstudio/version-control/git-settings

## Summary

The section Source Control holds the settings for Git: those kept in Git's own configuration, for the user and for the
open repository, and those of the program itself. This file is a catalog: it records what the captured pages contain and
what Rustide should do with each. It decides no behavior beyond that. Each page is built in a round of its own. How to
read the tables is explained in [environment.md](environment.md).

**Proposal:** keep, without the page Plug-in Selection.

## Requirements

### Source Control > Plug-in Selection

**Proposal:** leave out, because Git is the only system Rustide knows. Should another one come, the page comes with it.

- **OPTSOURCE-001** (stage: none) — The page holds one list, the system for source control in use, with Git chosen.

### Source Control > Git Global Settings

**Proposal:** keep.

- **OPTSOURCE-002** (stage: its own round) — The page holds these settings. Those marked "Git" are kept in the user's
  Git configuration, not in Rustide's settings (documentation):

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | none | User name: | text box | left out: private | Git: `user.name` | — | Git's configuration is used (GITBASE-044) |
  | none | Email: | text box | left out: private | Git: `user.email` | — | as above |
  | none | Default location: | text box with a "..." button | left out: private (a folder for sources in the user's home folder) | — | the folder repositories are cloned into | not decided (GITMENU-004) |
  | none | Default branch name: | text box | empty | — | the first branch of new repositories; empty takes Git's | not decided (GITMENU-004) |
  | none | Prune remote branches during fetch: | list | Unset | True, False, Unset; Git: `fetch.prune` | forgets branches that were deleted on the server | follows Git's configuration (GITREMOTE-030) |
  | none | Rebase local branch when pulling: | list | Unset | True, False, Merges, Unset; Git: `pull.rebase` | own commits are put on top of the fetched ones instead of merging | follows Git's configuration (GITREMOTE-032) |
  | none | Cryptographic network provider: | list | Unset | OpenSSL, Secure Channel, Unset; Git: `http.sslBackend` | — | Git's configuration is used (GITBASE-044); the second choice exists only on Windows |
  | none | Credential helper: | list | Unset | one named helper, or Unset; Git: `credential.helper` | what gives Git the password for a server | Git's configuration is used |
  | none | Close open solutions not under Git when opening a repository: | list | Yes | Yes, No, Always ask | — | not decided |
  | none | Automatically activate multiple repositories (requires solution reload): | list | Yes | Yes; Yes, include submodules; No | whether several repositories of one solution can be used at once | one repository until stage 7 ([../../git/shared-behavior.md](../../git/shared-behavior.md)) |
  | none | Enable download of author images from 3rd party source | check box | off | — | — | setting `git.download-author-images`, on by default (operator's product shows author pictures, 2026-12-21); fetches GitHub pictures for noreply addresses, looks up GitHub accounts of other commit addresses through GitHub's public commit API when a remote is on github.com, and falls back to Gravatar pictures as GITHISTORY-035 says; the Source Control page of the options window is still to be built |
  | none | Clear image cache | link, below the one above | — | — | — | not yet: pictures are kept only while Rustide runs, so there is no disk cache to clear |
  | none | Commit changes after merge by default | check box | on | — | — | planned as on (GITBRANCH-060) |
  | none | Enable push --force-with-lease | check box | off | — | allows replacing the server's branch | as off (GITREMOTE-043); for the user only (OPTIONS-081) |
  | none | Open folder in Solution Explorer when opening a Git repository | check box | on | — | — | not decided |
  | none | Automatically load the solution when opening a Git repository | check box | on | — | — | not decided; opening a solution can run commands, so ADR 0006 applies |
  | none | Automatically check out branches with double-click or Enter key | check box | off | — | — | as off, for the user only (GITHISTORY-017) |
  | none | Restore the Git Repository window on restart | check box | off | — | — | not decided |
  | Tools | Diff Tool: | text with a link to change it (new) | None | Git: `diff.tool`; the link chooses the program itself | which program shows differences | not decided |
  | Tools | Merge Tool: | text with a link to change it (new) | None | Git: `merge.tool`; as above | which program resolves conflicts | not decided |
  | Version | the name and version of the Git in use | text | a version number | — | — | — |

  Other choices that go to this page are in OPTIONS-079.

### Source Control > Git Repository Settings > General

**Proposal:** keep.

- **OPTSOURCE-003** (stage: its own round) — The page is about the open repository and holds these settings. What it
  looks like without an open repository was not captured:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | none | Repository: | text | left out: private | the repository's name | — | — |
  | none | Path: | text with a link | left out: private | what the link opens was not captured | — | — |
  | none | a sentence: these settings go before the global ones | text | — | — | — | — |
  | none | User name: | text box | left out: private | Git: `user.name` of the repository | — | as OPTSOURCE-002 |
  | none | Email: | text box | left out: private | Git: `user.email` of the repository | — | as OPTSOURCE-002 |
  | none | Prune remote branches during fetch: | list | Unset | as OPTSOURCE-002, for the repository | — | as OPTSOURCE-002 |
  | none | Rebase local branch when pulling: | list | Unset | as OPTSOURCE-002, for the repository | — | as OPTSOURCE-002 |
  | none | Enable commit graph for better Git performance: | list | True | True, False, Unset | Git keeps a file that makes reading the history faster; making it takes minutes in a large repository | not decided |
  | none | More Info | link | — | opens the documentation (inferred) | — | — |
  | Tools | Diff Tool: | text with a link to change it (new) | None | as OPTSOURCE-002, for the repository | — | not decided |
  | Tools | Merge Tool: | text with a link to change it (new) | None | as OPTSOURCE-002, for the repository | — | not decided |
  | Git files | Ignore file: | text, the file's name dimmed, and a button | `.gitignore`, button "Edit" | the button reads "Add" while there is no such file | creates the file, or opens it in the editor | not decided; GITCHANGES-065 writes to it |
  | Git files | Attributes file: | as above | `.gitattributes`, button "Edit" | as above | as above | not decided |

### Source Control > Git Repository Settings > Remotes

**Proposal:** keep.

- **OPTSOURCE-004** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | none | Repository: and Path: | as on the page General | left out: private | — | — | — |
  | none | (the list of remotes) | list to edit (new); each entry three lines: the name in bold, "Fetch:" with the address, "Push:" with the address | one entry, "origin"; addresses left out: private | — | — | GITREMOTE-060 shows the same in a dialog until this page exists |
  | none | Add | button below the list | enabled | opens a dialog, not captured (inferred) | — | GITREMOTE-060 |
  | none | Remove | button | disabled | needs a selection | — | GITREMOTE-060; asks first |
  | none | Edit | button | disabled | needs a selection | — | GITREMOTE-060 |

## New kinds of controls

Not in OPTIONS-041. The list to edit is described in [environment.md](environment.md).

| Kind | Pages | Look |
|---|---|---|
| Text with a link to change it | Git Global Settings, Git Repository Settings > General | one line: the label, the present value dimmed, a thin vertical line, and a link that sets the value |

On Git Global Settings the lists stand at the right edge of the page, far from their labels; Rustide puts them as on all
other pages (OPTIONS-040).

## Edge cases

- **No repository is open**: the two pages of Git Repository Settings in that state were not captured.
- **Git's configuration is changed by another program while the window is open**: as OPTIONS-043.

## Out of scope

- The dialogs for adding and editing a remote (GITREMOTE-060).
- Settings of Git that no page shows.
