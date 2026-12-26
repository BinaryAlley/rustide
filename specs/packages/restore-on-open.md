# Packages are restored when a solution is opened

Observed in: not operated for this spec; the operator, who uses the product daily, says that it restores on opening
Observer: none; the coordinating session wrote it from the operator's report and decisions of 2026-12-19
Sources: the operator; [../options/pages/nuget-package-manager.md](../options/pages/nuget-package-manager.md) (from
operator-provided captures); [../build/building.md](../build/building.md), BUILD-023

## Summary

Someone who clones a repository and opens its solution has none of the packages it needs. Without them Rustide cannot
know the types, so colors by meaning and completion are missing (reported by the operator on Linux, where `dotnet
restore` helped). So Rustide restores the packages by itself after it has opened a solution. The tree comes first,
because seeing the projects at once is what makes opening feel quick (operator).

Everything here is stage 1 unless marked otherwise. Sources: **operator** or **decision** (a choice of this project),
both of 2026-12-19.

## Requirements

### When

- **RESTORE-001** — **After a solution is opened, its packages are restored by themselves** when some are missing or out
  of date (operator). Nobody has to ask for it or to know the command.
- **RESTORE-002** — **The tree comes first.** The restore starts only when the tree shows all projects and the documents
  on screen can be used (operator). It takes nothing away from them: it runs in a process of its own with a lower
  priority, so typing, scrolling and expanding nodes stay as quick as ever (decision; AGENTS.md rule 24).
- **RESTORE-003** — **Only if it is needed.** Rustide looks first, in the background. Nothing is started, and nothing
  shown, if for every project the last restore succeeded, what it wrote is there, none of the files it depends on is
  newer, and the packages it names are in the package folder. In doubt it is started, since a restore for nothing costs
  only time (decision). Once the records of builds exist, UPTODATE-040 decides instead.
  NuGet goes by contents and leaves its files as they are when there is nothing to do, so a project file with a new time
  but nothing new for its packages would be restored at every opening. So after a restore that succeeded, Rustide sets
  the time of NuGet's own note about it, `project.nuget.cache`, to the moment the restore began. Its content is never
  changed, nor is the time of any other file (decision, 2026-12-19).
- **RESTORE-004** (stage 2) — The same happens when a project file or one it imports has changed on disk and names other
  packages (OUTSIDE-070) (decision).
  In detail (decision, 2026-12-26): once the changed projects have been read again, Rustide looks as RESTORE-003 says, so a
  project file that is newer than the last restore is enough. It looks once for all of them, after a build or a restore
  that runs. A change like this is a new reason, so it looks also after a restore that has failed (RESTORE-014). What runs
  meanwhile does not know of the change (RESTORE-054). Not yet so for changes by other programs (OUTSIDE-001).

### What the user sees

- **RESTORE-010** — **While it runs** the status bar shows "Restoring packages..." in the place for what runs
  (MAINWIN-046), with a cross that cancels it. The bar has no known end and says so by moving (decision).
- **RESTORE-011** — What NuGet says goes to the Output window, with a source of its own named "Packages". The window does
  not come forward for it (decision).
- **RESTORE-012** — **Colors and completion come by themselves** as soon as the packages are there: the solution is
  loaded again for the language services, and every open document gets its colors without being opened again
  (operator: today it had to be). Text, caret, selection, scroll position and the steps of Undo stay as they are. What
  was known before stays in use until then. If the first load is still going on, the new one takes its place, so that
  two never run at once, and if the restore changed nothing, nothing is loaded again (decision).
- **RESTORE-013** — **What works without packages works from the start.** The solution's own types and those of .NET have
  their colors as far as they can be known before the restore has ended. One project without packages takes nothing away
  from the others (decision).
- **RESTORE-014** — **If it fails**, the errors are in the Error List as NuGet words them, each with its project, and the
  status bar says "The packages of 3 projects could not be restored." or names the one project. The solution stays open
  and usable. It is not tried again by itself until the solution is opened again or built (decision). That holds too for a
  restore that somebody has started by the command while Rustide still looked whether one is needed: it takes the place of
  that look (decision, 2026-12-26).
- **RESTORE-015** — Without a connection the same holds. Packages that are on this computer already are used (decision).

### Together with other things

- **RESTORE-020** — **A build that is started meanwhile** waits until the restore has ended; its status says "Restoring
  packages..." until then. It does not restore a second time for nothing. Cancelling the build does not cancel the
  restore (decision).
