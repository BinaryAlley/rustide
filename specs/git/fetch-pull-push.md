# Fetch, pull, push and sync

Observed in: Visual Studio 2022 (version not recorded), Windows, Dark theme as captured
Observer: agent session, 2026-12-18
Sources: operator-provided captures of the product (not kept in the repository): the buttons of the Git Changes window;
its "..." menu open, with the submenus Fetch from, Pull from and Show Toolbar Actions open once each;
https://learn.microsoft.com/en-us/visualstudio/version-control/git-fetch-pull-sync,
https://learn.microsoft.com/en-us/visualstudio/version-control/git-push-remote and
https://learn.microsoft.com/en-us/visualstudio/version-control/git-settings (pages dated 2026-10-08);
https://learn.microsoft.com/en-us/visualstudio/version-control/git-resolve-conflicts (page dated 2026-10-15) with its
published screenshot of a refused push; https://git-scm.com/docs/git-push

## Summary

Four buttons beside the branch box exchange commits with a server: Fetch looks for new commits, Pull brings them into
the branch, Push sends the own ones, and Sync pulls and then pushes. The "..." menu beside them offers the same for a
chosen remote, and some commands for the whole repository. How these operations show progress, are cancelled and
report failures, and that Rustide never handles passwords, is in [shared-behavior.md](shared-behavior.md)
(GITBASE-030 to GITBASE-042), which also explains the stages, the sources and the example names. Colors:
THEMEDARK-164.

## Requirements

### The buttons

- **GITREMOTE-001** (stage 4) — To the right of the branch box are, from left to right (capture; public documentation
  for the names):

  | Button | Glyph | What it does |
  |---|---|---|
  | Fetch | arrow pointing down with a dotted shaft | GITREMOTE-030 |
  | Pull | arrow pointing down | GITREMOTE-032 |
  | Push | arrow pointing up from a line | GITREMOTE-040 |
  | Sync | two arrows chasing each other in a circle | GITREMOTE-050 |
  | "..." | three dots | the menu of GITREMOTE-020 |

  Enabled glyphs are light gray, disabled ones dark gray (capture). Under the pointer a button looks as GITCHANGES-007
  says (inferred).
- **GITREMOTE-002** (stage 4) — The "Show Toolbar Actions" submenu hides and shows each of the four buttons (capture:
  four rows, each with a check mark). A hidden button gives its room to the branch box (inferred). The choice is kept
  over a restart (ADR 0004) (decision).
- **GITREMOTE-003** (stage 1) — Until stage 4 the four buttons are shown and marked as not implemented (GITBASE-070).
  The "..." button opens its menu from stage 1 on, so that its red rows can be seen; the button itself is red as long
  as no row in the menu works, as NOTDONE-002 says for menus (decision).

### When they are enabled

- **GITREMOTE-010** (stage 4) — The capture shows a branch with 120 outgoing and 0 incoming commits, where Fetch and
  Push are enabled, Pull and Sync disabled, and where the glyph of the branch has no green disc. Published screenshots
  show all four enabled with 0 and 0 for a branch with the disc, and the same two disabled for one without. So
  (inferred):

  | Situation | Fetch | Pull | Push | Sync |
  |---|---|---|---|---|
  | The branch follows one on the server (observed) | yes | yes | yes | yes |
  | It follows none (observed) | yes | no | yes | no |
  | No branch is checked out | yes | no | no | no |
  | The repository has no remote | no | no | no | no |
  | A merge or the like is in progress (observed) | no | no | no | no |

  Without a remote the product shows one button with the text "Push" instead of the four, about 74 × 22 px, and "..."
  after it (observed); Rustide keeps the four, disabled, unless the operator decides otherwise (open question 5). An
  operation that is running disables all four (GITBASE-030).

### The "..." menu

