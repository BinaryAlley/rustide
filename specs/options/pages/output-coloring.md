# Options: Output Coloring

Observed in: Visual Studio 2022 (version not recorded), Windows; the options dialog is drawn light whatever the theme
Observer: agent session, 2026-12-18
Sources: three operator-provided captures of the page and of its list of patterns (not kept in the repository); the
license and the public pages of the extension are in [../../build/output-coloring.md](../../build/output-coloring.md).

## Summary

The page holds how the lines of the Output window are colored and a few things that happen around a build. In the
product it comes from an installed extension; in Rustide it belongs to the built-in feature of
[../../build/output-coloring.md](../../build/output-coloring.md) (operator, 2026-12-18). What the settings do, their
names and which of them an agent may change is in the feature's spec; this file says what stands on the page.

**How to read the tables.** Rows are in the order of Rustide's page; its groups and labels are ours. "Value seen" is the
value in the captures; it is the operator's, and not always the product's default. "—" means that nothing is known or
nothing is to be said. Choices of a list are given only where a capture shows them or the public documentation names
them (marked "documentation"). The kinds of controls are those of OPTIONS-041; a kind marked "new" is described under
"New kinds of controls". Labels that were sentences or held a product name are in our own words. "↳" marks a setting
that is indented below the one above it. On pages captured as a grid of names and values, the kind is the one Rustide
would use for the value ("grid" in brackets says so), and an asterisk after a value means that it is bold, which such
grids use for values that differ from the default (inferred).

**Proposal:** keep, as a section of its own named "Output Coloring", in the place its name gives it in the alphabet:
after NuGet Package Manager and before Test. In the product it stands between Text Templating and Web Forms Designer,
because the extension's name begins with another letter.

## Requirements

### Output Coloring > General

**Proposal:** keep; leave out the switch that stops a request for donations.

- **OPTOUTCOLOR-001** (stage: each setting with its requirement) — The page holds these settings. The groups are ours;
  the grid had the categories Build Actions, Classifier Patterns, Colors, Find Results and Time Stamp. The last column
  names the requirement:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Requirement |
  |---|---|---|---|---|---|---|
  | Patterns | Color the lines of the output | check box | not on the page | added by us | — | OUTCOLOR-006 |
  | Patterns | Patterns | list with columns, order, and adding, changing and removing rows | the extension's own list | number, regular expression, kind, ignore case, also known lines; the controls of the selected entry below | the first one that fits a line gives its kind | OUTCOLOR-010 to OUTCOLOR-014 |
  | Patterns | Note | text | not on the page | added by us | — | OUTCOLOR-016 |
  | Patterns | Example | example | not on the page | added by us: a line of text to try | — | OUTCOLOR-011 |
  | Patterns | Use Defaults | button | not on the page | added by us, for the list | — | OUTCOLOR-012 |
  | Colors | Build Message | color | Green * | "Default" and any color | messages, which mostly begin with a row of equals signs | OUTCOLOR-071 |
  | Colors | Build Text | color | Gray * | as above | all other text of a build | OUTCOLOR-071 |
  | Colors | Error | color | Red * | as above | — | OUTCOLOR-071 |
  | Colors | Warning | color | Olive * | as above | — | OUTCOLOR-071 |
  | Colors | Information | color | DarkBlue * | as above | — | OUTCOLOR-071 |
  | Colors | Custom 1 | color | DarkOrange * | as above | for the user's own patterns | OUTCOLOR-071 |
  | Colors | Custom 2 | color | DarkSalmon * | as above | as above | OUTCOLOR-071 |
  | Colors | Custom 3 | color | Purple * | as above | as above | OUTCOLOR-071 |
  | Colors | Custom 4 | color | Brown * | as above | as above | OUTCOLOR-071 |
  | Build | Stop the build after the first failed project | check box (grid) | off * | — | stops the build at the first error of a project | OUTCOLOR-040 |
  | Build | Show a list of the projects at the end of a build | check box (grid) | off * | — | lists the projects that were built | OUTCOLOR-043 |
  | Build | Show when a build ended and how long it took | check box (grid) | off * | — | shows the time a build took when it ends | OUTCOLOR-042 |
  | Time stamps | Show time stamps | check box as a heading | off * | the settings of the group depend on it | shows the time since the start and since the line before, in the output of debugging | OUTCOLOR-050 |
  | Time stamps | On every line | check box (grid) | off * | — | the time since the start on every line, without the difference | OUTCOLOR-053 |
  | Time stamps | Show hours | check box (grid) | off * | — | — | OUTCOLOR-054 |
  | Time stamps | Use the system's time format | check box (grid) | off * | — | also for the time a build took | OUTCOLOR-054 |
  | Time stamps | Format of the time since the start: | text box | mm':'ss':'fff * | may be empty | a format for lengths of time, not for times of day | OUTCOLOR-052 |
  | Time stamps | Format of the time since the line before: | text box | mm':'ss':'fff * | may be empty | as above | OUTCOLOR-052 |
  | Time stamps | Color | color | CornflowerBlue * | "Default" and any color | — | OUTCOLOR-071 |
  | Debugging | Show the program's output when debugging starts | check box (grid) | off * | — | brings the output of debugging forward when a program starts | OUTCOLOR-060 |
  | Find results | Color find results | check box as a heading | off * | the colors below depend on it | — | OUTCOLOR-061 |
  | Find results | File name | color | Gray * | "Default" and any color | the part of an entry that names the file | OUTCOLOR-071 |
  | Find results | Found text | color | Green * | as above | the text that was searched for | OUTCOLOR-071 |

  All values on the captured page are bold, those that are the extension's defaults too, so the asterisk says nothing
  here.

  Settings whose behavior needs the debugger or find results are red until those exist (NOTDONE-004; OPTIONS-031).

## Out of scope

- What the settings do: [../../build/output-coloring.md](../../build/output-coloring.md).
- The captured switch about donations.
