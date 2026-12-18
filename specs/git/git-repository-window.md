# Git Repository window

Observed in: Visual Studio 2022 (version not recorded), Windows, Dark theme as captured
Observer: agent session, 2026-12-18; revised by an agent session, 2026-12-18, from the capture of the options page and
the operator's decision on the defaults (GITHISTORY-017)
Sources: an operator-provided capture of the product (not kept in the repository): the window as a tab among the
documents, at a branch with 120 outgoing commits, no commit details shown;
https://learn.microsoft.com/en-us/visualstudio/version-control/git-browse-repository (page dated 2026-10-13) and
https://learn.microsoft.com/en-us/visualstudio/version-control/git-manage-repository (page dated 2026-10-08) with their
published screenshots; https://learn.microsoft.com/en-us/visualstudio/version-control/git-settings (page dated
2026-10-08)

## Summary

The Git Repository window shows the whole repository: its branches and tags at the left, and at the right the history
of the chosen branch as a graph with one row for each commit. A user opens it to see what has happened, to look into a
commit, and to undo, move or copy commits. It is stage 6 as a whole; until then everything that opens it is marked as
not implemented. Stages, sources and example names are explained in [shared-behavior.md](shared-behavior.md). Colors:
THEMEDARK-175 to THEMEDARK-183.

## Requirements

### Window

- **GITHISTORY-001** (stage 6) — **View > Git Repository**, Ctrl+0, Ctrl+R (MENUBAR-024, public documentation), Git >
  View Branch History, Manage Branches and "View all commits" open it. It is a tool window that opens as a tab among
  the documents (capture; inferred as a default) and can be docked as any other.
- **GITHISTORY-002** (stage 6) — Its title is "Git Repository - ", the repository's name and the current branch in
  parentheses, for example "Git Repository - Shop (main)"; the tab shortens a long one in the middle (capture). In the
  document well its tab has the accent color, not the color of a file's tab: a 2 px violet line above the tab and along
  the well, a dark gray fill, and a bold near-white label (capture; THEMEDARK-182).
- **GITHISTORY-003** (stage 6) — The window has two parts with a 3 px divider that can be dragged (capture; dragging
  inferred): the branches at the left, 290 px wide, and the history. A "<" button at the left part's upper right
  collapses it to a narrow strip with a ">" that brings it back (capture for the button; the rest inferred).
- **GITHISTORY-004** (stage 6) — When Rustide starts, the window is restored only if it was open and the user wants
  that (public documentation: a setting). Default: not restored (decision).

### Branches and tags

- **GITHISTORY-010** (stage 6) — From top to bottom the left part holds (capture): the repository glyph with the name
  and branch in bold; a filter box with "Filter" in gray and a magnifier at its right end; the header "Branches / Tags"
  with a chevron; and, in a box with a 1 px border, the tree.
- **GITHISTORY-011** (stage 6) — **The tree** (capture, except where marked): the first row is the repository, with the
  current branch in parentheses in dimmer text. Below are the local branches; a name with slashes is divided into
  folders, so `feature/cart-total` is `cart-total` in the folder `feature`. Then come "remotes/origin" with the
  branches seen on the server, and "tags" (public documentation). Folders are drawn as in Solution Explorer. Rows are
  20 px high, each level is indented by 16 px, and names that are too long end with "..." (capture).
- **GITHISTORY-012** (stage 6) — The current branch is bold and shows its outgoing and incoming commits behind its name
  (public documentation).
- **GITHISTORY-013** (stage 6) — **Selecting a branch or tag**, with a click or the arrow keys, shows its history at the
  right without checking it out (public documentation). The context menu is GITBRANCH-011 with Checkout Tip Commit
  (--detach) after Checkout for a branch of the server, and New Local Branch From..., Reset ▸ and Cherry-Pick added
  (public documentation).
