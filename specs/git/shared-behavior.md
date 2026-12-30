# Git: stages and shared behavior

Observed in: Visual Studio 2022 (version not recorded), Windows, Dark theme as captured
Observer: agent session, 2026-12-18
Sources: operator-provided captures of the product (not kept in the repository);
https://learn.microsoft.com/en-us/visualstudio/version-control/git-with-visual-studio,
https://learn.microsoft.com/en-us/visualstudio/version-control/git-settings and
https://learn.microsoft.com/en-us/visualstudio/version-control/git-multi-repository-support (pages dated 2026-10-08),
with their published screenshots; Git's own documentation: https://git-scm.com/docs/git,
https://git-scm.com/docs/git-status, https://git-scm.com/docs/git-push, https://git-scm.com/docs/git-config and
https://git-scm.com/docs/gitcredentials

## Summary

Rustide shows the state of the Git repository the open solution lives in, and runs the everyday Git actions on it:
choosing what goes into a commit, committing, switching branches, exchanging commits with a server, and looking at the
history. This spec holds what all parts share: the stages the work is split into, which repository is meant, how its
state stays up to date, how long operations run, stop and fail, credentials, the questions asked before work is lost,
and what agents can read and do. It ends with what the access to Git has to be able to do.

| Spec | Prefix | What it covers |
|---|---|---|
| this file | GITBASE | what all parts share |
| [git-changes.md](git-changes.md) | GITCHANGES | the Git Changes window: changes, staging, committing |
| [status-bar.md](status-bar.md) | GITBAR | the repository items in the status bar |
| [branches.md](branches.md) | GITBRANCH | the branch picker, checkout, new, renamed and deleted branches, merge and rebase |
| [fetch-pull-push.md](fetch-pull-push.md) | GITREMOTE | fetch, pull, push, sync, and the "..." menu of the Git Changes window |
| [conflicts.md](conflicts.md) | GITCONFLICT | merges and other operations in progress, and their conflicts |
| [merge-editor.md](merge-editor.md) | MERGEEDITOR | the editor that resolves the conflicts of a file |
| [stashes.md](stashes.md) | GITSTASH | setting changes aside and bringing them back |
| [git-repository-window.md](git-repository-window.md) | GITHISTORY | the Git Repository window: branches, history, commits |
| [git-menu.md](git-menu.md) | GITMENU | the Git menu of the menu strip |
| [connections-to-other-features.md](connections-to-other-features.md) | GITLINK | Solution Explorer, editor margin, comparing files, annotate |

Each requirement names its **stage** in brackets after its id, and its source: **capture**, **public documentation**
(published screenshots included), **inferred** (a reading of the evidence that a capture or the operator should
confirm) or **decision** (a choice of this project about something that cannot be seen in the product). Commands,
states and marks for what is not implemented are decisions throughout. Examples use
an invented repository `Shop` in `C:\Projects\Shop`, with the branches `main` and `feature/cart-total`, the remote
`origin` and the file `Customer.cs`.

## Stages

Each stage can be built and shipped on its own, after the ones before it. Until a stage is built, its controls are
shown and marked as not implemented (GITBASE-070).

| Stage | Name | What the user can do after it | Where |
|---|---|---|---|
| 1 | See and commit | see the changed files and the branch, stage, unstage, commit | GITBASE, GITCHANGES, GITBAR, GITMENU, and GITCONFLICT for showing conflicts |
| 2 | Work on the changes | undo changes, amend, ignore files, list view, filter, open the folder or a terminal | GITCHANGES, GITREMOTE-022 |
| 3 | Branches | switch, create, rename and delete branches | GITBRANCH, GITBAR |
| 4 | Server | fetch, pull, push, sync, and finish or abort a merge that stopped | GITREMOTE, GITCONFLICT |
| 5 | Stash, merge, rebase | set changes aside, merge and rebase branches | GITSTASH, GITBRANCH |
| 6 | History | the Git Repository window, one commit's details, revert, reset, cherry-pick, tags | GITHISTORY |
| 7 | Later | several repositories, creating and cloning, settings pages, issue references | the requirements marked stage 7 |
| L1 | Compare | a file against its committed version, side by side | GITLINK-010 to GITLINK-019 |
| L2 | Solution Explorer | status glyphs, the pending changes filter, the Git submenu | GITLINK-020 to GITLINK-026 |
| L3 | Editor margin | marks beside changed lines | GITLINK-030 to GITLINK-034 |
| L4 | Annotate | who changed each line last | GITLINK-040 to GITLINK-045 |

The four L stages touch other features. Each needs stage 1 only, and they can come in any order, as soon as the other
feature offers the extension point they need. L1 is the most useful of them and should not wait for stage 6, whose
commit details reuse it.

## Requirements

### Which repository

- **GITBASE-001** (stage 1) — **The repository of the solution.** When a solution is opened, Rustide looks for a Git
  repository in the solution file's folder and then in each folder above it, and takes the first one found (inferred;
  it is also how Git itself finds a repository, public documentation). The repository's name in the UI is the name of
  its top folder (capture).
- **GITBASE-002** (stage 1) — A repository whose Git data lies elsewhere, such as a linked worktree or a submodule, is
  found and works the same way (decision).
- **GITBASE-003** (stage 1) — Looking for the repository and reading its state never delays opening the solution: the
  solution loads as before, and the Git parts fill in when the answer arrives (AGENTS.md rule 24; decision).
- **GITBASE-004** (stage 1) — **No repository, no Git.** There are four states without a usable repository: no solution
  is open; the solution is in no repository; Git is not installed, or too old; the repository cannot be read. What the
  Git Changes window shows for each is GITCHANGES-010. The status bar shows none of its repository items (GITBAR-001),
  and everything else in Rustide works as if the Git feature did not exist (AGENTS.md rule 60).
- **GITBASE-005** (stage 1) — When a repository appears later, because the user ran `git init` in the folder or
  installed Git, the state is found again by Refresh (GITBASE-014), by opening the solution again, or when Rustide's
  window becomes active (decision).
- **GITBASE-006** (stage 1) — Git refuses to work in a repository that belongs to another user account, unless the user
  has marked it as safe (public documentation: `safe.directory`). Rustide shows Git's message and never changes that
  setting by itself (decision).
- **GITBASE-007** (stage 7) — **Several repositories.** The product can work on several repositories at once, when the
  solution's projects come from more than one, and shows the changes separated by repository (public documentation).
  Until stage 7 Rustide works with the one of GITBASE-001 and does not claim more: changed files of projects that lie
  outside it are not listed. A submodule shows as a single changed item, and Rustide does not look inside it
  (decision).

### Staying up to date

- **GITBASE-010** (stage 1) — **The state** is everything the Git parts show about the repository: the current branch
  or commit, the branch it follows on the server and how many commits apart they are, the operation in progress, and
  the changed files of each section. All parts show the same state: there is one reader for the whole IDE, and each
  part is told when the state changes (AGENTS.md rule 58; decision).
