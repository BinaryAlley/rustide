# Git menu

Observed in: Visual Studio 2022 (version not recorded), Windows, Dark theme; from published material and, marked
**observed**, on solutions of our own
Observer: agent sessions, 2026-12-18 and 2026-12-19
Sources: https://learn.microsoft.com/en-us/visualstudio/version-control/git-fetch-pull-sync,
https://learn.microsoft.com/en-us/visualstudio/version-control/git-settings and
https://learn.microsoft.com/en-us/visualstudio/version-control/git-create-repository (pages dated 2026-10-08) with
their published screenshots of the open menu. No operator capture shows this menu yet.

## Summary

Git is the fourth menu of the menu strip (MENUBAR-001, access key G). It gathers the commands that concern the whole
repository, for users who go through the menus, and repeats what the Git Changes window offers. The strip and the look
of its menus are in [../shell/menu-bar.md](../shell/menu-bar.md). Stages, sources and example names are explained in
[shared-behavior.md](shared-behavior.md).

## Requirements

- **GITMENU-001** (stage 1) — The menu holds, in this order (public documentation: published screenshots; icons
  described as in MENUBAR-020):

  | Row | Label | Icon | What it does | Stage |
  |---|---|---|---|---|
  | 1 | Clone Repository... | arrow pointing down into a tray | as File > Clone Repository... (MENUBAR-020) | 7 |
  | 2 | Create Git Repository... | red-orange diamond with a gold star burst | GITMENU-004; only while the solution is in no repository (observed) | 7 |
  | 3 | Local Repositories... ▸ | none | the repositories Rustide has seen, to switch to one | 7 |
  | — | | | | |
  | 4 | Commit or Stash... | none | shows the Git Changes window, focus in the message box (inferred) | 1 |
  | — | | | | |
  | 5 | Fetch | as the button | GITREMOTE-030 | 4 |
  | 6 | Pull | as the button | GITREMOTE-032 | 4 |
  | 7 | Push | as the button | GITREMOTE-040 | 4 |
  | 8 | Sync (Pull then Push) | as the button | GITREMOTE-050 | 4 |
  | — | | | | |
  | 9 | New Branch... | branch with a gold star burst | GITBRANCH-040 | 3 |
  | 10 | View Branch History | clock with an arrow | the Git Repository window at the current branch | 6 |
  | 11 | Manage Branches | archive box with a red-orange mark | the Git Repository window | 6 |
  | — | | | | |
  | 12 | Open in File Explorer | open folder with an arrow | GITREMOTE-022 | 2 |
  | 13 | Open in Command Prompt | small window with a prompt mark | GITREMOTE-022 | 2 |
  | — | | | | |
  | 14 | Manage Remotes... | gear | GITREMOTE-060 | 4 |
  | 15 | Settings | gear | the Git pages of the options window | 7 |

  Between rows 11 and 12 the product has a submenu named after the hosting service of the repository. Rustide leaves it
  out until it has such a feature (GITBASE-071). In a repository without a remote, row 2 of the product puts the
  repository on a server instead, with three dots after its label, and rows 5 to 8 are disabled (observed). With a
  remote, row 2 is not there (observed).
- **GITMENU-002** (stage 1) — **When rows are enabled:** rows 1, 3 and 15 always; row 4 while there is a usable
  repository; the others as the same command elsewhere (inferred). In the product rows 4 and 11 stay enabled for a
  solution in no repository, and rows 5 to 10 and 12 to 14 are disabled (observed). Rows of a later stage are red,
  whether or not there is a repository (NOTDONE-001).
- **GITMENU-003** (stage 1) — The menu belongs to the Git feature: it fills the strip's menu through the extension
  point for menus, and the strip holds no list of Git's commands. Without the feature the menu is empty (AGENTS.md
  rules 57 and 60; decision). No row has a shortcut in the published screenshots; access keys inside the menu were not
  seen.
- **GITMENU-004** (stage 7) — **Create Git Repository...** and **Clone Repository...** open dialogs that need their own
  spec. What is known (public documentation): creating offers a local repository only, or one with a remote at a
  hosting service, and a template for `.gitignore`.
- **GITMENU-005** (stage 1) — **Automation:** the menu's rows are in `shell.menus` (NOTDONE-006). Its commands are
  those of the other Git specs, `git.create-repository`, `git.show-local-repositories`, `git.commit-or-stash`,
  `git.manage-branches` and `git.show-settings`. Row 1 is the command of File > Clone Repository..., row 4 is
  `git.commit-or-stash`, which shows the Git Changes window with the focus in its message box (GITCHANGES-002), and
  row 11 is `git.manage-branches` (decision, 2026-12-20). Row 3 is a submenu with no rows until stage 7, drawn in the
  red until then (GITMENU-002), and its command `git.show-local-repositories` is in the registry. Row 10 is the command
  of View > Git Repository, `view.git-repository`, shown under the label "View Branch History" rather than the
  command's own label; it shows the command's shortcut Ctrl+0, Ctrl+R, and the View menu's row of the command has the
  icon `view-history` (decision, 2026-12-20).

## Icons

As in the other Git specs. Row 2's drawing is our own repository glyph with the star of our New Project glyph, **not**
Git's logo.

## Edge cases

- **No solution open**: rows 4 to 14 are disabled (decision; in the product the repository of the closed solution stays
  in use, and they work for it, observed).

## Out of scope

- The dialogs of rows 1 to 3 and the settings pages.

## Open questions

1. Please capture the Git menu open, with the operator's repository and, if easy, with a solution that is in no
   repository. *Answered in part (observed, 2026-12-18):* the rows and icons of GITMENU-001 are right, seen in a
   repository of our own without a remote. *A solution in no repository (observed,
   2026-12-19):* GITMENU-001 and GITMENU-002.