- **GITREMOTE-020** (stage 4, or the stage in the table) — The menu (capture):

  | Row | Label | Icon | What it does | Stage |
  |---|---|---|---|---|
  | 1 | Fetch from ▸ | none | a submenu with the remotes; fetches from the chosen one | 4 |
  | 2 | Pull from ▸ | none | the same for Pull | 4 |
  | 3 | Push to ▸ | none | the same for Push | 4 |
  | 4 | Sync (Pull then Push) with ▸ | none | the same for Sync | 4 |
  | 5 | Push All Tags (--tags) to ▸ | none | pushes the tags the remote does not have (GITREMOTE-046) | 4 |
  | 6 | Manage Remotes... | gear, light gray | GITREMOTE-060 | 4 |
  | — | | | | |
  | 7 | New Branch... | branch with a gold star burst | GITBRANCH-040 | 3 |
  | 8 | Manage Branches | archive box with a red-orange mark | the Git Repository window (GITHISTORY-001) | 6 |
  | — | | | | |
  | 9 | Open in Browser | globe, blue | the repository's page at its hosting service | 4 |
  | 10 | Open in File Explorer | open folder with an arrow, gold and blue | the repository's top folder in the system's file manager | 2 |
  | 11 | Open in Command Prompt | small window with a prompt mark, light gray | a terminal in the repository's top folder | 2 |
  | — | | | | |
  | 12 | Show Toolbar Actions ▸ | none | GITREMOTE-002 | 4 |

  Row 9 is missing when the server is no hosting service with a page of its own, here a folder on the same computer
  (observed). The remotes are listed by name (capture with one, "origin"; the order is inferred). When the button for an
  operation is disabled, its submenu still opens and its remotes are disabled (capture: Pull from). Submenus open to the
  left when there is no room at the right of the screen (capture), their right border lying over the parent menu's left
  one. The open submenu's parent row is highlighted as in MENUBAR-014 (capture).
- **GITREMOTE-021** (stage 4) — **Open in Browser** works out the page from the address of the remote the branch
  follows, or else of "origin": the same host and path over HTTPS, without user name and password. It is disabled when
  the address is no web or SSH address of a host (inferred). The address can come from a stranger: only a whole address of a web page is given
  to the browser, and never through a shell, which would run what stands behind a `&` (decision, 2026-12-28). Nothing is sent before the browser opens the page.
- **GITREMOTE-022** (stage 2) — Rows 10 and 11 start the program the operating system has for it, away from the UI
  thread. On other systems than Windows their labels are "Open in File Manager" and "Open in Terminal" (decision).

### Fetch and pull

- **GITREMOTE-030** (stage 4) — **Fetch** gets the new commits and branches of the remote without changing the branch
  or any file (public documentation). Afterwards the number of incoming commits is up to date, and the message bar says
  what came, for example "Fetched from origin: 3 new commits for main." or "Fetched from origin: nothing new."
  (decision; the product says nothing when nothing is new, observed). While it runs, the line under the branch box says
  that the fetch has begun, the four buttons give way to a "Cancel" button, and the Commit button is disabled
  (observed). Branches that were deleted on the server are removed from the list only if the user's Git configuration
  says so (public documentation: `fetch.prune`).
- **GITREMOTE-031** (stage 4) — **Which remote:** the one the branch follows; without one, the only remote there is, or
  "origin" (inferred). Rustide never contacts a server on its own: it does not fetch at start or from time to time
  (decision, open question 1).
- **GITREMOTE-032** (stage 4) — **Pull** fetches and then brings the incoming commits into the branch: by merging, or
  by rebasing if the user's configuration says so (public documentation: `pull.rebase`; unset means merging). When the
  branch has no commits of its own, it only moves forward.
- **GITREMOTE-033** (stage 4) — **Pull with uncommitted changes**: Git refuses only when they are in the way, or when
  it is to rebase. Rustide then does as GITBRANCH-022 says (inferred).
- **GITREMOTE-034** (stage 4) — **Pull that meets conflicts** ends with the message "Pull stopped: 2 files have
  conflicts." in the bar and the sections of [conflicts.md](conflicts.md) (public documentation). That is a result, not
  a failure.