- **GITBASE-011** (stage 1) — **What makes it read again:** saving a file in Rustide; a file in the repository's folder
  being changed, created, renamed or deleted by any program; a change of the repository's own data, so that a commit,
  stage, checkout or fetch made in a terminal shows by itself; the end of an operation Rustide ran; Rustide's window
  becoming active again; and Refresh (decision; the product tracks changes "as you work", public documentation).
- **GITBASE-012** (stage 1) — **Typing changes nothing.** Git sees what is on disk, so a document with unsaved changes
  shows in the Git parts as it was last saved (inferred).
- **GITBASE-013** (stage 1) — **Never too often.** At most one read runs at a time. Changes that arrive close together,
  such as during a build, make one read, about half a second after the last of them and at the latest two seconds after
  the first. Changes that arrive while a read runs make exactly one more. When a read takes long, the pause before the
  next automatic one is at least as long as the last read took. Changes only inside ignored folders, such as build
  output, do not start a read if Rustide can tell cheaply, and never more often than this rule allows (decision).
- **GITBASE-014** (stage 1) — **Refresh** reads the whole state at once, whatever Rustide believes has changed. The
  command is `git.refresh`. It has no button in the Git Changes window (capture); the Git Repository window has one
  (GITHISTORY-020).
- **GITBASE-015** (stage 1) — **The old state stays while the new one is read.** The list does not empty, flicker or
  jump: rows that stay keep their place, the selection and the expanded folders, and the list scrolls only if its
  selected row has gone. A result for a repository or a branch that is no longer current is dropped (AGENTS.md rule 25;
  decision).
- **GITBASE-016** (stage 1) — **Reading must not disturb.** An automatic read never holds a lock that would make the
  user's own Git commands fail (public documentation: Git has an option for status reads in the background, for this
  reason), never writes to the repository, never contacts a server and never starts a window or a question (decision).
- **GITBASE-017** (stage 1) — When the operating system cannot report all changes, because there were too many at once,
  the folder is on a network drive or a limit is reached, Rustide reads the whole state again instead of missing some.
  When it cannot watch the folder at all, the state follows what GITBASE-011 says without the second and third item,
  and the log says so (decision).

### Large repositories

- **GITBASE-020** (stage 1) — **100,000 files.** In a repository with 100,000 files, and with 100,000 changed files,
  typing, scrolling and every click respond as in a small one: reading, comparing with the old state, sorting and
  building the tree happen away from the UI thread, which only takes over the finished result, and only the visible
  rows are drawn (AGENTS.md rules 24 and 46; decision).
- **GITBASE-021** (stage 1) — Targets on the reference repository of 100,000 files, for `perf/budgets.toml` (decision;
  none was measured on the product):

  | What | Target |
  |---|---|
  | Work on the UI thread for a new state, whatever its size | within one frame, 16 ms |
  | From saving one file to its row in the list, file system caches warm | 1 second, the pause of GITBASE-013 included |
  | First state after opening the solution | 5 seconds; the solution is usable before |
  | Memory for a state of 100,000 changed files | 100 MB |

- **GITBASE-022** (stage 1) — While a read has been running for more than one second, the Git Changes window shows the
  thin progress line of the Solution Explorer search (THEMEDARK-121) along its top (decision; what the product shows is
  open question 3).

### Operations

- **GITBASE-030** (stage 1) — **One at a time.** An operation is anything that changes the repository or contacts a
  server: staging, committing, checkout, fetch and so on. One runs at a time. While it runs, the commands that would
  start another are disabled (public documentation: history commands are disabled while a Git operation is running),
  and an agent that runs one gets a result that says which operation is running. Staging and unstaging are the
  exception: they are short, so further ones wait in order and none is lost (decision).
- **GITBASE-031** (stage 1) — **Operations run in the background.** The window, the editor and all other features go on
  working (AGENTS.md rule 24). An operation that takes longer than half a second shows the progress line of
  GITBASE-022, and the status bar's text names it, with what Git reports about its progress, for example "Fetching from
  origin: 45%" (decision).
- **GITBASE-032** (stage 1) — **Cancel.** While an operation runs, `git.cancel-operation` stops it. The message bar
  (GITBASE-034) holds a "Cancel" link from the moment the operation has run for two seconds (decision). Its text then
  names the operation as the status bar does, for example "Committing..." (decision, 2026-12-19). Cancelling
  leaves the repository in a state Git can go on from, and the state is read again afterwards:
  - fetch, push, and the fetching part of pull: stopped; what had already arrived stays;
  - commit: stopped while the user's hooks run; no commit is made, and the message stays in its box;
  - an operation that is writing files of the working folder, such as checkout, cannot be cancelled; its link is not
    shown.
- **GITBASE-033** (stage 1) — **Closing the solution** while an operation runs waits for it to end, for at
  most five seconds, and then cancels it if it can be cancelled. If it is writing files, Rustide waits until it ends
  (decision). For closing Rustide itself, GITBASE-095 holds.
- **GITBASE-034** (stage 1) — **The message bar.** Results and failures show in a bar between the title bar and the
  branch box of the Git Changes window, pushing the rest down: a glyph at the left, the text, wrapped as needed, and a
  close button at the right (public documentation: published screenshot; colors THEMEDARK-184). A failure has a warning
  glyph, anything else an information glyph. A newer message replaces it. A success message closes by itself when the
  next operation starts; a failure stays until it is closed or an operation succeeds (inferred).
- **GITBASE-035** (stage 1) — **Failures.** The bar says in our own words what did not work, for example "Could not
  push to origin.", followed by the first line of what Git said that names the reason, unchanged (AGENTS.md rule 15).
  A "Details" link shows everything Git, the user's hooks and the server wrote, unchanged, in a scrollable window of
  Rustide whose text can be selected and copied. Once Rustide has an Output window, the text goes to a "Git" section
  there and the link opens it (decision; the product refers to its Output window, public documentation).
- **GITBASE-036** (stage 1) — Passwords, tokens and the user name part in an address are replaced by "***" in every
  text Rustide shows, logs or gives to agents, also in texts that come from Git (AGENTS.md rule 56; decision).
- **GITBASE-037** (stage 1) — When Git reports that another Git program is using the repository (a lock), Rustide tries
  again for up to two seconds, then shows Git's message. It never deletes a lock file (decision).

### Credentials and identity

- **GITBASE-040** (stage 4) — **Rustide never asks for, sees or stores a password, token or passphrase.** Git asks the
  credential helper the user has set up, which shows its own window and keeps the secret in its own safe place, or the
  SSH agent (public documentation). Rustide adds nothing of its own to that chain (decision).
- **GITBASE-041** (stage 4) — When no helper can answer, Git would ask in a terminal. Rustide runs it so that it fails
  instead of waiting for an answer nobody can give. The message bar shows Git's message and adds that a credential
  helper, or an SSH key known to the agent, has to be set up for this server (decision).
