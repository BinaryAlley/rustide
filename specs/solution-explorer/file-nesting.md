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
- **SENEST-004** — Nested children are ordered alphabetically under their parent, like other files.
- **SENEST-005** — Nesting settings come in named sets. The built-in sets are **Off** (no nesting at all), **Default**
  (each kind of project nests according to the rules defined for it; a project kind with no rules nests nothing) and
  **Web** (a larger set of rules for web files, applied to every project) (public documentation).
- **SENEST-006** — The toolbar's File Nesting button shows whether nesting is on and which set is active (see
  `toolbar.md`, SETOOL-005 and SETOOL-009). Its dropdown chooses the set.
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
2. With **Off** selected, does the toolbar button lose its checked look? Please capture it.
3. Does **Default** nest anything in a plain class library project? Please capture a class library with
   `settings.json` and `settings.Development.json`.
4. Is the chosen set remembered per solution, or for the whole IDE?
5. Can the user still rename, delete or drag a nested file on its own, and does it move with its parent when the parent
   is moved?
6. *Answered (2026-12-18):* yes, also when the parent itself does not match (SESEARCH-042 in [search.md](search.md)).