### Push

- **GITREMOTE-040** (stage 4) — **Push** sends the outgoing commits (public documentation). When the branch follows
  none on the server, it creates one of the same name there and makes the branch follow it (inferred). Afterwards the
  message bar says "Pushed feature/cart-total to origin." (inferred). Push does not ask (public documentation: one
  button does it).
- **GITREMOTE-041** (stage 4) — **Which remote:** the one set in the user's configuration for pushing, then as
  GITREMOTE-031 (inferred).
- **GITREMOTE-042** (stage 4) — **When the server has commits the branch does not have**, the push is refused, and a
  dialog, "Git - Push failed", says that the server's branch is ahead and has to be pulled first, and points to the
  Output window (observed). Its buttons are "Pull then Push", the default (public documentation), "Pull" and "Cancel"
  (observed). It comes also when the fetched state already says so, since the product tries the push all the same
  (observed). While a push or a checkout runs for longer, the product shows a balloon at the status bar's left end that
  names the task (observed); Rustide names it in the status bar (GITBASE-031). With force push switched on, "Force Push"
  takes the place of "Pull".
- **GITREMOTE-043** (stage 4) — **Force push is off** until the user switches it on (public documentation: the setting
  "Enable push --force-with-lease"). While there is no settings window, it is the setting `git.allow-force-push` in the
  settings file (ADR 0004), and the dialog does not mention it (decision).
- **GITREMOTE-044** (stage 4) — **A force push asks first** (GITBASE-060), in a second dialog: it names the branch and
  the remote, and lists the commits that will disappear from the server, with their authors. It replaces the server's
  branch only if that is still at the commit Rustide last showed, and refuses otherwise (public documentation:
  `--force-with-lease`). Because any program may have fetched in between, it also requires that the fetched commits
  were part of the branch at some time, where the installed Git can check that (public documentation:
  `--force-if-includes`) (decision).
- **GITREMOTE-045** (stage 4) — Everything else a server refuses, such as a protected branch, is a failure with the
  server's own message (GITBASE-035) (decision).
- **GITREMOTE-046** (stage 4) — **Push All Tags** sends all tags the remote does not have. Tags that differ from the
  server's are refused by Git and named in the message (public documentation of Git).

### Sync

- **GITREMOTE-050** (stage 4) — **Sync** pulls and then pushes (public documentation). When the pull fails or stops
  with conflicts, nothing is pushed, and the message says so (inferred). Progress and Cancel treat it as one operation
  (decision).

### Remotes