- **GITBASE-042** (stage 4) — A server's SSH host key that is not known yet counts the same: the operation fails with
  the message of the SSH program. Rustide does not accept keys by itself (decision).
- **GITBASE-043** (stage 1) — **Name and email.** Git refuses to commit when it does not know who the author is.
  Rustide then shows a dialog in a window of its own, titled "Set Name and E-mail Address", with the two fields "User
  name" and "Email", a choice between "For all repositories" and "For this repository only", the first being chosen,
  and the buttons "Save and Commit" and "Cancel". It writes Git's own configuration (public documentation: these are
  Git's settings at both scopes; the dialog is a decision). Decided details (2026-12-20):
  - The fields start empty, with the focus in the name, and the choices are radio buttons; Tab moves from control to
    control, and Space presses the focused button or chooses the focused choice. Spaces around the name and the
    address are removed when they are saved.
    A field that is then empty, or that holds a control character such as a line break or a tab, cannot be used:
    "Save and Commit" is disabled, and the command behind it refuses with a sentence naming the field and the reason,
    such as "The name is empty." or "The e-mail address has to be a single line of text.".
  - Enter confirms, or presses the focused button, and Esc, Cancel and the close button close the dialog without
    writing anything. They leave the message box, the message bar and the operations as they are; when a commit was
    refused for want of an author, the bar keeps its warning that says why.
  - "Save and Commit" closes the dialog and writes the name and the address in the background (GITBASE-031). When the
    write has succeeded, the commit that Git refused is tried again with the message it had, even if the message box
    has changed meanwhile, and asks about unsaved documents as any commit does (GITBASE-050). When the write fails,
    the bar shows the failure as for any other operation (GITBASE-035), for example "Could not set the name and e-mail
    address." with Git's reason, the commit is not tried again, and the dialog stays closed until Git refuses another
    commit for want of an author.
  - Without a refused commit, `git.open-identity-dialog` (GITBASE-096) opens the same dialog, and "Save and Commit"
    writes the name and the address and commits what the Commit button would (GITCHANGES-034) with the message in the
    message box. With an empty message nothing is written, the dialog stays open and the bar says "Type a message for
    the commit first.". Opening the dialog while it is open brings it to the front; closing the solution or opening
    another closes it and starts nothing. It does not open while there is no usable repository.
- **GITBASE-044** (stage 1) — Commit signing, hooks, line ending rules and every other setting in the user's Git
  configuration work as on the command line. When one of them needs a window of its own, such as a signing key's
  passphrase, that program shows it (decision).

### Unsaved documents

- **GITBASE-050** (stage 1) — **Before an operation that reads files** (stage, commit all, stash): when open documents
  that it covers have unsaved changes, Rustide shows the save prompt (EDITOR-121) with those documents. Save saves them
  and goes on; Don't Save goes on with what is on disk; Cancel stops the operation (observed for committing). The
  product's own dialog "Commit" says that the unsaved changes would not be part of the commit, lists the files in a
  tree, and has "Save and commit" (default), "Don't save and commit" and "Cancel" (observed). After committing without
  saving, the file is listed as changed, with a star after its name (observed).
- **GITBASE-053** (stage 1) — **The setting `git.ask-before-using-unsaved-files`**, on by default, decides about the
  question of GITBASE-050 only. Off: the documents are saved without asking, and when one cannot be saved, the operation
  does not start (decision, 2026-12-18; AGENTS.md rule 57). The question of GITBASE-051, where work could be lost, always
  comes. The setting is for the user only, since it switches off a question (OPTIONS-081).
- **GITBASE-051** (stage 2) — **Before an operation that can replace files** (undo changes, checkout, pull, merge,
  rebase, reset, applying a stash, abort), the same prompt is shown for every document with unsaved changes in the
  repository that the operation could change (inferred).
- **GITBASE-052** (stage 2) — **Afterwards**, open documents show what is on disk: a document without unsaved changes
  takes the new text, keeping its caret and scroll position as far as the text allows; one whose file is gone stays
  open and counts as changed, so that its text can be saved again; one with unsaved changes keeps them, and the user is
  asked which version to keep (inferred). This holds for changes made by any program, not only by Git, and is
  specified in [../shell/changes-outside.md](../shell/changes-outside.md) (stages 1 and 2 there are needed before stage 2
  here).
  - It holds for every operation that can write files of the work tree, also for stashing, applying a stash, a merge, a
    rebase, and a commit, whose hooks can do so, and however the operation ended: one that failed or was cancelled can
    have written some files before (decision).
  - A document whose file has the content that it had is left alone, and nobody is asked about it, also while it has
    unsaved changes (OUTSIDE-004).

### Questions before losing work

- **GITBASE-060** (stage 2) — **What asks first.** These show a question before anything happens (decision, except
  where marked):

  | Action | What the question names | Spec |
  |---|---|---|
  | Undo changes | the file, or the number of files; how many of them are new and will be deleted | GITCHANGES-062 |
  | Undo one difference in a comparison, or some of its lines, or revert the selected lines of a document | this change, or the lines, and the file | COMPARE-108, GITLINK-046 |
  | Amend a commit that is already on the server | the branch, and that others may have the old commit | GITCHANGES-074 |
  | Delete a branch, local or on the server | the branch; the commits that are on no other branch | GITBRANCH-052 |
  | Delete a tag | the tag | GITHISTORY-064 |
  | Force push | the branch, the server, and the commits that will disappear from it | GITREMOTE-044 |
  | Merge, rebase, revert and cherry-pick | both branches, or the commit (public documentation: the product asks before merge and revert) | GITBRANCH-060, GITHISTORY-060 |
  | Rebase commits that are already on the server | as above, and that others may have them | GITBRANCH-062 |
  | Reset a branch | the branch, the commit, the number of commits taken off it, and, for "Delete Changes", the number of changed files that will be lost (public documentation: the product asks) | GITHISTORY-061 |
  | Abort a merge or rebase | that the conflicts already resolved are lost | GITCONFLICT-030 |
  | Replace a conflicted file that was edited | the file | GITCONFLICT-022 |
  | Accept a merge with open conflicts | their number, and that the common text is used there | MERGEEDITOR-061 |
  | Close the merge editor without accepting | the number of open conflicts, or that all are decided | MERGEEDITOR-064 |
  | Delete a stash, or all | the stash, or their number | GITSTASH-024 |
  | Check out a commit instead of a branch | that new commits will be on no branch (public documentation) | GITBRANCH-033 |

- **GITBASE-061** (stage 2) — **How it looks.** A question is the dialog of
  [../shell/question-dialog.md](../shell/question-dialog.md), in the look of the save prompt (EDITOR-121) and the active
  theme (GITBASE-064): a title, one or two sentences of our own, a list of all files or commits concerned, which scrolls
  (revised 2026-12-18, QUESTION-013), and the buttons. The button that does it carries the action's name, such as "Undo
  Changes" or "Delete", never "Yes". The button that does nothing is "Cancel". Cancel is the default button when work
  would be lost for good, so Enter does not lose it; Esc and the close button cancel (decision; the product uses Yes and
  No).
