# Options: Text Editor > ASP.NET Web Forms

Observed in: Visual Studio 2022 (version not recorded), Windows; the options dialog is drawn light whatever the theme
Observer: agent session, 2026-12-18
Sources: operator-provided captures of the pages (not kept in the repository). No public documentation of the pages of
this group was looked up beyond that of [text-editor.md](text-editor.md).

## Summary

The group ASP.NET Web Forms in Text Editor holds how the pages of this older web technology of .NET are shown, formatted
and checked. The pages General, Scroll Bars and Tabs are those of every language ([text-editor.md](text-editor.md)).
This file is a catalog: it records what the captured pages contain and what Rustide should do with each. It decides no
behavior beyond that. Each page is built in a round of its own. How to read the tables is explained in
[environment.md](environment.md).

**Proposal:** leave out, because it exists only in the old .NET Framework, which runs on Windows alone (operator,
2026-12-18). The tables below stay as a record. Rustide has no support for the language yet, so "Rustide today" is "not
decided" for every setting.

## Requirements

### Text Editor > ASP.NET Web Forms > General

**Proposal:** leave out, as the group.

- **OPTASPNET-001** (stage: its own round) — The page has the settings of OPTEDITOR-007. The values seen:

  | Group | Label | Kind | Value seen | Choices, limits, dependence |
  |---|---|---|---|---|
  | Statement completion | Auto list members | check box | on | — |
  | Statement completion | ↳ Hide advanced members | check box | off, disabled | disabled although the one above is on: not for this language (inferred) |
  | Statement completion | Parameter information | check box | on | — |
  | Settings | Enable virtual space | check box | off | — |
  | Settings | Word wrap | check box | off | — |
  | Settings | ↳ Show visual glyphs for word wrap | check box | on, disabled | disabled while the one above is off |
  | Settings | Line numbers | check box | on | — |
  | Settings | Enable single-click URL navigation | check box | on | — |
  | Settings | Show Quick Info on hover | check box | on | — |
  | Settings | Navigation bar | check box | off, disabled | not for this language (inferred) |
  | Settings | Automatic brace completion | check box | on | — |
  | Settings | Apply Cut or Copy to blank lines when there is no selection | check box | on | — |

### Text Editor > ASP.NET Web Forms > Scroll Bars

**Proposal:** leave out, as the group.

- **OPTASPNET-002** (stage: its own round) — The page has the settings of OPTEDITOR-008, with the values of
  OPTCSHARP-002.

### Text Editor > ASP.NET Web Forms > Tabs

**Proposal:** leave out, as the group.

- **OPTASPNET-003** (stage: its own round) — The page has the settings of OPTCSHARP-003, with the same values: Smart,
  tab size 4, indent size 4, Insert spaces.

### Text Editor > ASP.NET Web Forms > Formatting

**Proposal:** leave out, as the group.

- **OPTASPNET-004** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence |
  |---|---|---|---|---|
  | Capitalization | Server tag: | list | Assembly definition | — |
  | Capitalization | Server attributes: | list | Assembly definition | — |
  | Capitalization | Client tag: | list | Lowercase | — |
  | Capitalization | Client attributes: | list | Lowercase | — |
  | Automatic formatting options | Insert attribute value quotes when typing | check box | on | — |
  | Automatic formatting options | Insert attribute value quotes when formatting | check box | on | — |
  | Automatic formatting options | Auto insert close tag | check box | on | — |
  | Tag wrapping | Wrap tags when exceeding specified length | check box | off | — |
  | Tag wrapping | ↳ Length: | number | 80, disabled | disabled while the one above is off |
  | Tag wrapping | Tag Specific Options... | button, at the right | enabled | opens a dialog that was not captured |

### Text Editor > ASP.NET Web Forms > Miscellaneous

**Proposal:** leave out, as the group.

- **OPTASPNET-005** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence |
  |---|---|---|---|---|
  | Miscellaneous HTML options | Format HTML on paste | check box | off | — |
  | Miscellaneous HTML options | Require '<' to trigger tag completion window | check box | on | — |

### Text Editor > ASP.NET Web Forms > Validation

**Proposal:** leave out, as the group.

- **OPTASPNET-006** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence |
  |---|---|---|---|---|
  | Validation | Use doctype for validation schema detection | check box | on | — |
  | Validation | Target when no doctype found: | list, label above | HTML5 | — |
  | Validation > Options | Show errors | check box | on | — |
  | Validation > Options | ↳ when client tags are not lowercase | check box | off | depends on Show errors (inferred), as do the next four |
  | Validation > Options | ↳ when tags are not well-formed | check box | off | as above |
  | Validation > Options | ↳ when attribute values are not quoted | check box | off | as above |
  | Validation > Options | ↳ when element or attribute is deprecated | check box | off | as above |
  | Validation > Options | ↳ as warnings | check box | on | as above |

## Out of scope

- What the settings do; the round of each page decides it.
- The dialog behind Tag Specific Options...
