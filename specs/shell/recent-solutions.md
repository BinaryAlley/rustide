# Recent projects and solutions

Observed in: Visual Studio 2022, Windows, Dark theme
Observer: the operator's capture of 2026-12-20, read by an agent session
Sources: one capture (not kept in the repository)

## Summary

The File menu lists the solutions that were open last, so that one click opens one again.

Each requirement names its source: **observed** or **decision**.

## Requirements

- **RECENTSLN-001** — File > Recent Projects and Solutions opens a submenu with a row for each solution, the one opened last at the top: `1 Shop.slnx
  (C:\Code\Shop)`, that is its place in the list, its file name and its folder in brackets (observed). The digit of the first
  nine is the row's access key (decision). A long folder is shortened in its middle (decision).
- **RECENTSLN-002** — A solution comes to the top when it has been opened, by whatever way, also the one that is open now. Each is there once,
  compared as the operating system compares paths. One that could not be read is not added (decision).
- **RECENTSLN-003** — The list holds the last 10 (observed), or as many as a setting in `specs/options/` says when there is one.
- **RECENTSLN-004** — A click opens the solution as File > Open does, which closes the open one with its documents (RECENTSLN-008). When its file is gone,
  a dialog says so and offers to take it off the list; the open solution and all documents stay (decision, revised by the operator 2026-12-25).
- **RECENTSLN-005** — The list is kept for the user between runs, beside the settings, and is written in the background and as a whole. When several
  Rustide windows run, none loses what another added. A list that cannot be read counts as empty and never stops the start
  (decision).
- **RECENTSLN-006** — While the list is empty the submenu has one disabled row "(None)" (decision).
- **RECENTSLN-007** — The command `file.open-recent-solution` with `place` (1 is the top) opens one. It needs the same permission for agents as opening a
  solution does (ADR 0006). The list is in the state `shell.recentSolutions` (AGENTS.md rule 61).
- **RECENTSLN-013** — **What an agent reads of the list** (decision, 2026-12-26). Where a person works is theirs to tell. Of a solution that lies
  outside the folders an agent may use (MCPOPTIONS-059) the agent reads in `shell.recentSolutions` only that there is one at that place, with
  `withheld` set, and in `shell.menus` "A solution outside the folders AI agents may use" in place of its name and path. The places keep their
  numbers, also in front of that text, so that `file.open-recent-solution` means the same for both; its result, the status bar and any question
  about it name such a solution to an agent only once it is open. `withheld` is the sentence that other states have for a file in a closed folder
  (MCPOPTIONS-054). What lies in its folders it reads as a person does. The rule looks at the folders of each connection when the state is read, so
  that what an agent has read once can be withheld later, and at where a path leads, not at how it is written. While Rustide has not found out yet
  where it leads, the solution is withheld. One in a folder that is closed to agents counts as outside, also in the folder of the open solution.

### Closing the open solution

- **RECENTSLN-008** — **The documents close with their solution** (operator, 2026-12-25). File > Close Solution, File > Open > Project/Solution and a row
  of the recent ones close every open document. That includes files that were opened without a solution: they belong to none, and go with the next
  opening. Tabs that show no file, such as the Git Repository window, are no documents in this sense: they stay, and show what their specs say for
  the time without a solution (decision). The Memory Profiler stays with its snapshots too, so nothing is asked about them (MEMPROF-100). What was
  open comes back with the solution (SOLSTATE-020). Files on Rustide's command line stay beside the
  solution there, because they are opened with it (SOLSTATE-029). In the same way a solution that is opened with recovered documents (RECOVER-042) closes
  no document and asks nothing. A new file that was never saved closes with the solution too while it has a text to lose, after the question (decision).
  Comparisons of files close as well, and unsaved text that only they show is in the one question (COMPARE-109). Close Document Tabs closes the same
  tabs, comparisons of files too, after one question (decision, 2026-12-30).