- **GITBASE-062** (stage 2) — There is no "do not ask again" for these questions (decision).
- **GITBASE-063** (stage 2) — What the question named is checked again when it is answered. If it has changed since,
  for example because a file was edited or the branch moved, nothing happens and the question is shown again with the
  new facts (decision). The question before undoing differences is the exception: it does not come again when the text has
  changed (COMPARE-108; decision, 2026-12-30).
- **GITBASE-064** (stage 1) — **All dialogs follow the active theme.** Every dialog, question, list and control of the
  Git feature is drawn by Rustide with theme tokens (AGENTS.md rule 23), its title bar included, and changes with the
  theme. Some published screenshots show the product's questions as white system dialogs; only their labels and
  behavior are taken from there, not their look (operator, 2026-12-18). The colors are those of THEMEDARK-185. The
  light tooltips in the captures are the shell's shared tooltip (MAINWIN-042): Git takes its colors from that one
  token, THEMEDARK-105, and has none of its own, so a dark tooltip would be one change for all of Rustide. The only
  dialogs of the operating system are the pickers for opening and saving files and folders. Windows of other programs,
  such as a credential helper, look as those programs draw them.

### Not implemented yet

- **GITBASE-070** (stage 1) — From stage 1 on, the Git Changes window, the status bar items and the Git menu show all
  their controls in their places. Those whose command belongs to a later stage are marked in the not-implemented red
  (NOTDONE-001 to NOTDONE-005) and turn normal when that stage arrives. A control that shows information as well as
  running a command, such as the branch box, draws the information as usual and its arrow in the red (decision).
- **GITBASE-071** (stage 1) — Controls that need a service Rustide does not have, such as a code hosting account or a
  coding assistant, are not shown at all (decision).

### Details settled while writing the tests

All of this is a decision of 2026-12-18.

- **GITBASE-090** (stage 1) — **File names that are not valid text** are shown with a replacement character for what
  cannot be read. In states, and as arguments of commands, such a name has the quoted form Git itself prints, in double
  quotes with the bytes as octal numbers, so that it can always be named exactly. An agent cannot name such a file,
  because the check of the folders it may use needs a path; it stages it with its folder or with Stage All (decision,
  2026-12-19).
  - Names, e-mail addresses and messages of commits, and the names of files, branches, tags and stashes, can hold
    control characters and marks that turn the direction of writing, with which one text can look like another. Wherever
    Rustide draws them, in the notes beside lines, tooltips, the history and the details of a commit, questions and the
    message bar, each such character is one replacement character. A text of several lines keeps its line breaks and
    tabs. States have the texts as they are, because JSON escapes such characters; for questions QUESTION-068 holds
    (decision, 2026-12-27).
- **GITBASE-091** (stage 1) — **What is taken out of addresses and messages** (GITBASE-036): everything between `://` and
  `@`, and everything from a `?` or `#` on. The user name of the short form `git@server:path` is no secret and stays.
- **GITBASE-092** (stage 1) — **A copied file**, which Git reports only when it is set up to look for copies, has the
  letter A, and its tooltip names the file it was copied from.
- **GITBASE-093** (stage 1) — **Paths as arguments** are absolute. A relative one is refused with a message that says so.
- **GITBASE-094** (stage 1) — **Limits.** Of the text a failed operation printed, the last 64 KiB are kept, and the state
  says when something was left out. The number of a state (GITBASE-081) grows only when what it describes has changed.
- **GITBASE-095** (stage 1) — **Exiting while Git runs.** Reading is ended at once. An operation that changes the
  repository is waited for up to ten seconds, and is then left to finish by itself; Rustide never ends it halfway. A
  lock file that some program left behind is never deleted: the message names it and says that it may be removed when no
  Git is running.
- **GITBASE-097** (stage 1) — **Reading, in detail** (decision, 2026-12-18). Refreshing without an open solution is
  refused with a message. When the first read is ended before it has finished, the repository shows as not readable,
  with the reason. The branch being merged is named after a branch at the incoming commit, otherwise by the commit's
  short id. Reading never starts a program that the repository's configuration names, except the filters that Git needs
  to compare files, and never contacts a server, also not for objects that are missing in a partial clone. Rustide shows
  no signatures of commits, so it has Git leave them alone whatever `log.showSignature` says: no reading starts
  `gpg.program`, also not that of the history, which an agent can open (decision, 2026-12-26). When an agent
  could have changed what such a filter does, reading waits for a person (GITBASE-103). A commit can have a date that Git
  cannot write, such as one before 1970 or one that is no number. That commit has no date, everywhere, a stash no age,
  and everything else of the repository is read as usual (decision, 2026-12-27). Beside the lines of an annotated file
  (GITLINK-040) there is also no date for a commit from the year 2106 on, because Git tells the same second for all of
  them there (decision, 2026-12-27).
- **GITBASE-096** (stage 1) — **Name and e-mail address for commits** are set with `git.set-identity` (`name`, `email`,
  `scope`): `scope` is `all` for every repository, the default when left out, or `repository` for this repository
  only, and any other value is refused. For an agent it needs the permission Commit, because it decides in whose name
  commits are made. The dialog of GITBASE-043 has commands of its own (decision, 2026-12-20):

  | Command | Arguments | What it does |
  |---|---|---|
  | `git.open-identity-dialog` | | opens the dialog, or brings it to the front when it is open |
  | `git.set-identity-name` | `name` | puts the name in the dialog's field |
  | `git.set-identity-email` | `email` | puts the e-mail address in the dialog's field |
  | `git.set-identity-scope` | `scope`: `all` or `repository` | chooses where Git keeps the name and address |
  | `git.confirm-identity` | | "Save and Commit" (GITBASE-043) |
  | `git.cancel-identity` | | closes the dialog without writing anything |

  Every command of the dialog but `git.open-identity-dialog` is refused while the dialog is closed, and a scope other
  than `all` or `repository` is refused. All of them are harmless to agents except `git.confirm-identity`, which needs
  the permission Commit (GITBASE-087): an agent can open and fill the dialog, and only the user can save it while that
  permission is off.
- **GITBASE-100** (stage 1) — **State `git.identity`**, read whole: null while the dialog is closed, otherwise `name`
  and `email` as they are typed, `scope` (`all` or `repository`), and `isSaveEnabled`, which says whether "Save and
  Commit" can be pressed (decision, 2026-12-20).

### Agents

- **GITBASE-080** (stage 1) — Everything in these specs that a person can do has a command, which works headless and
  through MCP, and everything a person can see can be read as state (AGENTS.md rules 22 and 61 to 63). Each spec lists
  its commands and states. Commands that act on "the selected" row take the path, branch or commit as an argument too,
  so that an agent needs no selection.
