# Solution Explorer file nesting

Observed in: Visual Studio 2022 (version not recorded), Windows, Dark theme as captured
Observer: agent session, 2026-12-17
Sources: operator-provided captures of the product (not kept in the repository);
https://learn.microsoft.com/en-us/visualstudio/ide/file-nesting-solution-explorer

## Summary

File nesting shows closely related files under one parent file in Solution Explorer, for example environment-specific
settings files under the main settings file. It keeps folders short without hiding anything. A user notices it as a
chevron on a file; they switch it on or off, or pick another set of rules, from the toolbar's File Nesting button.

## Requirements

- **SENEST-001** — When file nesting is on, a file whose name matches a nesting rule for another file in the same
  folder is shown as a child of that file, not as a sibling. The parent file gets a chevron (see `tree.md`,
  SETREE-026).
- **SENEST-002** — A file has at most one parent. When more than one rule would nest it, the first rule that matches
  wins (public documentation).
- **SENEST-003** — Observed with the **Default** settings: a file named `<base>.<extension>` has the files named
  `<base>.<anything>.<extension>` nested under it, where `<anything>` may itself contain dots. Seen in a web project
  (`appsettings.json` with `appsettings.development.json` and `appsettings.test.json` as children) and in a container
  orchestration project (`compose.yml` with `compose.override.yml` and `compose.local.debug.yml` as children).
  *Revised (observed 2026-12-23, question 3):* which files Default nests depends on the kind of the project:
  - a web project: JSON files as above, and `<base>.js` under `<base>.ts`; YAML files are not nested;
  - a container orchestration project: YAML files as above;
  - any other project, a class library for example: nothing.
- **SENEST-004** — Nested children are ordered alphabetically under their parent, like other files.
- **SENEST-005** — Nesting settings come in named sets. The built-in sets are **Off** (no nesting at all), **Default**
  (each kind of project nests according to the rules defined for it; a project kind with no rules nests nothing) and
  **Web** (a larger set of rules for web files, applied to every project) (public documentation).
  *Revised (observed 2026-12-23, questions 1 and 2):* the sets are Default and Web. Off is not one of them but the state of
  the button (SETOOL-009): with nesting off every file is a row of its own, in alphabetical order, and the set stays chosen
  for when it is switched on again. Web nests in every project what Default nests in a web project, so also
  `settings.Development.json` under `settings.json` in a class library, and no YAML files (observed); what else it nests
  waits until its rules are read from public documentation. Switching nesting or choosing a set keeps the selected file
  selected and the open folders open (decision). When the selected file had a row and now nests under a file that is
  collapsed, that file is expanded, so that the selection stays on a row (decision).
- **SENEST-009** — **What the project itself says** about a file's parent (`DependentUpon`) counts with every set and in every
  project. With nesting off it does not nest either (decision: off means that every file has a row of its own).
- **SENEST-010** — **For each solution.** Whether nesting is on and which set is chosen belong to the solution: another
  solution opened next has nesting on with Default (observed 2026-12-23, question 4). Until the state of a solution is
  kept on disk (SOLSTATE), the choice is remembered for as long as Rustide runs (decision).
- **SENEST-006** — The toolbar's File Nesting button shows whether nesting is on and which set is active (see
  `toolbar.md`, SETOOL-005 and SETOOL-009). Its dropdown chooses the set.
  *Revised (observed 2026-12-23, question 1):* the dropdown has, with a separator between each two: "Active Settings:
  Default" with the button's icon, naming the chosen set; "Standard Settings", a submenu with "Default" and "Web", a check
  mark before the chosen one; and "Add Custom Settings..." with a green plus, which is not implemented yet and marked so
  (AGENTS.md rule 30). While nesting is off, "Default" and "Web" are disabled. The first entry only informs: choosing it
  does nothing, and it is no command (decision).
