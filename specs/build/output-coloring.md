# Output Coloring

Observed in: Visual Studio 2022 (version not recorded), Windows, with an open-source extension that adds this feature;
only its options page was captured
Observer: agent session, 2026-12-18
Sources: one operator-provided capture of the options page (not kept in the repository). The extension is
VSColorOutput64, https://github.com/mike-ward/VSColorOutput64, under the MIT license, which AGENTS.md rule 31 allows;
its readme file, its list of changes and its source were read on 2026-12-18 for behavior only, and nothing was copied.
Its public pages: https://marketplace.visualstudio.com/items?itemName=MikeWard-AnnArbor.VSColorOutput64 and
https://mike-ward.net/vscoloroutput

## Summary

The text of the Output window is easier to read when errors, warnings and headings have colors of their own. A user
looks at a long build and sees at once where it went wrong, and marks lines of the own program with own patterns. This
feature also adds what the same people want from a build: stopping when the first project fails, a list of the projects
at the end, and time stamps. The operator made it a built-in feature (2026-12-18). It adds to
[output-window.md](output-window.md) and [building.md](building.md), and replaces the single color of OUTPUT-003.

Requirements are marked as in [shared-behavior.md](shared-behavior.md): **capture**, **public documentation** (here the
extension's public pages and its source), **operator**, **inferred** or **decision**. Examples use the solution `Shop`.

## Stages

Each stage is useful alone, after the ones before it. "Build n" is a stage of shared-behavior.md.

| Stage | Name | What the user can do after it | Needs |
|---|---|---|---|
| 1 | Known lines | see errors, warnings and headings of a build in color | Build 1 |
| 2 | Own patterns | color every other line with patterns, and choose the colors | the options window's list and colors (OPTIONS-044, OPTIONS-046) |
| 3 | More from a build | stop after the first failed project, see a list of projects and the end time, see time stamps | Build 1 |
| D | Debugging | color and time what a running program says, and bring its output forward | the debugger |
| F | Find results | see file names and found text in color | a window with find results |

## Requirements

### Kinds of lines

- **OUTCOLOR-001** (stage 1) — **Every line has one kind**, and the kind gives the whole line its color (public
  documentation). The kinds are Build Message, Build Text, Error, Warning, Information and Custom 1 to Custom 4
  (capture). The names say what they are meant for; a pattern may use any of them for anything (public documentation).
- **OUTCOLOR-002** (stage 1; 1 from stage 2 on) — **The kind is found in this order**, and the first answer counts (that
  patterns can come before the data: operator, 2026-12-19; the rest public documentation):
  1. for a line with a kind from its data: the patterns marked "Also known lines" (OUTCOLOR-016), from top to bottom;
  2. what the line's data says (OUTCOLOR-003);
  3. for a line without one: all patterns, from top to bottom (OUTCOLOR-010);
  4. Build Text.
- **OUTCOLOR-003** (stage 1) — **Known from data, not from the text** (decision; BUILDBASE, what the host has to
  deliver, item 6):

  | Line | Kind |
  |---|---|
  | all lines of an error, of a warning, of a message | Error, Warning, Information |
  | Rustide's own lines when a build or a project starts, is skipped or is up to date (BUILD-045) | Build Message |
  | the last line of a build that succeeded | Build Message |
  | the last line of a build that failed | Error |
  | the last line of a build that was cancelled, and lines that say text is missing (OUTPUT-042, OUTPUT-044) | Warning |
  | everything else | no kind from data |

  So a file called `ErrorList.cs` in the text of a compiler is never mistaken for an error, and an error in another
  language than English is still one.
- **OUTCOLOR-004** (stage 1) — **All outputs** are colored this way: the build's, those of other features and later the
  running program's (public documentation for build and debugging; the others are a decision). An output can bring data
  of its own kind for its lines. Copying, saving and searching work on the plain text (decision).
- **OUTCOLOR-005** (stage 1) — **What stays on top**: the fill of selected text (OUTPUT-030), the box of the message
  opened last (OUTPUT-053) and the marks of the find bar are drawn as before, with the line's color on them (decision).
  Selected text on the line with the box shows the fill of selected text (decision, 2026-12-19).
- **OUTCOLOR-006** (stage 1) — **Off.** `output.color-lines` switches all colors off; then all text has the one color of
  OUTPUT-003 (decision; the page has no such option, because the extension itself can be removed).
- **OUTCOLOR-007** (stage 1) — A change of any setting of this spec recolors the text that is there already, at once and
  without a new build (public documentation for the time stamps; the rest a decision).

### The user's patterns

- **OUTCOLOR-010** (stage 2) — **A list of patterns.** Each entry has a regular expression, the kind it gives, and
  whether capital and small letters count as the same (public documentation). A pattern fits when it is found anywhere
  in the line. The first one that fits counts and no further one is tried, so the order matters (public documentation).
- **OUTCOLOR-011** (stage 2) — **On the page**, the list has the columns "Pattern", "Kind", "Ignore case" and "Also known lines"
  (OUTCOLOR-016), and buttons to add, remove and move entries up and down (OPTIONS-046). Below it stands an example: a box for a line of
  text, which is shown in the color it would get, with the number of the pattern that gave it (decision).
- **OUTCOLOR-012** (stage 2) — **What comes with Rustide.** These are our own (AGENTS.md rule 15). They serve for lines
  without data, such as those of a running program or of a script that a build starts. They can be changed and removed,
  and "Use Defaults" (OPTIONS-047) brings them back. (`\|` in this table stands for a plain `|`.)

  | # | Pattern | Ignore case | Kind | For example |
  |---|---|---|---|---|
  | 1 | `\b[1-9][0-9]* (errors?\|failed)\b` | yes | Error | `3 failed` |
  | 2 | `\b[1-9][0-9]* warnings?\b` | yes | Warning | `2 Warning(s)` |
  | 3 | `\b0 (errors?\|warnings?\|failed)\b` | yes | Build Message | `0 Error(s)` |
  | 4 | `={5,}\|-{5,}` | no | Build Message | `===== Tests =====` |
  | 5 | `^\s+at \S` | no | Error | a line of a stack trace |
  | 6 | `\b(error\|fail\|failed\|failure\|fatal\|critical\|crit)\b\|exception\b` | yes | Error | `fail: Shop.Web` |
  | 7 | `\bwarn(ing)?\b` | yes | Warning | `warn: Shop.Web` |
  | 8 | `\binfo(rmation)?\b` | yes | Information | `info: Started` |

  The product's list was not captured open, so this one is ours (decision, operator asked, open question 2).
- **OUTCOLOR-013** (stage 2) — **A pattern that cannot be used** is refused while it is typed, as wrong input of the
  page (OPTIONS-054): the message names the place in the pattern and what is wrong. That covers a pattern with a
  mistake, an empty one, one longer than 1,000 characters, more than 100 patterns, one that would need too much memory,
  and the two things of OUTCOLOR-031 (decision).
- **OUTCOLOR-014** (stage 2) — **Wrong patterns in the settings file**, which people may edit (ADR 0004), are left out
  and the others still apply in their order. The entry on the page has the warning border, the state says which entries
  are left out and why, and the log has one line for each. Rustide never removes such an entry by itself (decision).
- **OUTCOLOR-015** (stage 2) — Patterns only choose a color. They never open, run, hide or change anything, add nothing
  to the Error List, and F8 does not stop at their lines (OUTPUT-054; decision).

- **OUTCOLOR-016** (stage 2) — **Patterns for known lines.** Each entry has a check box in the column "Also known lines".
  It is on for an entry that the user adds and off for those that come with Rustide, so that only the user's own
  patterns recolor a line that is known to be an error or a warning (that they may: operator, 2026-12-19; the check box: decision, 2026-12-19). Under
  the list stands a note: "Your own patterns can also recolor lines that are known to be errors or warnings. Such a line
  is then easy to miss here; the Error List still shows it." Only the color changes: the Error List, F8 and what agents
  read about the line's data stay as they are (OUTCOLOR-015).

### Speed and protection

- **OUTCOLOR-030** (stage 1) — **Coloring never holds up anything.** The UI thread runs no pattern. Typing, scrolling,
  following the end and taking over new lines keep the targets of BUILDBASE-031 with 100 patterns, 100,000 lines per
  second and 1,000,000 lines of text (AGENTS.md rules 24 and 46; decision).
- **OUTCOLOR-031** (stage 2) — **No pattern can be slow.** The time to try a pattern grows only with the length of the
  line, whatever the pattern says. Patterns that cannot be tried that way are refused: those that look ahead or behind,
  and those that refer back to what they found before (decision, operator asked, open question 3; the extension instead
  gives up on a slow pattern after a quarter of a second and then shows the line without a color).
- **OUTCOLOR-032** (stage 2) — **Only what is seen is tried.** Patterns run for the visible lines and a few screens
  around them, not for the whole text. A new pattern takes effect as fast with a million lines as with a hundred. Kinds
  found are kept only for lines near the view; what is kept for all lines together is at most 16 bytes for each, time
  stamps included (decision).
- **OUTCOLOR-033** (stage 2) — **Until a line's kind is known** it is drawn in the color of Build Text. It gets its
  color within 100 ms, without the text moving (decision). A result that arrives for a line that has been removed
  meanwhile, or for an older list of patterns, is dropped (AGENTS.md rule 25).
- **OUTCOLOR-034** (stage 2) — **Very long lines** (OUTPUT-043): only their first 10,000 characters are tried
  (decision).

### When a build starts, fails and ends

- **OUTCOLOR-040** (stage 3) — **Stop after the first failed project** (capture: off; public documentation). With
  `build.stop-after-first-failed-project` on, the build is stopped as by `build.cancel` (BUILD-041) as soon as one
  project has ended as failed. All errors of that project are there; projects that were being built at the same moment
  end too, and those not started count as skipped (decision).
- **OUTCOLOR-041** (stage 3) — A build stopped this way ends as **failed**, not as cancelled, so the Error List comes
  forward (BUILD-051). Before the last line of BUILD-045 comes one that says why it ended, for example `=== Build
  stopped because Shop.Core failed ===` (decision). The setting replaces BUILD-017 while it is on. It holds for Build,
  Rebuild and Batch Build, and not for Clean (decision).
- **OUTCOLOR-042** (stage 3) — **End time** (capture: off; public documentation). With `build.show-end-time` on, a line
  after the last one says when the build ended and how long it took, in the format of OUTCOLOR-052: `Ended at 14:03:39,
  after 00:12:400`. BUILD-045 already gives the start and the seconds, so this is for those who want the exact time
  (decision, operator asked, open question 4).
- **OUTCOLOR-043** (stage 3) — **List of projects** (capture: off; public documentation). With `build.show-report` on,
  the lines before the last one of a build list its projects in the order of their numbers, with result, name,
  configuration and platform, and time, as Build Messages, failed ones as Errors (decision for the order, the time and
  the colors):

  ```text
  Projects in this build (Debug, Any CPU):
  1> succeeded   Shop.Core   Debug, Any CPU   4.2 s
  2> failed      Shop.Web    Debug, Any CPU   8.1 s
  3> up to date  Shop.Tests  Debug, Any CPU
  ```

  Projects that take no part are not listed. A build of nothing but projects up to date has the list too.
- **OUTCOLOR-044** (stage 3) — These lines belong to the output like those of BUILD-045: they can be found, copied and
  saved, and they also stand at the end of "Build Order" (OUTPUT-012; decision).

### Time stamps

- **OUTCOLOR-050** (stage 3) — **A column for the time** (capture: off; public documentation). With `output.time-stamps`
  on, a column at the left of the text shows for each line when it arrived, counted from the start, and how much later
  that is than the line before: `00:01:254 00:00:031`. The column is as wide as its format needs, does not scroll
  sideways, and is neither selected nor copied (public documentation for the column; the rest a decision).
- **OUTCOLOR-051** (stage 3) — **In which outputs**: those that say when they started. The build's does, and later that
  of a program being debugged (decision, operator asked, open question 5; the extension has them only for
  debugging, public documentation). In other outputs the column is missing.
- **OUTCOLOR-052** (stage 3) — **Formats.** `output.time-stamp-elapsed-format` and `output.time-stamp-difference-format`
  say how the two times look: `h`, `m` and `s` for hours, minutes and seconds, doubled for two digits, `f` to `fff` for
  parts of a second; text in single quotes and all other characters stand for themselves. An empty format leaves that
  time out (public documentation for the two formats and for the empty one). The value seen, `mm':'ss':'fff`, can be
  entered as it is. The largest unit of a format counts on: 75 minutes are `75`, not `15` (decision). A wrong format is
  refused as in OUTCOLOR-013.
- **OUTCOLOR-053** (stage 3) — **Lines that came at the same moment** show the time once, at the first of them. With
  `output.time-stamps-on-every-line` on, every line shows the time since the start, and the difference is left out
  (capture: off; public documentation). A wrapped line shows it on its first row (decision).
- **OUTCOLOR-054** (stage 3) — `output.time-stamps-show-hours` puts the hours in front when the format has none. With
  `output.time-stamps-use-system-format` on, a ":" or "." between the numbers becomes the separator the operating system
  uses (capture: both off; public documentation; how they act on a format is a decision).
- **OUTCOLOR-055** (stage 3) — Time stamps can be switched on after the fact: the times of all lines are kept in any
  case. The time is when the line reached Rustide from the build (decision).

### Debugging and find results

- **OUTCOLOR-060** (stage D) — With `debug.show-output-when-debugging-starts` on, starting to debug shows the Output
  window with the running program's output (capture: off; public documentation). It does not take the keyboard focus
  (BUILDBASE-004), and an auto-hidden window stays hidden (BUILD-050; decision).
- **OUTCOLOR-061** (stage F) — With `find.color-results` on, a list of find results shows the file name and place of
  each entry and the found text in two colors of their own (capture: off; public documentation). Both are known from
  data (decision).

### Colors

- **OUTCOLOR-070** (stage 1) — **Theme tokens** (AGENTS.md rule 23). Each kind, the time stamps, and the file name and
  found text of find results have a token, with a value in every theme (decision). The values for Dark are THEMEDARK-220
  to THEMEDARK-222. Text of every kind has a contrast of at least 4.5 to 1 to the text area in every theme of Rustide
  (decision).
- **OUTCOLOR-071** (stage 2) — **The user's own colors.** The page has a color for each (capture). "Default" follows the
  theme; a chosen color holds in every theme (decision). It is the same value that Environment > Fonts and Colors
  changes, once that page exists: one place to keep it (AGENTS.md rule 58; OPTENV-007).
- **OUTCOLOR-072** (stage 2) — Seven of the colors seen have less contrast on the Dark theme's text area than
  OUTCOLOR-070 asks for, and DarkBlue can hardly be seen there at all. The defaults therefore keep the hues and change
  the lightness (decision, operator asked, open question 6).

### Settings

- **OUTCOLOR-080** (each setting comes with the stage of its requirement) — The page is
  [../options/pages/output-coloring.md](../options/pages/output-coloring.md). Seen values are the defaults (operator,
  2026-12-18). "Agent: yes" means that an agent may change the setting (OPTIONS-081); none of these switches off a
  question, a limit or a protection:

  | Setting | Default | Seen | Agent | Requirement |
  |---|---|---|---|---|
  | `output.color-lines` | on | not on the page | yes | OUTCOLOR-006 |
  | `output.color-patterns` | the list of OUTCOLOR-012 | a list, not opened | yes | OUTCOLOR-010 |
  | `output.color-build-message` | theme | Green | yes | OUTCOLOR-071 |
  | `output.color-build-text` | theme | Gray | yes | OUTCOLOR-071 |
  | `output.color-error` | theme | Red | yes | OUTCOLOR-071 |
  | `output.color-warning` | theme | Olive | yes | OUTCOLOR-071 |
  | `output.color-information` | theme | DarkBlue | yes | OUTCOLOR-071 |
  | `output.color-custom-1` | theme | DarkOrange | yes | OUTCOLOR-071 |
  | `output.color-custom-2` | theme | DarkSalmon | yes | OUTCOLOR-071 |
  | `output.color-custom-3` | theme | Purple | yes | OUTCOLOR-071 |
  | `output.color-custom-4` | theme | Brown | yes | OUTCOLOR-071 |
  | `output.color-time-stamp` | theme | CornflowerBlue | yes | OUTCOLOR-071 |
  | `output.time-stamps` | off | off | yes | OUTCOLOR-050 |
  | `output.time-stamps-on-every-line` | off | off | yes | OUTCOLOR-053 |
  | `output.time-stamps-show-hours` | off | off | yes | OUTCOLOR-054 |
  | `output.time-stamps-use-system-format` | off | off | yes | OUTCOLOR-054 |
  | `output.time-stamp-elapsed-format` | `mm:ss:fff` | `mm':'ss':'fff`, the same | yes | OUTCOLOR-052 |
  | `output.time-stamp-difference-format` | `mm:ss:fff` | `mm':'ss':'fff`, the same | yes | OUTCOLOR-052 |
  | `build.stop-after-first-failed-project` | off | off | yes | OUTCOLOR-040 |
  | `build.show-end-time` | off | off | yes | OUTCOLOR-042 |
  | `build.show-report` | off | off | yes | OUTCOLOR-043 |
  | `debug.show-output-when-debugging-starts` | off | off | yes | OUTCOLOR-060 |
  | `find.color-results` | off | off | yes | OUTCOLOR-061 |
  | `find.color-file-name` | theme | Gray | yes | OUTCOLOR-071 |
  | `find.color-found-text` | theme | Green | yes | OUTCOLOR-071 |

  A setting belongs to the feature it changes, hence four first parts of the names (ADR 0004).

### Automation

- **OUTCOLOR-090** (stage 1) — **State**: each line of `output.text` (OUTPUT-060) also has its kind and whether it comes
  from data, from a pattern, with the number of that pattern, or from neither; from stage 3 also its time since the
  start, whether or not the column is shown. For lines that nobody has looked at yet, the kind is found when they are
  read, in the background (AGENTS.md rules 61 and 63; decision).
- **OUTCOLOR-091** (stage 3) — `build.status` (BUILD-070) says whether a build was stopped after a failure, and which
  project it was.
- **OUTCOLOR-092** (stage 1) — **Permissions for agents.** The feature has no commands. Its settings are changed with
  `options.change-setting` and need no permission; it runs nothing (ADR 0006). Building keeps its own permission
  (BUILDBASE-055).

## Measurements

Only names of colors and values were seen, no colored text. The values for the Dark theme are in
[../theme/dark.md](../theme/dark.md), THEMEDARK-220 to THEMEDARK-222. The contrast is that to the text area of
THEMEDARK-210, calculated with the usual formula for web pages (WCAG 2).

| Kind | Seen | Contrast of that | Contrast in Dark | In Dark |
|---|---|---|---|---|
| Build Message | Green, #008000 | 3.0 | 9.4 | lighter |
| Build Text | Gray, #808080 | 3.9 | 5.4 | lighter |
| Error | Red, #FF0000 | 3.8 | 5.7 | lighter |
| Warning | Olive, #808000 | 3.7 | 11.7 | lighter, the gold of warnings elsewhere |
| Information | DarkBlue, #00008B | 1.0 | 6.8 | lighter |
| Custom 1 | DarkOrange, #FF8C00 | 6.6 | 6.6 | as seen |
| Custom 2 | DarkSalmon, #E9967A | 6.6 | 6.6 | as seen |
| Custom 3 | Purple, #800080 | 1.6 | 5.4 | lighter |
| Custom 4 | Brown, #A52A2A | 2.2 | 4.6 | lighter |
| Time stamps | CornflowerBlue, #6495ED | 5.2 | 5.2 | as seen |
| File name in find results | Gray, #808080 | 3.9 | 5.4 | as Build Text |
| Found text in find results | Green, #008000 | 3.0 | 9.4 | as Build Message |

## Edge cases

- **An error whose text a pattern would color**: it stays an error (OUTCOLOR-002).
- **An empty line**: no pattern is tried, whatever the list says.
- **A pattern that fits everything**, such as `.*`: allowed; patterns after it never have a turn.
- **An empty list of patterns**: lines without data are Build Text.
- **The time of the computer is changed during a build**: the times since the start go on evenly.
- **Two projects fail at the same moment**: the last line names the one whose end arrived first.
- **The output is cleared during a build**: kinds and times go with the lines, and the start stays the build's.

## Out of scope

- Coloring only a part of a line, bold or italic text, or fills, except for find results.
- Colors that a tool itself asks for with terminal sequences; they are removed (OUTPUT-045).
- Patterns in a file beside the solution, which the extension can read (decision, operator asked, open question 7).
- A pattern that hides lines. Newer versions of the extension have it (public documentation), but the operator's page
  does not. Hidden lines would also have to be missing for agents, or the two would see different texts.
- A list of errors found by patterns in the text of other tools, such as C compilers.
- The captured switch that stops the extension's request for donations.

## Open questions

Defaults in this spec hold until the operator answers.

The operator answered on 2026-12-19; only question 2 is still open, for the capture.

1. Should a pattern be able to recolor a line that is known to be an error or a warning? *Answered:* yes, with a note on
   the options page (OUTCOLOR-002, OUTCOLOR-016).
2. Did you change the list of patterns? If so, please capture it open. *Answered:* yes, with patterns of the operator's
   own; the capture is still to come. Until then the list of OUTCOLOR-012. The operator's own patterns are theirs and
   come as their setting, not as Rustide's defaults, unless they say so.
3. Do you use patterns that look ahead or behind, or refer back? They would be refused, which is what makes it
   impossible for a pattern to be slow. *Answered:* refused (OUTCOLOR-031).
4. The last line of a build already gives the seconds. Should the extra line with the end time stay? Default: yes, off
   at first (OUTCOLOR-042). *Answered:* yes.
5. Should time stamps also be shown for builds? Default: yes, when they are switched on (OUTCOLOR-051). *Answered:* yes.
6. Are the lighter colors for the Dark theme good, instead of the exact ones you have? Default: yes; each can be changed
   (OUTCOLOR-072). *Answered:* yes.
7. Should a solution be able to bring its own patterns and colors in a file? *Answered:* no.