- **GITBASE-081** (stage 1) — **State `git.repository`**, read whole: which state of GITBASE-004 holds; the
  repository's name and top folder; the branch, or the commit when no branch is checked out; the branch it follows on
  the server, or null; the numbers of outgoing and incoming commits; the operation in progress in the repository, such
  as a merge (GITCONFLICT-001); the number of files in each section; whether a read is running and the number of the
  state, which grows with each new one; the running operation with its progress and whether it can be cancelled; and
  the message bar's text, kind and details. Server addresses are shown as GITBASE-036 says.
- **GITBASE-082** (stage 1) — **An operation goes on after its command returns.** The command's result says that the
  operation has started and gives its number. `git.repository` holds the number, kind and result (running, succeeded,
  failed, cancelled) of the last 20 operations, so an agent can wait for the one it started and read why it failed
  (decision).
- **GITBASE-083** (stage 1) — After its operation has ended, an agent that reads the state sees its effect: the result
  turns to succeeded only when the state read afterwards is in place (decision).
- **GITBASE-084** (stage 2) — **An agent gets the same questions as a person** (GITBASE-060). The command's result says
  that a question is open and the operation has not started. The question is read as state, with its text, its list and
  its buttons, and answered by a command: `shell.question` and `window.answer-question` (QUESTION-060 to QUESTION-067). An
  agent can always answer Cancel; any answer that goes on needs the permission of the action (GITBASE-087), also when a
  person started it, so a commit and staging ask with questions of different kinds. This holds for every kind of question,
  whether the answer saves or not (decision, 2026-12-25): the question before applying or popping a stash, checking out a
  branch or making one needs Discard Unsaved Work for both answers that go on, and the one before undoing a branch change
  needs Commit and is a kind of its own, `git.save-before-undo-branch-change`. Where a second question about the action
  itself follows, that one asks for the permission, and the question about saving needs none. A
  command never takes an argument that skips the question. Rustide needs one such question for all features, not one
  for Git (AGENTS.md rule 58; UNDOREDO-065 needs it too) (decision).
- **GITBASE-085** (stage 1) — **Folders an agent may use.** The repository's top folder can lie above the solution's
  folder. An agent can read the names and states of all changed files, as a person sees them. A command that names a
  path outside the solution's folder and the folders passed on the command line is refused (AGENTS.md rule 63), and so
  is one that names a folder containing such a changed file. Commands on the whole repository, such as Stage All and
  checkout, are allowed, and Commit All and pull are once GITBASE-087 allows them (operator, 2026-12-18).
  - **By the path, not by what the command does** (decision, 2026-12-23). The commands that only change what is shown
    are refused for such a path too: `git.select-change`, `git.toggle-changes-node`, View History
    (`git.view-file-history`) and the other ways to ask for the history of a file. A command that is left to take its
    path from the selected row names that row's path. The result is the sentence of MCPOPTIONS-059; nothing starts, no
    question opens and the rows stay as they were. It is checked when the command runs, before anything is started or
    asked, also for an operation that then waits behind another one (GITBASE-030). A path in a folder that is closed
    to agents (MCPOPTIONS-054, GITBASE-098), and a folder containing a changed file there, are refused at the same
    place with the sentence of that folder.
  - **Open** (decision, 2026-12-23). `git.open-changed-file` for such a file that a person has open goes to that
    document and opens no file, as MCPOPTIONS-059 says for every way of opening. Otherwise it is refused.
  - **`.gitignore`** (decision, 2026-12-23). A command that ignores a file in the agent's folders is refused when the
    `.gitignore` that it would write (GITCHANGES-065) lies outside them, and the result names that file.
  - **Another repository** (decision, 2026-12-23). `git.switch-repository` is refused for a repository whose top
    folder lies outside the agent's folders. The repository of the open solution is the exception: an agent can always
    switch back to it, also when its top folder lies above the solution's folder.
  - **Answers** (decision, 2026-12-23). An agent's answer to a question that a person caused, such as the one before
    Undo Changes, is checked like a command of the agent itself: when it would change a file outside the agent's
    folders, nothing is done, the answer fails with the sentence of MCPOPTIONS-059, and the question stays open for the
    person under its number (QUESTION-070). The same holds for the answer that saves changed documents before a
    command goes on: it fails when it would save a document outside the agent's folders, and then none is saved.
  - **Commands that do nothing yet** answer that they are not implemented, as for everybody (GITBASE-070). Each gets
    this check when it is implemented (decision, 2026-12-23).
  - **Other spellings** (decision, 2026-12-23). A path that leads through the solution's folder and out of it again by
    a parent segment (`..`) is outside, and gets the sentence of MCPOPTIONS-059 like every other. So is a path that a
    link leads outside: a command that changes something looks up on disk, in the background and before it starts, where
    the path leads.
  - **While that is looked up** (decision, 2026-12-23), nothing has started and no question is open. The command's result
    says that the operation has started and gives its number (GITBASE-082), also for a command that asks first. A path
    that leads outside ends the operation as failed: `git.repository` holds the sentence of MCPOPTIONS-059, followed by
    the path that was named, as the operation's problem and as the message bar's text, and the status bar shows it. When
    a question comes first, the operation's result is "asked", and what follows the answer is an operation of its own.
    What an agent starts meanwhile waits in order or is refused, as while an operation runs (GITBASE-030). A person's
    commands are never looked up and do not wait for it.
  - **An answer and links** (decision, 2026-12-23). An agent's answer is checked by the names before the question closes,
    and a document that it would save also by where its path led when it was read. Where the other paths lead is looked
    up after the question has closed and before anything is saved or done. When one leads outside, nothing is done, the
    agent is told as for a command, and a person's question is asked again as it was, under a new number. The question of
    COMPARE-108 is asked again also when an agent caused it (decision, 2026-12-30).
- **GITBASE-087** (stage 1) — **Dangerous Git actions are off for agents** unless the user has turned them on, which
  cannot be done yet (operator, 2026-12-18; AGENTS.md rule 63, ADR 0006). An agent that runs one gets a result that says
  that it did not run, which permission is missing and that only the user can turn it on; nothing changes and no
  question opens. The permission is checked before anything else, so the result is the same whatever the repository's
  state. Agents can read everything, stage and unstage, and write the commit message, so that the person only has to
  press Commit. Under the permission **Commit**: `git.commit-all`, `git.commit-staged`, `git.cancel-operation`,
  because what it cancels is a commit that a person may have started (decision, 2026-12-19), `git.set-identity` and
  `git.confirm-identity` (GITBASE-096), and in later stages amend, merge, rebase, continuing, skipping or aborting
  one, revert, cherry-pick, reset, pull and deleting a branch or tag. Under **Discard Unsaved Work**: undoing changes,
  replacing a conflicted file that was edited, checking out over changed files, and dropping stashes. Under **Push**:
  push, sync, force push, pushing tags and deleting on a server. A command that does both, such as Commit All and
  Push, needs both. People are not affected.