- **SENEST-007** — The rules support these kinds of match (public documentation; described in our own words):
  - same base name, one listed extension under another listed extension (`file.js` under `file.ts`);
  - a listed suffix of the base name, under the file without the suffix (`file-doc.js` under `file.js`);
  - a whole extra extension appended at the end (`file.html.css` under `file.html`);
  - an extra name segment before the extension (`library.min.js` under `library.js`), optionally limited to listed
    extensions;
  - every file with the same base name, any extension, under one listed file (`Template.cs` under `Template.tt`);
  - one exact file name under another exact file name (`file.npmrc` under `package.json`).
- **SENEST-008** — Rule sets can also come from a settings file placed in the solution's folder or a project's folder.
  They are merged with the active set, with the IDE's set applied first, then the solution's, then the project's. A
  settings file can say it is the root, which stops merging with the levels above it, and can remove a kind of rule
  inherited from above (public documentation). Rustide's settings file format is our own and needs its own decision
  record.

## Icons

None specific to nesting; the parent and children keep their own file icons.

## Measurements

| Item | Value | How measured |
|---|---|---|
| Indentation of nested files | one indentation step (18 px) deeper than the parent | text start of parent and child rows |

## Edge cases

- A nested file whose parent is deleted or renamed: not observed.
- Two candidate parents for one file: the first matching rule wins (SENEST-002).

## Out of scope

- The dialog for creating custom nesting settings, and custom settings in general, are not observed. Whether they are
  in milestone 1 is an operator decision.

## Open questions

1. Please capture the File Nesting dropdown open, to record its exact entries and check marks.
   **Observed 2026-12-23:** "Active Settings: Default"; "Standard Settings" ▸ with "Default" and "Web", a check mark before
   the chosen one; "Add Custom Settings..."; with separators between them. Off is not in the list (`toolbar.md`, question
   7). *Differs from SENEST-005 and SENEST-006* (2026-12-23-23-38-18.png, 2026-12-23-23-38-40.png,
   2026-12-23-23-40-27.png).
2. With **Off** selected, does the toolbar button lose its checked look? Please capture it.
   **Observed 2026-12-23:** yes. A click on the button switches nesting off, and the button then has neither fill nor
   border; its tooltip only says that nesting is off and names no set. The nested files become rows of their own at once, in
   alphabetical order. While it is off no other set can be chosen; a second click switches it on again with the set it had
   (2026-12-23-23-39-10.png, 2026-12-23-23-39-12.png, 2026-12-23-23-39-43.png).
3. Does **Default** nest anything in a plain class library project? Please capture a class library with
   `settings.json` and `settings.Development.json`.
   **Observed 2026-12-23:** no. In a class library `settings.Development.json` and `settings.json` stay side by side with
   Default, and are nested with Web (2026-12-23-23-27-27.png, 2026-12-23-23-40-24.png). In a web project Default nests
   `appsettings.Development.json` under `appsettings.json` and `site.js` under `site.ts`, but not `lamps.local.yml` under
   `lamps.yml`; Web does not nest those either (2026-12-23-23-32-22.png, 2026-12-23-23-40-24.png). *Differs from
   SENEST-003,* which has the YAML files nested by Default: that was seen in a container orchestration project, which has
   rules of its own.
4. Is the chosen set remembered per solution, or for the whole IDE?
   **Observed 2026-12-23:** per solution. With Web chosen in one solution, another solution opened next had Default; the
   first one still had Web when it was opened again (2026-12-23-23-54-42.png, 2026-12-23-23-55-41.png).
5. Can the user still rename, delete or drag a nested file on its own, and does it move with its parent when the parent
   is moved?
   **Observed 2026-12-23:** a nested file has the same menu as any other file, with Cut, Copy, Delete and Rename enabled;
   F2 opens the edit box on its row with the name without the extension selected. (Neither was carried out.) Dragging it
   alone to another folder moves only that file; there it is an ordinary row, because its parent is not in that folder.
   Dragging the parent to another folder moves the nested file with it, and it is nested there again. Neither drag asked a
   question (2026-12-23-23-53-00.png, 2026-12-23-23-53-02.png, 2026-12-23-23-53-08.png, 2026-12-23-23-53-23.png).
6. *Answered (2026-12-18):* yes, also when the parent itself does not match (SESEARCH-042 in [search.md](search.md)).