- **RESTORE-021** — **Closing the solution, opening another one and exiting** end the restore at once, without a question.
  Nothing half-finished is believed later (RESTORE-003) (decision).
- **RESTORE-022** — **The command** `packages.restore`, "Restore NuGet Packages", does the same when the user asks for it,
  whether it seems needed or not. It is disabled without a solution and while a restore or a build runs (decision).

- **RESTORE-043** — **What an agent wrote waits for a person.** Restoring runs what the project files say. So when an agent
  has changed files that the projects are made from, Rustide does not restore by itself (MCPOPTIONS-061, MCPOPTIONS-066)
  and the status bar says what is said for reading the projects (MCPOPTIONS-065). It goes on by itself as soon as a
  person does something for which the whole solution is read or built; the command and a build of a person do that too
  (decision, 2026-12-26).
- **RESTORE-044** — **A build that restores brings packages too.** After every build that could restore, Rustide looks once
  whether something came, and then loads the solution again as in RESTORE-012. It does not restore by itself afterwards:
  what is missing still could not be restored. The errors of an earlier restore go when such a build begins, since the
  build tells of them again. A build that does not restore only puts the restore after opening off until it has ended.
  While a build waits for a restore, the bar and the cross in the status bar are those of the restore (decision,
  2026-12-26).
- **RESTORE-045** — **Features ask with one call.** A feature that changes which packages the solution needs, such as
  adding a project or a reference (NEWPROJ-062), runs `packages.restore` for whoever is behind it, and tells them when
  that was refused, and why (decision, 2026-12-26).
  **While a restore or a build runs**, the call is no refusal but is remembered, and one restore runs after that has ended,
  however it ended and however many features have asked (decision, 2026-12-26). The command itself stays disabled then
  (RESTORE-022). For whom it runs:
  - An agent's call is remembered only when the agent has what the command needs at that moment (RESTORE-048), and otherwise
    refused as always. It is asked again right before the restore starts (RESTORE-049). If something is missing by then,
    nothing runs, and that restore has failed with the text of MCPOPTIONS-043.
  - What a person has asked for runs whatever became of an agent's call, and is never done with the agent's permissions. It
    starts without anybody asking just then, so what an agent has written since the person asked is not restored with it: it
    waits then as in RESTORE-043, unless an agent that has asked too may have it done itself.
  - All of it is forgotten when the solution closes and when Rustide exits. Whoever cancels a running restore does not want the
    one after it either; an agent that cancels one leaves what a person has asked for. When downloading is switched off by then
    (RESTORE-030), nothing runs.
- **RESTORE-046** — **What a file or another process says is checked first.** Rustide looks only at files whose absolute
  path the language host named, at most 10,000 for each project, and at packages that NuGet's note names on this
  computer or beside the solution, never on another one. If something is not so, nothing is known, and the packages are
  restored (RESTORE-003). The host refuses a request whose wish about restoring it does not know (decision, 2026-12-26;
  AGENTS.md rule 26).
- **RESTORE-047** — **All projects of the solution are restored**, those too that the active configuration does not build,
  because they are open like the others. A project that cannot be read, or projects that need each other, take nothing
  away from the rest (decision, 2026-12-26).
- **RESTORE-053** — **What the host names** (decision, 2026-12-26). The host names each file once and with its absolute path,
  however the project spells it. When a project is made from more than 10,000 files, the host names none of them, only the
  folder, and the packages count as not known (RESTORE-046). A folder that cannot be a path takes nothing away from the
  project or from the others.
- **RESTORE-054** — **What a running restore does not know** (decision, 2026-12-26). A restore knows the projects and
  references as they were when it began. When Rustide has added a project or changed references since then:
  - the restore that was remembered for it (RESTORE-045) starts as soon as the running one has ended, unless a build waits;
  - a build that waited restores itself, as without a restore before it, since that is not for nothing (RESTORE-020). It does so
    in the place of the remembered restore, and none follows, unless that build is cancelled. An agent's build does not take the
    place of a restore that a person has asked for (RESTORE-045): that one runs first, as the person's, and the build waits for
    it and leaves its own out when it has succeeded. A build that does not restore
    (RESTORE-031) waits for the remembered restore too, so that it has the packages;
  - whether packages came (RESTORE-012) goes by what the language services know, not by when the added project is read. If
    its packages came after they had loaded the solution, they load it once more, also when the project is read only after the
    restore. Rustide waits a quarter of a second then for others that are read, so that projects added together cost one load.
    If the packages were there already, nothing is loaded again.