- **GITBASE-101** (stage 1) — **Hooks run programs** (decision, 2026-12-25). Git runs a repository's hooks for many
  operations, also for staging and checking out. A Git operation of an agent needs **Run Programs** besides what it needs
  anyway when a hook lies where Git takes them from, wherever that is, because a hook often calls files of the work tree,
  which the agent may change. It needs it as well when Git takes them from a folder that the agent may change, such as one
  in the work tree that the repository's configuration names.
  - Without it, nothing is run: the operation ends as failed with the text of MCPOPTIONS-043, which names Run Programs,
    in `git.repository`, the message bar and the status bar, as in GITBASE-085.
  - Where the hooks lie, also behind a link, is looked up in the background before the operation starts, each time,
    together with where its paths lead. For a folder that the agent may change it does not matter whether it exists or
    holds a hook yet. The one in Git's own data folder, which is closed to agents (GITBASE-098), and one outside the
    agent's folders stand in the way of nothing as long as they hold no hook. Any hook counts, whether or not this
    operation would run it.
  - No hook is left out silently, for nobody.
  - **What the agent may change** (decision, 2026-12-25). Every folder in the work tree counts as one, also outside the
    agent's folders or closed to it, because checking out and pulling change what is in it. Only Git's own data folder
    does not. A hook that is itself a link counts as lying where the link leads. The examples that Git puts beside the
    hooks (`*.sample`) are no hooks. When Rustide cannot find out where the hooks lie, the operation needs Run Programs
    as well.
  - **What was looked at is what counts** (decision, 2026-12-25). Git is told to take the hooks of that operation from
    the folder that was found, so that a configuration file or a link that changes meanwhile leads to no other hooks.
  - **An agent's answer** (decision, 2026-12-25) to a person's question is refused for this reason before anything is
    saved, and the question is asked again, as GITBASE-085 says of a path that leads outside. A question that came after
    Git had refused something, such as a push or a checkout with changes in the way, is not asked again: the person runs
    the command again.
  - **Programs that Git's configuration names** (decision, 2026-12-26). An operation of an agent needs Run Programs too
    when the configuration, whichever of its files says so, names a program for Git to run and its command names
    something that the agent may change: in the work tree, or in a folder that the agent was given. These settings count:
    `core.fsmonitor`, `core.sshCommand`, `core.gitProxy`, `core.askPass`, `core.editor`, `core.pager`,
    `core.alternateRefsCommand`, `sequence.editor`, `pager.*`, `credential.helper`, also for one address, `diff.external`,
    `diff.*.command`, `diff.*.textconv`, `interactive.diffFilter`, `filter.*.clean`, `filter.*.smudge`,
    `filter.*.process`, `merge.*.driver`, `gpg.program`, `gpg.*.program`, `gpg.ssh.defaultKeyCommand`,
    `trailer.*.command`, `trailer.*.cmd`, `uploadpack.packObjectsHook`, `remote.*.uploadpack`, `remote.*.receivepack`,
    `submodule.*.update` with a `!`, and an address of a remote that begins with `ext::`. As for hooks, it does not matter
    whether this operation would run the program; which files a filter or a merge driver is for is not looked at. A
    command of the user's own (`alias.*`) and tools that Git runs only when it is asked for them (`difftool.*`,
    `mergetool.*`) do not count, because Rustide never asks for them.
  - **What a command names** (decision, 2026-12-26). The command is taken apart into words as a shell does it, with quotes
    and escaped blanks, also inside a quoted word, and at an equals sign. A word names something when it leads to a file or
    folder that is there, seen from the top folder or by its whole path, also in the spelling of Git's own shell on
    Windows (`/c/...`), and also behind a link. A word with a slash that leads into such a folder counts before anything
    is there. One without a slash counts only when something is there, because otherwise `ssh` could be a file that
    somebody adds later; it is looked up again before each operation. A word with a slash in which the shell would put in
    something that Rustide does not know, such as the output of a program, counts. The short name of a credential helper,
    such as `cache`, is no file.
  - **What stands in the way of nothing**: a command that names nothing there, such as Git LFS, a credential manager or
    `ssh`; one that names only something in Git's own data folder, which no agent can change; and a value of
    `core.fsmonitor` that only switches Git's own monitor on or off.
  - **A configuration file that the agent may change** (decision, 2026-12-26). The configuration can take in a file of the
    work tree (`include.path`). Every program that such a file names counts, whatever the command is, because the agent
    could write any command there.
  - **Known limits** (decision, 2026-12-26). A hook that another program adds to the folder between the look and Git's run
    is run; that takes a second program, which needs no Rustide. The same goes for a configuration that another program
    changes in that moment. Hooks that the configuration itself defines (`hook.*.command`) are not looked for, because the
    Git versions that Rustide was tested with do not have them, and hooks and settings of submodules were not tried.
    Programs that environment variables name, such as `GIT_SSH_COMMAND`, are not looked at: whoever starts Rustide sets
    them, and no agent can.
  - People are not affected, and nothing is looked up for an operation of a person (AGENTS.md rule 24).
- **GITBASE-102** (stage 1) — **An agent's operation that waits is checked again** (decision, 2026-12-25; MCPOPTIONS-041).
  When its turn comes, before a document is saved for it and before Git starts, everything is checked as if the agent ran
  the command at that moment: whether MCP is on, the permissions it needs now, and the folders. This holds for one that
  waits behind another operation (GITBASE-030), and for one that waited until it was known where its paths lead
  (GITBASE-085). A checkout that was harmless when it was asked for needs Discard Unsaved Work when there are changes by
  then. A refused one ends as failed with the text of MCPOPTIONS-043, and those behind it go on. The folders are checked
  with what has changed in the repository since: a folder that the operation names and that holds a changed file outside
  the agent's folders by then is refused (GITBASE-085). When another solution or repository is shown by then, nothing is
  done either (GITBASE-015) (decision, 2026-12-25).
