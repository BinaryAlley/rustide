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
- **RECENTSLN-004** — A click opens the solution as File > Open does; open documents stay open, with what is not saved in them. When its file is gone, a
  dialog says so and offers to take it off the list; the open solution stays (decision).
- **RECENTSLN-005** — The list is kept for the user between runs, beside the settings, and is written in the background and as a whole. When several
  Rustide windows run, none loses what another added. A list that cannot be read counts as empty and never stops the start
  (decision).
- **RECENTSLN-006** — While the list is empty the submenu has one disabled row "(None)" (decision).
- **RECENTSLN-007** — The command `file.open-recent-solution` with `place` (1 is the top) opens one. It needs the same permission for agents as opening a
  solution does (ADR 0006). The list is in the state `shell.recentSolutions` (AGENTS.md rule 61).

## Out of scope

- Recent Files, and pinning entries.