- **RESTORE-055** — **A remembered restore can be seen.** While a restore is remembered (RESTORE-045), `packages.restore` has
  `isAnotherRemembered` as `true`, for a person and an agent alike; who asked for it and for which project is not said
  (decision, 2026-12-26). What only an agent has asked for runs with that agent's permissions as they are when its turn comes.

### Settings

- **RESTORE-030** — `packages.download-missing` ("Allow NuGet to download missing packages"), on by default as captured
  (OPTNUGET-001). Off, nothing is restored, neither by itself nor before a build, and the command is disabled. If
  packages are missing then, the status bar says once "Packages are missing, and restoring them is switched off in
  Tools > Options." (decision; AGENTS.md rule 57).
- **RESTORE-031** — `packages.restore-before-build` ("Automatically check for missing packages during build in Rustide"),
  on by default as captured. Off, a build does not restore (BUILD-023), but opening a solution still does. It is
  disabled while the one above is off (decision).
- **RESTORE-032** — Both decide about downloads, so only the user changes them (OPTIONS-081).

### Automation

- **RESTORE-040** — State `packages.restore`: whether one runs, what started it, how the last one ended, and the
  projects that failed with their reasons (AGENTS.md rule 61).
- **RESTORE-041** — **For an agent**, opening a solution needs the permission Open Solutions, whose text covers what
  opening runs; the restore that follows needs no other. The command `packages.restore` needs Run Programs (ADR 0006).
  Cancelling needs none, as for a build.
- **RESTORE-048** — **After an agent has written what projects are made from** (decision, 2026-12-26; MCPOPTIONS-061,
  MCPOPTIONS-066). `packages.restore`, the one call of features (RESTORE-045) and a build all need Open Solutions beside
  Run Programs for an agent then. The refusal names those of the two that are missing. An agent that has both restores and
  builds, but that is no person who goes on: what waits by RESTORE-043 goes on waiting. A person's command or build ends
  the waiting, and its restore is not done twice.
- **RESTORE-049** — **Asked right before it starts** (decision, 2026-12-26; MCPOPTIONS-041, MCPOPTIONS-066). An agent's build
  that waits for a restore (RESTORE-020) needs, when its turn comes, what it needs then: MCP and Run Programs, and Open
  Solutions if an agent has written meanwhile. If one is missing, nothing starts, and the build ends as failed with the
  text of MCPOPTIONS-043. A restore that runs already goes on when a permission is switched off. When an agent writes
  while a restore runs, that restore ends as always, but the language services load the solution again only after a person
  goes on (MCPOPTIONS-065). When it writes between the last look at the files and the start, nothing starts.
- **RESTORE-050** — **A solution that an agent has opened** (decision, 2026-12-26). The restore that follows is the agent's until
  it has started: if Open Solutions or MCP is off by then, it is not started, and the state says that none runs. A person's
  command or build restores as always. If an agent has written what the projects are made from, RESTORE-043 comes first.
- **RESTORE-051** — **A reference that an agent adds** is a project file that an agent has written. So nothing is restored by
  itself after it, and RESTORE-048 holds for whoever asks (decision, 2026-12-26).
- **RESTORE-052** — **What an agent reads of a restore** is what it reads of a build (decision, 2026-12-26; BUILDBASE-053,
  BUILDBASE-055): the state, Output, the Error List and the status bar with their text, paths and names of projects outside
  its folders included. Opening such a file, or going to it, is refused as always. Words about a project in a closed folder
  (MCPOPTIONS-054) are the exception: the Error List, the state and the status bar withhold them from agents. The state
  goes on naming the file, as the Error List does, and the status bar says only that packages could not be restored. The
  output "Packages" withholds from an agent what the output "Build" withholds, by the same means, and nothing else. A
  person reads everything.
- **RESTORE-042** — A Rustide without a window does the same, in the same order.

## Measurements

None on the product. Reported by the operator, on Linux, for a solution of 77 projects: the build after the restore took
23.3 seconds in Rustide. Target (decision): the time until the tree is complete is the same with and without a restore.

## Edge cases

- **A solution without packages at all**: its projects still need the file a restore writes, so it is restored once.
- **Two Rustides open the same solution**, or a terminal restores at the same time: NuGet itself keeps them apart.
- **A source that asks for a password**: the restore fails with NuGet's message; Rustide never asks for one here.
- **A very large solution**: one restore for all projects together, not one for each.
- **Packages deleted while the solution is open**: noticed at the next build or opening.

## Out of scope

- The window for managing packages ([nuget-window.md](nuget-window.md)).
- Projects in the old format with `packages.config`.
- Sources and their credentials.