- **GITBASE-103** (stage 1) — **Rustide's own reading waits for a person** (decision, 2026-12-26) when Git would run a
  program for it that an agent could have changed. Otherwise an agent could write a script that a filter names, or a
  `.gitattributes` that puts the filter to use, and the next read would run it without Run Programs.
  - **When.** Two things have to come together. The configuration names a program that Git runs for reading and that
    names something the agent may change, both as GITBASE-101 says, a configuration file that the agent may change
    included. And an agent has written something in the work tree, or in a folder that it was given, since a person
    last went on: any file, whatever its name, by a save, also a person's save of an agent's text, by a command that
    makes, moves or deletes files, or by a Git operation that changes files.
  - **Which programs.** Those that reading can run: `filter.*.clean`, `filter.*.smudge`, `filter.*.process`, and
    `gpg.program` and `gpg.*.program`, which Git runs for listing commits when `log.showSignature` is on. Which files a
    filter is for, and whether that setting is on, is not looked at. The other settings of GITBASE-101 do not count
    here: reading switches the file monitor off, contacts no server, opens no editor and asks for no differences in a
    form for which Git would run a program.
  - **What waits.** Every read that nobody has asked for just then: after a change on the disk, a save, or the window
    becoming active, the first one after opening the solution, and the last commit's text for the marks in the editor
    margin (GITLINK-030), which stay away for a file that was not read yet. What was read last stays. When another
    repository is shown by the time an operation has ended, reading its own once more for the files that it changed
    (DIAG-016) waits as well.
  - **What is said.** The message bar and the status bar say "Rustide has not read the Git repository again, because an
    AI agent changed files and Git would run a program that lies among them. Refresh to go on." In `git.repository`
    the field `waitsForPerson` is true, which marks the state as old; `isReading` is true while Rustide looks up whether
    it has to wait, and false while it waits. When nothing was read yet, `status` is `not-read`. The message goes when
    Rustide reads again.
  - **When it ends.** When a person runs `git.refresh` or starts any operation of Git: that reads, and what agents have
    written up to then no longer counts. What an agent writes afterwards counts again. Typing, saving, opening a window
    or a file, and showing the Git windows are not going on, nor is opening or building the solution, which says nothing
    about Git. Going on here does not end the notes of MCPOPTIONS-067 for the build either.
  - **What a person can do meanwhile.** While Rustide waits, a person's Git commands stay enabled, although what was read
    is old or nothing was read yet: they are the way to go on. When what is known offers a command nothing to do, it
    reads the repository in place of its work, and the status bar says "Rustide reads the Git repository again first,
    because what it knew was old. Try this again after that."
  - **Agents.** `git.refresh` of an agent needs Run Programs while this holds, and is refused with the text of
    MCPOPTIONS-043; when it is not known yet, it waits as Rustide's own reading does. While Run Programs is on for
    agents, nothing waits, and nothing is ended by that: when it is switched off again, what was written still counts.
- **GITBASE-104** (stage 1) — **A tab that shows something of Git belongs to one repository** (decision, 2026-12-27): an
  annotated file, two compared commits or branches, the details of a commit, and a comparison with a version that Git
  keeps.
  - What the tab is kept as names the repository, so the same commit, branches or version of another repository, also of a
    copy, open a tab of their own. The repository stands there as a number, because an agent reads what a tab is kept as,
    and the top folder can be closed to it.
  - Everything that the tab reads, shows, links to or offers in a menu is asked of that repository, whichever is shown
    meanwhile. A command that names a commit takes the repository of the active tab when that tab names the commit and
    the file is in its repository, and otherwise the one that is shown. For an agent that counts only when the file of
    the tab is open to it. Opening the details of a commit in a tab from the tab that has them already opens those of
    the repository that is shown.
  - What cannot be done while another repository is shown is disabled, and not refused afterwards: "View History", "Open"
    and "Blame (Annotate)" of a commit's file, staging or unstaging a difference or a compared file, and reverting,
    resetting to, amending, tagging and cherry-picking a commit in the tab with its details.
  - Such a change never reaches the repository that is shown instead. A command that changes the shown repository and names
    the commit of the active tab, by its whole id or by its first digits, is refused for people and agents while that tab
    belongs to another repository, also when both are copies with the same commit. A question, or the dialog of a new tag
    or of a squash, that was opened for one repository does nothing when another one is shown by the time it is answered
    (decision, 2026-12-27).
  - When a read finds another repository around the solution, the same goes away as when a person chooses another one
    (GITBAR-013): every dialog and form, an open question, a ticked Amend, the selected rows, the shown stash and the
    message bar. A read that finds none leaves them, because the same repository can be found again (decision,
    2026-12-27).
  - A tab that follows the last commit follows that of its own repository. While another one is shown it stays as it is.
  - An annotated file, and a file compared with the last commit, belong to the repository that the file is in now, which is
    found anew with each reading. So a repository that was made around the file since is asked once it is shown.
  - **What Git says of a failure** is for people. It can hold paths and names, so an agent reads in the states of these
    tabs only that something failed.
  - Git is always told where the names of commits end, so that a file which is called like a commit, or `HEAD`, hides
    none.
  - **Later sessions.** An agent's writing is noted for the repository in Rustide's private folder, as MCPOPTIONS-067
    says of build files: before the writing begins, found by every solution in that repository and whatever way leads
    to it, "something was written" when it cannot be read, and ended only by a person who goes on. A note is made only
    when such a program is configured at that moment, or when the configuration takes in a file that the agent may
    change. So nobody without one gets a note. When it cannot be made, the agent's writing fails before it begins with
    "This did not run. Rustide could not note that an AI agent changes files of this Git repository." A person's save
    never fails for this.
  - **Without Git** (decision, 2026-12-26). When Git cannot be started, it runs no program either. Then Rustide does not
    wait, but says that Git is missing, as always (GITBASE-004).
  - **What it costs.** As long as no agent has written anything, nothing is looked up, with or without such a program.
    After that the configuration is looked up in the background when an agent writes and before Rustide reads by itself
    (AGENTS.md rule 24).
  - **Known limits.** When the user configures such a program only after the session in which an agent wrote, the next
    session does not know of that writing. The same holds for one that is configured less than a second before the agent
    writes, because the answer is kept that long, so that writing a thousand files does not run Git a thousand times. This
    session knows of the writing in both cases. A read that is running when an agent begins to write goes on. The filters of
    submodules, which have a configuration of their own, are not looked at. A repository whose `core.worktree` names a work
    tree elsewhere is known by the folder that has its `.git`, so what agents write in that work tree is not noted for it.
- **GITBASE-099** (stage 1) — **Temporary files of a save stay out of Git** (decision, 2026-12-20). When a save was cut off,
  its temporary file can lie in the repository, where it could not be in `.rt` (FILECMD-044). It is not listed as a change, and no operation of Rustide
  takes it: Commit All does not commit it, and says that there is nothing to commit when it is the only new file; Stage
  refuses it by name; stashing and discarding everything leave it on the disk, since it can hold the only copy of a text.
  One that Git tracks already, because something else has committed it, is a file like any other, so that no change of a
  tracked file is hidden (decision, 2026-12-20).