- **RECENTSLN-009** — **One question for everything that is not saved**, the save prompt (EDITOR-121), of the kind
  `documents.save-changes-before-closing-solution`, because its answers need more of an agent than those before a single document closes (RECENTSLN-012).
  It is the same whether the solution only closes or another one is opened. It lists the documents with unsaved changes, new files that were never saved
  among them, and after them the changed solution and project files (BUILDCONFIG-052).
  When nothing is unsaved, nothing is asked. It is asked anew as QUESTION-022 and QUESTION-023 say (decision, 2026-12-25).
- **RECENTSLN-010** — **The order** (decision, 2026-12-25): find out whether the other solution can be opened; ask; save, which asks about files that
  another program has changed (OUTSIDE-040); remember which documents are open (SOLSTATE-024); close the documents and the solution; open the other one.
  - Until everything is saved nothing is closed. After Cancel in either question, and when something could not be saved, all documents, the solution,
    a build and a debugging session are as they were, except that files that were written before stay written. The status bar says what could not be
    saved.
  - Another solution whose file is not there, cannot be read or makes no sense is noticed first: nothing is asked or closed, and the status bar gives
    the reason. A solution file whose last save was cut off counts as one that can be opened, since opening it finishes the save (FILECMD-042). What
    goes wrong only later, such as a project that cannot be loaded, is shown in the solution that is open then. While Rustide looks, the status bar
    says which solution is being opened, and Close Solution gives that up together with the open one, as for one that loads.
  - When another solution is there by the time an answer comes, the answer is about nothing any more, and nothing happens.
- **RECENTSLN-011** — **What runs** (decision, 2026-12-25). A build is cancelled without a question (BUILD-043). During a debugging session Close Solution
  asks first whether to stop it, and asks about unsaved changes after Stop Debugging; Cancel in that second question leaves the solution and the documents
  open, but the session has ended then, as the first answer said (DEBUGRUN-028). Another solution cannot be opened during a session (DEBUGRUN-080), also
  not when it began while the question was open.
- **RECENTSLN-012** — **Agents** (decision, 2026-12-25). Closing and opening need Open Solutions, as ever. Unsaved changes are everybody's: "Don't Save"
  needs Discard Unsaved Work, whoever made them. When a document with unsaved changes is one that the agent may not use, nothing is asked or closed, and
  the command fails and names it, as before an exit (MCPOPTIONS-059, GITBASE-098). Changed project files outside its folders stay as BUILDCONFIG-054
  says.
  - **What follows from an answer counts** (QUESTION-062). Every answer after which the solution closes needs Open Solutions, whoever asked for the
    closing or the opening: "Save" and "Don't Save", and in the second question, about files that another program has changed (OUTSIDE-040), "Save My
    Version" and "Load from Disk". It is needed beside what the answer needs by itself: Discard Unsaved Work for "Don't Save" and "Load from Disk", Delete
    Files for "Save My Version". So does "Stop Debugging" at the question before the solution closes during a session (DEBUGRUN-028), beside Run
    Programs, also when unsaved changes are asked about after it, and "Close" at the question about what documents keep nowhere else (MEMPROF-100), beside
    Delete Files. Cancel needs nothing. Without the permission the answer is refused, nothing is saved or closed, and the question stays.
  - The state `shell.question` lists these permissions at the answers, and says of each whether an agent may give it now (QUESTION-060). So the
    questions about documents are kinds of their own before the solution closes: `documents.save-changes-before-closing-solution`,
    `documents.save-over-changes-before-closing-solution` and `documents.lose-contents-before-closing-solution` (decision, 2026-12-26).
  - When Open Solutions or MCP is switched off after the agent's answer, while the files are being written, nothing closes, and the status bar says why
    (MCPOPTIONS-066). What was written stays written.
  - The questions before a single document closes and before Rustide exits stay as they are: the first need no permission for closing, and the others need
    Exit Rustide (EXITING-020), not Open Solutions, although the solution goes with Rustide.
  - An agent that answers a person's question so that another solution is opened must also be allowed to use the file of that solution; otherwise its
    answer is refused and the question stays (QUESTION-070). Where the path of that file leads is looked up on disk for the agent before anything closes.
    When only the disk shows that it leads outside the agent's folders, the documents and the solution stay open, and the status bar says why.

## Out of scope

- Recent Files, and pinning entries.