- **GITREMOTE-060** (stage 4) — **Manage Remotes...** opens the list of the repository's remotes with the buttons
  "Add", "Remove" and "Edit" (observed: the page "Remotes" of the repository's settings in the options window). Above
  the list are the repository's name and its path as a link; each remote shows its name in bold and, below it, the
  addresses for fetching and for pushing; Remove and Edit are disabled until one is selected (observed). Until Rustide
  has an options window it is a dialog of its own, with a table of name, address for fetching and address for pushing
  (decision). Add and Edit ask for these three, the third being the same as the second unless it is changed. Remove asks
  first and says that the branches seen on that server will no longer be listed (decision).

### Automation

- **GITREMOTE-070** (stage 4, or the stage in the table) — Commands. `remote` is a remote's name; without it
  GITREMOTE-031 and GITREMOTE-041 choose:

  | Command | Arguments | Stage |
  |---|---|---|
  | `git.fetch`, `git.pull`, `git.push`, `git.sync` | `remote` | 4 |
  | `git.push-tags` | `remote` | 4 |
  | `git.force-push` | `remote`; registered but disabled while GITREMOTE-043 says off; after its question | 4 |
  | `git.manage-remotes` | | 4 |
  | `git.add-remote`, `git.edit-remote`, `git.remove-remote` | `remote`, `address`, `push-address` | 4 |
  | `git.toggle-toolbar-action` | `action`: `fetch`, `pull`, `push` or `sync` | 4 |
  | `git.open-in-browser` | | 4 |
  | `git.open-in-file-manager`, `git.open-in-terminal` | | 2 |

- **GITREMOTE-071** (stage 4) — **State `git.remotes`**: the remotes with name and addresses, without secrets
  (GITBASE-036), and which one Fetch and Push would use. The buttons, with their command, tooltip, whether each is
  shown, enabled and implemented, are in `git.changes`, and the open menu's rows as NOTDONE-006 says.
- **GITREMOTE-072** (stage 4) — **An agent does not push, pull or sync** until the user has turned it on
  (GITBASE-087; operator, 2026-12-18); it may fetch. Once turned on, an agent's push uses the person's credentials and
  shows in the message bar, so that a person at the screen sees it (decision). The
  refusal of GITREMOTE-042 and the question of GITREMOTE-044 reach the agent as questions
  (GITBASE-084).

## Icons

Rustide draws its own glyphs (AGENTS.md rule 16), 16 px, at every supported scale, each also in the disabled gray.

| Glyph | What the product shows (for metaphor and color only) | Rustide's drawing |
|---|---|---|
| Fetch | A thin arrow pointing down, its shaft a row of dots. | Our own arrow with a dashed shaft and a solid head. |
| Pull | The same with a solid shaft. | Our Fetch arrow with a solid shaft. |
| Push | An arrow pointing up, standing on a line. | Our Pull arrow turned, above a tray. |
| Sync | Two curved arrows in a circle. | Our own two half rings with solid heads. |
| Manage remotes | A gear. | Our gear. |
| Open in browser | A blue globe with a small arrow. | Our own globe with our own arrow. |
| Open in file manager | An open gold folder with a blue arrow. | Our Open File glyph. |
| Open in terminal | A small window with a prompt mark. | Our terminal glyph. |

## Measurements

Image pixels at 100% display scaling (inferred). The buttons are in git-changes.md.

| Item | Value | How measured |
|---|---|---|
| "..." menu | 238 × 285 px, twelve rows and three separators; its top border 11 px below the dots | pixel row and column |
| Push refused dialog | 425 × 153 px; title bar #2E2E2E, fill #242424, 1 px border #707070 | window size, most common pixel (observed) |
| Submenu with one remote | 126 px wide | pixel row |
| Show Toolbar Actions submenu | 206 × 94 px, four rows; check mark 8 × 8 px, 18 px from the left border | pixel row and column |

Rows, columns and separators are those of CTXMENU-001 to CTXMENU-009, also in the submenus.

## Edge cases

- **The branch on the server was deleted**: the branch then follows one that is gone; the counts show as for a branch
  that follows none, and the tooltip says that the server's branch is gone (decision).
- **No network**: the operation fails with Git's message, at the latest when Git gives up; Cancel works before that.
- **A push of a very large commit**: progress shows as GITBASE-031 says, and typing is not slowed down.
- **The user closes the credential helper's window**: a failure with Git's message (GITBASE-041).

## Out of scope

- Pull requests and the link to create one after a push.
- The dialog for several repositories at once (stage 7).
- The other Git settings.

## Open questions

1. Should Rustide look for new commits on the server by itself, for example every few minutes? *Answered
   (operator, 2026-12-18):* no, only when the user or an agent asks.
2. Please capture the Git Changes window of a repository that has no remote. *Answered (observed, 2026-12-18):* the
   branch box, then a button "Push" and "..."; the line below shows a ring, the glyph of a commit, with the number of
   commits, and "View all commits" (GITREMOTE-010).
3. *Answered (operator, 2026-12-18):* agents do not push by default (GITBASE-087).
4. Please open Manage Remotes... and capture the page. *Answered (observed, 2026-12-19):* GITREMOTE-060.
5. For the operator: without a remote, should Rustide show the product's one "Push" button, which offers to make a
   repository on a server, instead of the four disabled ones? Default: no, since making one there is a later stage.