- **GITBASE-098** (stage 1) — **Git's own data folder is closed to agents**, whatever their permissions (decision,
  2026-12-19). Its configuration and hooks name programs that Git starts, also while Rustide only reads the repository
  (GITBASE-097) or stages files, so an agent that could write there could run any program. Every command that names a
  path is refused when the path is an entry named `.git` or lies in one: at any depth, whether it exists yet or not, in
  any spelling the operating system takes for that name, and also when it is reached through a link. This holds inside
  the folders an agent may use too. The result says "This did not run. AI agents cannot use Git's own data folder."
  Names such as `.gitignore`, `.gitattributes` and `.github` are ordinary. FILEOP-212 says the same for file operations.
  - **It holds for files, not only for paths in a command** (decision, 2026-12-19). What an agent starts opens no file of
    that folder in whatever way it is named: a node of the Solution Explorer, an entry of the Error List, a line of the
    output, going back and forward. An agent can go to a document from it that the user has opened, but is not told its
    text (MCPOPTIONS-054; decision, 2026-12-25), and
    what an agent starts does not edit it, undo in it or save it, also without naming it. Save All leaves such a
    document out when an agent started it, and the result names it; a build that an agent started does not begin, as when
    a file cannot be saved (BUILD-021); and when it would have been lost by going on, such as after an agent's answer to
    the question before closing or exiting, nothing is done at all. People are not affected. The same
    holds for Rustide's settings folder (MCPOPTIONS-054), with the one check in Rustide itself (MCPOPTIONS-055).
  - **Under another name.** When `.git` is a file or a link that names another folder, or the repository's data lies
    elsewhere, that folder is closed too as soon as the repository has been read. Folders that only hold hooks under an
    ordinary name are ordinary files, like the code that a build runs; what an agent then needs to have Git run them is
    in GITBASE-101.
  - **No repository without `.git`.** Git also takes a folder for a repository that holds `HEAD`, `objects`, `refs` and
    `config`. Rustide finds no such repository by itself, so that a few ordinary files cannot become one.
- **GITBASE-086** (stage 1) — **Long lists** are long states
  ([../shell/reading-long-state.md](../shell/reading-long-state.md), LONGSTATE-001): the changed files, branches,
  stashes and commits.

## What the access to Git has to be able to do

Which program or library talks to Git is not chosen here. ADR 0005 holds the operator's decision about the installed
Git program. This list is for checking a candidate; a number in brackets is the first stage that needs the line.

1. (1) Find the repository of a folder, and its top folder and Git data folders, also for linked worktrees, submodules
   and repositories with a separate Git folder.
2. (1) Say which version of Git is installed, or that none is.
3. (1) Read in one pass, as one consistent state: the branch or detached commit, a repository without any commit, the
   followed server branch and the commits ahead and behind, and for every changed file its staged state, its unstaged
   state, renames with the old name, new files one by one and not only their folder, conflicts with their kind, and
   submodules.
4. (1) Do that without taking locks, writing to the repository, contacting a server or asking anything, within the
   targets of GITBASE-021 for 100,000 files, and stop quickly when the result is no longer needed.
5. (1) Give paths exactly, whatever characters they hold: spaces, line breaks, non-Latin letters, characters that are
   not valid text, and paths over 260 characters on Windows.
6. (1) Respect the ignore rules at every level, attributes, line ending conversion, filters such as large file storage,
   sparse checkouts and file name case settings, exactly as the user's command line does.
7. (1) Stage and unstage single files, folders and everything, including new, deleted and renamed files, also before
   the first commit, and for 100,000 paths in one go.
8. (1) Commit what is staged, or everything, with a message of any text, with the user's identity, hooks, signing and
   configuration, and return the new commit's id.
9. (1) Read and write single configuration values, for all repositories and for this one.
10. (1) Tell apart success, refusal, failure and cancellation, and hand over everything written by Git, hooks and
    servers, unchanged.
11. (1) Tell whether a merge, rebase, cherry-pick or revert is in progress, and at which step.
12. (2) Amend the last commit, with or without a new message; say whether a commit is on a server branch.
13. (2) Put files back to their staged or committed content.
14. (2) Stop tracking a file without deleting it; say which rule ignores a path.
15. (3) List local and server branches with their commit, followed branch and date, 10,000 of them within a second;
    check out, create, rename and delete branches, locally and on a server; say which commits are on no other branch.
16. (4) Fetch, pull (by merge or by rebase), push, push with tags, and push with force only if the server still has
    what was last seen; for a named remote; with progress as numbers, and cancellable.
17. (4) Use the user's credential helpers, SSH agent, proxies and certificates, and fail instead of waiting for input
    in a terminal.
18. (4) List, add, change and remove remotes.
19. (4) Read the three versions of a conflicted file, take one side, mark it resolved, continue and abort.
20. (5) Stash with or without new files, with or without keeping what is staged; list, show, apply, pop and delete
    stashes; merge and rebase branches.
21. (6) Read the history in parts, newest first, with parents, author, date, message, branch and tag names, from a
    repository with a million commits, the first part within half a second; filter it by text, author and file; read
    the files of a commit; revert, reset, cherry-pick, tag.
22. (L1) Read a file's content as committed, as staged and at any commit, with the same conversions as a checkout.
23. (L3) Say which lines of a text differ from the committed version, for unsaved text too.
24. (L4) Say for each line of a file which commit changed it last, in parts, and cancellable.
25. (1) Work the same on Windows, Linux and macOS, with an installed Git of the last five years.

## Edge cases

- **A repository without a commit**: the branch name shows, all files are new, and Commit All makes the first commit.
- **The solution's folder is itself ignored** by the repository above it: the repository counts as not being there
  (decision).
- **The solution is closed** while a read runs: the read is dropped and the window shows its empty state.
- **The repository's folder disappears**, for example with a removed drive: the state of GITBASE-004, "cannot be read".
- **A repository from an unknown source** can name programs in its own configuration that Git runs, also while reading
  its state. What Rustide reads by itself (GITBASE-011) must not start one that only
  the repository's own configuration names, as far as Git allows to turn it off for a single run; a file monitor
  (`core.fsmonitor`) set there to a program is the known case. Filters that Git needs to compare files correctly still
  run. What the user starts, such as a commit with its hooks, runs as on the command line (decision).

## Out of scope

- Hosting services: accounts, pull requests, issues, their menus and links (GITBASE-071).
- Coding assistants: generated messages and reviews.
- Version control systems other than Git.

## Open questions

1. *Answered (operator, 2026-12-18):* only with the permission of the action, which is off by default; it can always cancel
   (GITBASE-087).
2. With unsaved changes in an open file, should Stage and Commit ask as GITBASE-050 says, or save without asking?
   *Answered (operator, 2026-12-18):* ask. Please also try it in the product: change a file without saving, then press
   Commit All. *Answered (observed, 2026-12-19):* GITBASE-050; it asks.
3. Please capture the Git Changes window while a fetch or a push is running, best against a slow server. *Answered
   (observed, 2026-12-19):* GITREMOTE-020.
4. The repository can be larger than the solution's folder. May an agent commit, pull or switch branches there, which
   touches files outside the solution's folder? *Answered (operator, 2026-12-18):* yes, within GITBASE-087, but it
   cannot stage or undo single files outside.
5. *Answered (2026-12-18):* what happens to open files that another program changes is in
   [../shell/changes-outside.md](../shell/changes-outside.md) (GITBASE-052).
