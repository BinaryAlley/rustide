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
  collapses it to a strip 24 px wide with a ">" that brings it back and the branch glyph below it (observed).
- **GITHISTORY-004** (stage 6) — When Rustide starts, the window is restored only if it was open and the user wants
  that (public documentation: a setting). Default: not restored (decision).

### Branches and tags

- **GITHISTORY-010** (stage 6) — From top to bottom the left part holds (capture): the repository glyph with the name
  and branch in bold; a filter box with "Filter" in gray and a magnifier at its right end; the header "Branches / Tags"
  with a chevron; and, in a box with a 1 px border, the tree.
- **GITHISTORY-011** (stage 6) — **The tree** (capture, except where marked): the first row is the repository, with the
  current branch in parentheses in dimmer text. Below are the local branches; a name with slashes is divided into
  folders, so `feature/cart-total` is `cart-total` in the folder `feature`. Then come "remotes/origin" with the
  branches seen on the server, and "tags", both collapsed at first (observed). Folders are drawn as in Solution
  Explorer. Rows are 20 px high, each level is indented by 16 px, and names that are too long end with "..." (capture).
- **GITHISTORY-012** (stage 6) — The current branch is bold and shows its outgoing and incoming commits at the right of
  its row, with the glyph of GITCHANGES-022 (observed).
- **GITHISTORY-013** (stage 6) — **Selecting a branch or tag**, with a click or the arrow keys, shows its history at the
  right without checking it out (observed). A right click selects the row too (observed). The context menu of a local
  branch (observed):
  - Checkout, Checkout Tip Commit (--detach);
  - New Local Branch From..., Merge 'feature/x' into 'main', Rebase 'main' onto 'feature/x', Reset ▸, Cherry-Pick, Unset
    Upstream Branch (only when it follows a branch on the server, inferred), Rename, Delete (Del);
  - View History, Compare 'feature/x' with 'main'..., Toggle Branch in History;
  - Fetch, Pull, Push, Sync (Pull then Push).

  The two names are those of the chosen and of the current branch. For the current branch Checkout, Merge, Rebase,
  Cherry-Pick, Delete and Compare are disabled (observed). A branch of the server has no Unset Upstream Branch and no
  Rename, and Pull, Push and Sync are disabled (observed). On a folder of server branches only Fetch works (observed).
  Each row of the menu acts on the branch it was opened on, also when another branch or a tag has its name
  (GITBRANCH-073; decision, 2026-12-28).