- **GITHISTORY-017** (stage 6) — **A double click or Enter on a branch** does not check it out. This is the setting
  `git.check-out-branches-with-double-click-or-enter` (options page, "Automatically check out branches with double-click
  or Enter key"), **off by default** (operator, 2026-12-18; capture). It is for the user only (OPTIONS-081), since off
  protects from switching branches by a slip (decision).
  - Off: a double click does no more than its first click, it selects the branch. Enter moves the focus to the history
    at the right, to its first commit, so that the keyboard goes on there (decision). Checkout is in the context menu.
  - On: both check the branch out, as GITBRANCH-020 to GITBRANCH-023 describe for local branches and those of the
    server.
  - On folders, "remotes/origin", "tags" and the repository row, both expand and collapse, whatever the setting says.
    Tags are never checked out this way, since that leaves the repository without a branch (GITBRANCH-033) (decision).
  - The setting is about this window only. In the branch picker a click on a row is the choice of a branch and checks it
    out (GITBRANCH-020) (decision).
- **GITHISTORY-014** (stage 6) — **A tag's context menu**: Checkout Tip Commit (--detach); New Local Branch From...,
  Rebase the current branch onto it, Reset ▸, Cherry-Pick, Delete (Del); View History; Push (public documentation).
- **GITHISTORY-015** (stage 6) — **Several branches at once:** an eye button appears on a branch under the pointer and
  adds its commits to the history, or takes them out again (public documentation). The last button of the toolbar takes
  all added ones out; it is disabled while there are none (inferred from the crossed-out eye in the capture).
- **GITHISTORY-016** (stage 6) — The filter keeps the branches and tags whose name contains the text, with their
  folders (inferred). Alt+Up and Alt+Down move between the sections of the left part (public documentation).

### Toolbar

- **GITHISTORY-020** (stage 6) — Above the history is a toolbar (capture for the glyphs; names from public
  documentation, or inferred where marked):

  | Button | Glyph | What it does |
  |---|---|---|
  | Refresh | circular arrow, blue | reads the repository again (GITBASE-014) |
  | — | | |
  | Go to Child (Alt+PgUp) | a round dial with an arrow to the left | selects the next newer commit of the line; disabled at the newest |
  | Go to Parent (Alt+PgDn) | a round dial with an arrow to the right, blue | selects the commit before it |
  | — | | |
  | Show First Parent Only | a branching graph | shows merges as single commits, without the merged line |
  | Show Outgoing / Incoming Only | lines with an arrow pointing up | shows only commits not exchanged with the server |
  | — | | |
  | Show Local Branches | branch glyph | shows or hides the labels of local branches; on in the capture |
  | Show Remote Branches | branch glyph with a blue disc | the same for branches of the server; off in the capture |
  | Show Tags | tag | the same for tags; on in the capture |
  | — | | |
  | Show Current Branch Only (inferred) | a crossed-out eye | GITHISTORY-015 |

  Buttons that are on have the look of THEMEDARK-007. At the right end is a box "Filter History" with a magnifier and a
  drop-down arrow (capture).
- **GITHISTORY-021** (stage 6) — Below the toolbar a line reads "Branch / Tag:" and the names of the branches shown, as
  links (capture). A click on a name scrolls to its newest commit (public documentation).
- **GITHISTORY-022** (stage 6) — **Filter History** finds commits whose message contains the text, or whose id starts
  with it; the arrow chooses what is searched: message, author, id, changed file (inferred, open question 3). The graph
  is not drawn while a filter is on (inferred). Results appear while the search goes on, and Esc ends it (decision).

### History

- **GITHISTORY-030** (stage 6) — The history is a table with the columns "Branch / Tag", "Graph", "Message", "Author",
  "Date" and "ID" (capture). The widths can be changed by dragging, and Message takes the remaining room (inferred).
- **GITHISTORY-031** (stage 6) — It has bands with a lighter fill across all columns, each with a chevron and links
  (capture): **"Incoming (0)"** with "Fetch | Pull", and **"Local History (120 Outgoing)"** with "Push | Sync". Links
  that cannot be used now are gray (capture); they follow GITREMOTE-010. Incoming starts collapsed when it is empty
  (inferred).
- **GITHISTORY-032** (stage 6) — **A commit's row** is 20 px high and holds (capture): the labels of branches and tags
  that point at it; its place in the graph; for an outgoing commit an arrow pointing up, for an incoming one an arrow
  pointing down (inferred); the first line of its message; the author's picture and name; date and time; and the first
  eight characters of its id. Messages and dates that do not fit end with "..." (capture).
- **GITHISTORY-033** (stage 6) — **A label** is a rounded box in the color of its line in the graph, with the branch
  glyph and the name in dark text, shortened at its start so that its end can be read (capture). Labels of the server's
  branches and of tags have their own glyph (public documentation).
- **GITHISTORY-034** (stage 6) — **The graph** draws each line of commits as a 2 px line in a color of its own, with a
  ring for each commit and a filled disc for a merge (capture for a single blue line; public documentation for the
  rest). The selected commit and its part of the line are near-white (capture).
- **GITHISTORY-035** (stage 6) — **The author's picture** is a disc with the initials of the name, in a color worked
  out from it. Rustide does not fetch pictures from any server, as that would tell the server whose work the user looks
  at (AGENTS.md rule 56; decision; the product fetches them only when a setting is on, public documentation).
- **GITHISTORY-036** (stage 6) — **Dates** are a short date followed by the time (capture), in the format and time zone
  of the operating system (inferred).
- **GITHISTORY-037** (stage 6) — **Large histories.** The newest commits show within half a second, whatever the size
  of the repository, and more are read when the user scrolls near the end. The scroll bar shows the length read so far
  until the number of commits is known. Reading and laying out the graph never run on the UI thread (AGENTS.md rule 24;
  decision).
- **GITHISTORY-038** (stage 6) — New commits appear without moving the rows the user looks at, unless the newest one is
  in view (decision).

### One commit

- **GITHISTORY-050** (stage 6) — Selecting a commit shows its details below the history (public documentation); a
  button opens them in a tab of their own. They hold the id, message, author and committer with dates, the links
  "Revert" and "Reset", the changed files as the tree of GITCHANGES-045 (public documentation), and the comparison of
  the chosen file with the version before it (stage L1). What a double click does is open question 2.
- **GITHISTORY-051** (stage 6) — The message of the newest commit can be edited there and is saved with "Amend" (public
  documentation), under the rules of GITCHANGES-074.

### Commands on commits

- **GITHISTORY-060** (stage 6) — **A commit's context menu** (public documentation: published screenshots):

  | Row | Label | What it does |
  |---|---|---|
  | 1 | View Commit Details | GITHISTORY-050 |
  | — | | |
  | 2 | Compare Commits... | enabled with two commits selected with Ctrl (stage L1) |
  | — | | |
  | 3 | New Branch... | GITBRANCH-040, based on the commit |
  | 4 | New Tag... | a dialog with name and an optional message (inferred) |
  | — | | |
  | 5 | Checkout (--detach) | GITBRANCH-033 |
  | 6 | Revert | makes a new commit that undoes this one, after a question; disabled for a merge |
  | 7 | Reset ▸ | GITHISTORY-061 |
  | 8 | Cherry-Pick | copies the commit onto the current branch, after a question (inferred) |
  | 9 | Squash Commits... | GITHISTORY-062 |
  | — | | |
  | 10, 11 | Go to Child, Go to Parent | as the toolbar |
  | — | | |
  | 12 | Refresh | as the toolbar |

  The place of row 5 is inferred. After Revert, Reset and Cherry-Pick a message bar in this window says that it was
  done (public documentation), and names the new commit.
- **GITHISTORY-061** (stage 6) — **Reset** moves the current branch to the commit: "Keep Changes (--mixed)" leaves the
  files as they are, "Delete Changes (--hard)" also puts all files back to that commit (public documentation). Both ask
  (GITBASE-060), the second with Cancel as the default. If commits taken off the branch are already on the server, the
  question says that too (decision).
- **GITHISTORY-062** (stage 6) — **Squash Commits** joins the selected commits into one, with an editable message made
  of theirs (public documentation). They must follow each other and end at the newest (inferred). For commits on the
  server GITBRANCH-062 holds.
- **GITHISTORY-063** (stage 6) — After a reset, squash or amend the message bar offers "Undo" until the next operation,
  which moves the branch back. Uncommitted changes deleted by "Delete Changes" do not come back that way, and the
  question says so (decision).
- **GITHISTORY-064** (stage 6) — **Deleting a tag** asks first. A tag on the server stays there (decision).

### Automation

- **GITHISTORY-090** (stage 6) — Commands:

  | Commands | Arguments |
  |---|---|
  | `view.git-repository`, `git.go-to-child`, `git.go-to-parent` | |
  | `git.select-branch`, `git.toggle-branch-in-history` | `branch` |
  | `git.set-history-filter` | `text`, `field` |
  | `git.toggle-first-parent`, `git.toggle-unsynced-only`, `git.toggle-local-branch-labels`, `git.toggle-remote-branch-labels`, `git.toggle-tag-labels` | |
  | `git.select-commit`, `git.checkout-commit`, `git.revert-commit`, `git.cherry-pick-commit` | `commit` |
  | `git.reset-branch` | `commit`, `mode`: `keep-changes` or `delete-changes` |
  | `git.squash-commits` | `commits`, `message` |
  | `git.new-tag`, `git.delete-tag`, `git.push-tag` | `tag`; for a new one also `commit` and `message` |

- **GITHISTORY-091** (stage 6) — **States**, all long: `git.history`, whose list is `commits` as shown, each with id,
  parents, labels, message, author, date, and whether it is outgoing or incoming; `git.branches` (GITBRANCH-071);
  `git.tags`; and `git.commit-files`, the files of the selected commit or stash with path, letter and old path.
  `git.history` also says whether the repository has more commits than were read so far; a read past them makes Rustide
  read on, and the answer says so (decision).

## Icons

Rustide draws its own glyphs (AGENTS.md rule 16), 16 px, at every supported scale.

| Glyph | What the product shows (for metaphor and color only) | Rustide's drawing |
|---|---|---|
| The repository in the tree | The Git project's logo, a red-orange diamond with a branch in it. | Our repository glyph. **Not** Git's logo or a drawing of it. |
| Go to child, go to parent | A round dial with a hand, and an arrow to the left or right under it. | Our commit glyph with an arrow at its side. |
| First parent only | A branching graph with one blue ring. | Our own graph of three rings, the side one dimmed. |
| Outgoing and incoming only | Lines with a blue arrow pointing up beside them. | Our own lines with our arrow. |
| Tag | A light gray tag with a hole. | Our own tag. |
| Show current branch only | A crossed-out eye. | Our own eye with a slash. |

## Measurements

Image pixels at 100% display scaling (inferred), from the capture.

| Item | Value | How measured |
|---|---|---|
| Left part | 290 px wide; divider 3 px | pixel row |
| Branch filter box | 284 × 21 px, 3 px from the part's edge | pixel row and column |
| Tree box | 258 px wide, its left border 20 px from the part's edge; rows 20 px | pixel row |
| Toolbar | separators 18 px tall; toggled button 22 × 22 px, 2 px below the well's line | pixel columns |
| Filter History | 200 × 21 px, its right border at the window's right edge | pixel row and column |
| Line "Branch / Tag:" | capitals 31 px below the well's line; a 2 px line 15 px lower | pixel column |
| Column headings | 18 px high | pixel column |
| Bands | 19 px high with 2 px between them | pixel column |
| Commit row | 20 px high | pixel column |
| Columns, from the history's left edge, at 1,159 px width | labels 5 px, graph line 182 px, arrow 233 px, message 258 px, author's picture 923 px, date 997 px, id 1,072 px | glyph extents |
| Graph | line 2 px; ring 10 px across; selected disc 12 px across | pixel extents |
| Label | 19 px high, corners rounded by about 3 px | pixel extents |
| Author picture | 16 px across | pixel extents |

## Edge cases

- **No commit yet**: the history says "This repository has no commits yet." (decision).
- **A shallow clone**: the history ends where the clone does, and its last row says so (decision).
- **A commit without a message or author name**: an empty cell; the tooltip says what is missing (decision).

## Out of scope

- Pull requests, author pictures from a server, linked worktrees and submodules as sections of their own.

## Open questions

1. Please capture the context menus of a local branch, a remote branch and a commit (the published ones are of an older
   version).
2. Please capture the window with a commit selected, so that its details show, and say what a double click on the
   commit does.
3. Please capture the open drop-down of Filter History, and the window after collapsing the left part with "<".
4. Does a double click on a branch check it out in the operator's product? *Answered (capture of the options page,
   2026-12-18):* no (GITHISTORY-017).
5. Please rest the pointer on each toolbar button and note its tooltip.