- **GITHISTORY-017** (stage 6) — **A double click or Enter on a branch** does not check it out. This is the setting
  `git.check-out-branches-with-double-click-or-enter` (options page, "Automatically check out branches with double-click
  or Enter key"), **off by default** (operator, 2026-12-18; capture). It is for the user only (OPTIONS-081), since off
  protects from switching branches by a slip (decision).
  - In the product the very first double click opens a dialog that offers the setting, with its box ticked and a button
    "Save" (observed; it was closed without saving). Rustide does not ask (decision).
  - Off: a double click does no more than its first click, it selects the branch. Enter moves the focus to the history
    at the right, to its first commit, so that the keyboard goes on there (decision). Checkout is in the context menu.
  - On: both check the branch out, as GITBRANCH-020 to GITBRANCH-023 describe for local branches and those of the
    server.
  - On folders, "remotes/origin", "tags" and the repository row, both expand and collapse, whatever the setting says.
    Tags are never checked out this way, since that leaves the repository without a branch (GITBRANCH-033) (decision).
  - The setting is about this window only. In the branch picker a click on a row is the choice of a branch and checks it
    out (GITBRANCH-020) (decision).
- **GITHISTORY-014** (stage 6) — **A tag's context menu**: Checkout Tip Commit (--detach); New Local Branch From...,
  Rebase the current branch onto it, Reset ▸, Cherry-Pick, Delete (Del); View History; Push (observed). They act on the
  tag, also when a branch has its name (GITBRANCH-073; decision, 2026-12-28).
- **GITHISTORY-015** (stage 6) — **Several branches at once:** an eye button appears at the right of a branch under the
  pointer, and stays on the branches shown; it adds the branch's commits to the history, or takes them out again
  (observed). The history then has the single band "Local History", without links, and Show Outgoing / Incoming Only is
  disabled (observed). The last button of the toolbar takes all added ones out; it is disabled while there are none
  (observed).
- **GITHISTORY-016** (stage 6) — The filter keeps the branches and tags whose name contains the text, with their
  folders, while one types (observed). Alt+Up and Alt+Down move between the sections of the left part (public
  documentation).

### Toolbar

- **GITHISTORY-020** (stage 6) — Above the history is a toolbar (capture for the glyphs; the names are the tooltips,
  with the shortcut in parentheses where there is one, observed):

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
  | Clear Toggled Branches in History | a crossed-out eye | GITHISTORY-015 |

  Buttons that are on have the look of THEMEDARK-007. At the right end is a box "Filter History" with a magnifier and a
  drop-down arrow (capture).
- **GITHISTORY-021** (stage 6) — Below the toolbar a line reads "Branch / Tag:", or "Branches / Tags:" with more than
  one (observed), and the names of the branches shown, as links (capture). A click on a name scrolls to its newest
  commit (public documentation).
- **GITHISTORY-022** (stage 6) — **Filter History** finds commits whose message contains the text, or whose id starts
  with it (observed for the message). It starts with Enter, not while one types (observed). The result is a plain list
  without the bands and the graph; the magnifier turns into a cross, and Esc or the cross brings the whole history back
  (observed for Esc). The arrow opens the list of earlier filters, empty at first (observed). Results appear while the
  search goes on (decision).

### History

- **GITHISTORY-030** (stage 6) — The history is a table with the columns "Branch / Tag", "Graph", "Message", "Author",
  "Date" and "ID" (capture). The widths can be changed by dragging, and Message takes the remaining room (inferred).
- **GITHISTORY-031** (stage 6) — It has bands with a lighter fill across all columns, each with a chevron and links
  (capture): **"Incoming (0)"** with "Fetch | Pull", and **"Local History (120 Outgoing)"** with "Push | Sync". The
  chevron is drawn above the band's fill, so that it stays visible in both bands (operator, 2026-12-21). Links
  that cannot be used now are gray (capture); they follow GITREMOTE-010. Incoming starts collapsed when it is empty
  (inferred).
- **GITHISTORY-032** (stage 6) — **A commit's row** is 20 px high and holds (capture): the labels of branches and tags
  that point at it; its place in the graph; for an outgoing commit an arrow pointing up, for an incoming one nothing
  (observed); the first line of its message; the author's picture and name; date and time; and the first eight
  characters of its id. Messages and dates that do not fit end with "..." (capture).
- **GITHISTORY-033** (stage 6) — **A label** is a rounded box in the color of its line in the graph, with the branch
  glyph and the name in dark text, shortened at its start so that its end can be read (capture). Labels of the server's
  branches and of tags have their own glyph, and are gray where another branch is shown (observed for a tag). The label
  of a server's branch has a dark fill and a border in the line's color (observed). When several branches stand at one
  commit, the first has a whole label and each other one a small gray label with the glyph only (observed). The tooltip
  says what it is and the whole name, such as "Local Branch: main" (observed).
- **GITHISTORY-034** (stage 6) — **The graph** draws each line of commits as a 2 px line in a color of its own, with a
  ring for each commit and a filled disc for a merge (capture for a single blue line; public documentation for the
  rest). A ring hides the line inside it, so the line does not cross the circles (operator, 2026-12-21). The selected
  commit is a filled disc, not a square, and its part of the line is near-white (capture; operator, 2026-12-21). The
  outgoing commit's upward arrow has its head centred on its vertical stem (operator, 2026-12-21).
- **GITHISTORY-035** (stage 6) — **The author's picture** is the author's own image, a 16 px disc, in the history rows and
  in the author and committer lines of the commit details (operator, 2026-12-21: the product shows the GitHub avatar of
  the committer, where Rustide showed initials). Rustide downloads it away from the user interface thread, once for each
  e-mail address, and shows the circle with the initials of the name, in a color worked out from it, until the picture
  arrives or when no picture can be downloaded.
  - A GitHub noreply address leads straight to GitHub's picture (`ID+login@users.noreply.github.com` gives
    `https://avatars.githubusercontent.com/u/ID?s=64`; `login@users.noreply.github.com` gives
    `https://github.com/login.png?size=64`).
  - For every other address, when a remote of the repository is on github.com (`origin` first, and otherwise the first
    remote that is), Rustide asks GitHub's public commit API without signing in
    (`https://api.github.com/repos/OWNER/REPOSITORY/commits/SHA`) about up to three commits of that person from the
    history read: the oldest, then the newest, then one in the middle,
    because the newest commits of a branch may not have been pushed yet while older ones usually have been. The request
    carries only the repository and the commit id, never the e-mail address. Rustide uses the `avatar_url` that GitHub
    returns for the author or committer whose e-mail in the commit matches the address, and only when that address is
    HTTPS on avatars.githubusercontent.com; the picture is asked for at 64 px. When GitHub gives no picture (for example
    a private repository or a commit that was not pushed) or its picture cannot be downloaded, Gravatar is asked, looked
    up by the MD5 hash of the address in lowercase (`https://www.gravatar.com/avatar/HASH?s=64&d=404`; public
    documentation of the product's setting says the address is hashed with MD5 before it goes to Gravatar).
  - The setting `git.download-author-images` controls downloading; it is on by default (operator's product shows
    pictures, 2026-12-21; see [../options/pages/source-control.md](../options/pages/source-control.md)), and while it is
    off no request is made and authors show their initials.
  - Downloads and GitHub lookups use HTTPS with the operating system's root certificates, keep at most 512 KiB per
    answer (a picture must be PNG, JPEG, GIF or WebP data), and give up after 10 seconds per request. A failed or refused
    picture download is not tried again while Rustide runs.
- **GITHISTORY-036** (stage 6) — **Dates** are a short date followed by the time (capture), in the format and time zone
  of the operating system (inferred).
- **GITHISTORY-037** (stage 6) — **Large histories.** The newest commits show within half a second, whatever the size
  of the repository, and more are read when the user scrolls near the end. The scroll bar shows the length read so far
  until the number of commits is known. Reading and laying out the graph never run on the UI thread (AGENTS.md rule 24;
  decision).
- **GITHISTORY-038** (stage 6) — New commits appear without moving the rows the user looks at, unless the newest one is
  in view (decision).

### One commit

- **GITHISTORY-050** (stage 6) — A double click on a commit, or View Commit Details in its menu, shows its details in
  the lower half of the history's part (observed); while they are shown, selecting another commit changes them
  (inferred). A single click only selects (observed). Their title is "Commit" and the short id; at its right end are
  three buttons, "Open in New Tab", one that gives the details the whole height, and "Close" (observed). The tab is
  called like the title (observed). At the left is the comparison of the chosen file, at first the topmost, with the
  version before it (observed; stage L1). At the right, 355 px wide, are (observed): "ID:" and the short id, with the
  links "Revert" and "Reset ▾" and a "..." button at the right end; "Message:" with a link "Edit" at the right, for a
  commit that can be amended, and below it the message in a box; a line each for author and committer, with picture,
  name, role and date, the committer only when it differs from the author in person or date (inferred for when); and the
  section "Changes" with the number of files, the tree of GITCHANGES-045 without its repository row, and a "..." button.
  - The files and folders of the tree have the icons that they have in the Git Changes window (decision).
  - The topmost file is the first one in the tree as it is drawn, in which folders come before files, whatever order Git
    names the files in (decision, 2026-12-27).
  - The message box is at least 40 px high and at most 112 px high; a message taller than the box scrolls inside it with
    a vertical scroll bar at its right edge, and the box shrinks with a small window but never draws over the lines
    below it (operator, 2026-12-21).
  - The links of the details and the history — "Revert", "Reset ▾", "Edit", the branch and tag names of the names line
    and the band links — show a hand pointer and underline under the pointer when they can be used; disabled links do
    neither (operator, 2026-12-21, for Revert and Reset).
  - For a commit with a tag, a line "Tag:" with its label stands above the message (observed).
  - The details can be those of a commit that the history does not list, because it is on another branch or the history is
    still being read (decision). The commit is then read by its id, and the selected row of the history stays. When there
    is no such commit, the message bar says so. While the window is not open, the command answers that.
  - A tab with the details of a commit belongs to the repository that it was opened from (GITBASE-104). Its state tells
    `author`, `committer` and `date` as `git.history` does (decision, 2026-12-27).
  - "Open in New Tab" shows the same comparison and the same tree of files, side by side as in the details, with a chosen
    file and collapsed folders of its own (decision). Its right part is the one of the details, with all lines, links and
    "..." menus (observed), and a message that is edited in it stays its own (decision).
  - The commands `git.edit-commit-message`, `git.copy-commit-id`, `git.copy-commit-details` and `git.show-new-tag-dialog`
    are about the commit of such a tab while it is the active one and they name no commit or this one; what they name
    otherwise is looked up in the window. "Go to Parent" opens the details of the first parent in a tab there, of the same
    repository, because the tab stays that of its commit, and "Go to Child" is disabled (decision, 2026-12-27).
  - The state of such a tab, and `details` of `git.history`, tell `canRevert`, `canReset`, `canAmend`, `tags`,
    `isEditingMessage` and `editedMessage` (decision, 2026-12-27).
  - While another repository is shown than that of the tab, "Revert", "Reset ▾", "Edit" and "Amend" are disabled, and so
    are "New Tag..." and "Cherry-Pick" (GITBASE-104). The tags, and whether "Edit" is there, stay as they were known last.
    A message that is being edited is kept (decision, 2026-12-27).
  - When another repository is shown, the details in the window close, because its history does not have the commit; so
    they do when the other one is a copy (decision, 2026-12-27).
  - `git.open-commit-details-in-new-tab` opens the commit that its argument `commit` names, found as
    `git.show-commit-details` finds it, and without one the commit whose details are shown. The selected commit and the
    details in the window stay as they are. A named commit is opened also while the window is not open; when its history
    was never read, only an id names one (decision). The optional argument `path` names one of the commit's files as
    `git.commit-files` gives it: the tab opens with that file instead of the topmost, and one that is open already goes
    to it. When the commit does not change the file, the tab is opened all the same, and the status bar or the answer
    of the command says so. An agent is refused a closed path as by `git.choose-commit-file`, before anything else is
    said, and no tab opens; a path that leads outside is not shown, and the status bar says why (COMPARE-105, decision,
    2026-12-27). When it turns out only after the answer that the file is not shown, the state of the tab says why as
    `pathProblem`, until another file is chosen; an agent reads there only what became of its own command, and otherwise
    null (decision, 2026-12-27).
  - Selecting a file, in the details or in such a tab, runs `git.choose-commit-file` (COMPARE-100). `git.commit-files`
    (GITHISTORY-091) goes on telling the files of the details in the window, not those of a tab (decision).
  - Collapsing and expanding a folder of the files, in the details or in such a tab, runs `git.toggle-commit-folder`
    (COMPARE-100).
  - When the files of a commit cannot be read, the details and such a tab say why in the place of the tree, and
    `git.commit-files` and the state of the tab have it as `problem`. "Changes" then has no number, nothing is compared,
    and the commands for the files are disabled (decision). A person reads Git's reason. An agent reads as `problem`, in
    both states, only that the files could not be read, because the reason can hold paths that are closed to it
    (COMPARE-105, decision).
  - The tree of the files, in the details and in such a tab, takes the keys as those of the Git Changes window do, while
    it has the focus, which a press in it gives: the arrows, Home, End, Page Up and Page Down move the selection, which
    shows the comparison of a file as a click does; Right expands a folder and Left collapses it, or goes to the folder
    around the row; Enter opens the comparison of a file in a tab, as a double click does, and expands or collapses a
    folder; the menu key and Shift+F10 open the context menu of the selected file below its row (decision).
  - "Reset ▾" holds "Reset and Keep Changes (--mixed)" and "Reset and Delete Changes (--hard)" (GITHISTORY-061).
  - "..." beside it holds "New Tag..."; "Cherry-Pick", disabled for a commit of the current branch; "Copy Commit ID" and
    "Copy Commit Details"; and "Go to Parent" (Alt+PgDn).
  - "..." of Changes holds "Switch to List View" and "Show Filter" (GITCHANGES-081, GITCHANGES-082).
  - A file's context menu holds "Open"; "View History", "Compare with Previous..." and "Blame (Annotate)". The files in
    such a tab have the same menu, for the commit of the tab, and the tab's state tells its rows as `contextMenu`
    (decision). "Compare with Previous..." is disabled for a file that begins with the commit (COMPARE-089), in the
    details and in such a tab.

  Resting the pointer on a row of the history shows the whole id, author and committer with e-mail address and date, the
  repository's path and the whole message (observed).
- **GITHISTORY-051** (stage 6) — The message of the newest commit can be edited there and is saved with "Amend" (public
  documentation), under the rules of GITCHANGES-074.

### Commands on commits

- **GITHISTORY-060** (stage 6) — **A commit's context menu** (observed). Shift+F10 and the menu key open that of the
  selected commit, and in the branch tree that of the selected branch or tag (CTXMENU-010):

  | Row | Label | What it does |
  |---|---|---|
  | 1 | Checkout (--detach) | GITBRANCH-033 |
  | 2 | View Commit Details | GITHISTORY-050 |
  | — | | |
  | 3 | Compare Commits... | enabled with two commits selected with Ctrl (stage L1) |
  | — | | |
  | 4 | New Branch... | GITBRANCH-040, based on the commit |
  | 5 | New Tag... | a dialog with name and an optional message (inferred) |
  | — | | |
  | 6 | Revert | makes a new commit that undoes this one, after a question; disabled for a merge |
  | 7 | Reset ▸ | GITHISTORY-061 |
  | 8 | Cherry-Pick | copies the commit onto the current branch, after a question (inferred) |
  | 9 | Squash Commits... | GITHISTORY-062 |
  | — | | |
  | 10, 11 | Go to Child, Go to Parent | as the toolbar |
  | — | | |
  | 12, 13 | Refresh, Show Outgoing / Incoming Only | as the toolbar |

  After Revert, Reset and Cherry-Pick a message bar in this window says that it was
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

- **GITHISTORY-090** (stage 6) — Commands. A `branch`, and a `commit` that names one, can be whole (GITBRANCH-073):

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

- Pull requests, linked worktrees and submodules as sections of their own.

## Open questions

1. Please capture the context menus of a local branch, a remote branch and a commit (the published ones are of an older
   version). *Answered (observed, 2026-12-19):* GITHISTORY-013, GITHISTORY-014 and GITHISTORY-060.
2. Please capture the window with a commit selected, so that its details show, and say what a double click on the
   commit does. *Answered (observed, 2026-12-19):* GITHISTORY-050.
3. Please capture the open drop-down of Filter History, and the window after collapsing the left part with "<".
   *Answered (observed, 2026-12-19):* GITHISTORY-022 and GITHISTORY-003.
4. Does a double click on a branch check it out in the operator's product? *Answered (capture of the options page,
   2026-12-18):* no (GITHISTORY-017).
5. Please rest the pointer on each toolbar button and note its tooltip. *Answered (observed, 2026-12-19):*
   GITHISTORY-020.
