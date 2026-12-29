# MCP section of the options window

Observed in: not observed; the product has nothing like it. This is Rustide's own feature
Observer: agent session, 2026-12-18; written from the operator's decisions of that day
Sources: AGENTS.md rules 61 to 63, ADR 0002, ADR 0004 and ADR 0006; for the window and its controls,
[options-window.md](options-window.md)

## Summary

AI agents can work in Rustide through MCP, the Model Context Protocol. What they do is visible and mostly harmless:
they read what Rustide shows and edit documents, which can be undone. Some actions are not harmless, because they lose
work, reach other people or run programs. MCP is off until the user
switches it on, and while it is on an icon in the status bar says so. The MCP section, the first in the options window,
is where the user does that, sees which agents are connected and turns on, by hand, the dangerous actions they may
take. All of those are off until then. This
spec covers the section's two pages, General and Dangerous Actions, all their texts, and why no agent can change them.

Each requirement names its **stage** (the stages of options-window.md) and its source: **operator** (2026-12-18), **ADR
0006**, or **decision** (a choice of this project).

## Requirements

### The section

- **MCPOPTIONS-001** (stage 1) — The section is called **MCP** and stands first in the tree, before Environment
  (operator). Its pages are **General** and **Dangerous Actions**, in this order (decision).
- **MCPOPTIONS-002** (stage 1) — Both pages use only the controls of OPTIONS-041 and the theme's colors (operator).
- **MCPOPTIONS-003** (stage 1) — Everything here follows OK and Cancel like the rest of the window (OPTIONS-050 to
  OPTIONS-052): a box that was just ticked allows nothing yet. What is in force changes only when the user chooses OK
  (decision).

### General

- **MCPOPTIONS-010** (stage 1) — **The page**, from top to bottom (decision):

  | Part | Text |
  |---|---|
  | Introduction | "AI agents can work in Rustide through MCP, the Model Context Protocol. They can read what Rustide shows and edit your documents." |
  | Group | "MCP" |
  | Check box | "Let AI agents work in Rustide (MCP)" |
  | its description | "While this is off, Rustide accepts no AI agent at all. Once it is on, programs on this computer that run under your account can connect, and an icon in the status bar shows it. Dangerous actions stay off until you allow them on the next page. Switching this off disconnects all agents and switches all dangerous actions off again." |
  | Text | MCPOPTIONS-013 |
  | Group | "Files" |
  | Text | "Agents may open files in the folder of the open solution, and in the folders that were named when the agent was set up." |

- **MCPOPTIONS-011** (stage 1) — **The main switch.** The check box is the setting `mcp.enabled`, and it is **off at
  first** (operator). While it is off there is no MCP at all: Rustide opens no port, creates no token, publishes nothing
  about where it could be reached, and answers no agent. This holds for a Rustide with a window and for `rustide-cli
  mcp`, attached or headless, which ends at once with "MCP is switched off. Only the user can switch it on, in Tools >
  Options > MCP." (decision for the command-line program, so that no second door stays open). What counts is whether MCP is
  on when a request is about to be answered: one that arrives while it is off, or before the settings have been read, runs
  no command and gives no state, also when its connection is still open (decision, 2026-12-25).
- **MCPOPTIONS-012** (stage 1) — **Switching it on** accepts agents as soon as the user chooses OK, without a restart.
  All dangerous actions are off at that moment (operator). **Switching it off** closes all connections and the port and
  removes what was published, in every running Rustide (ADR 0004, point 7). A command an agent has started by then goes
  on to its end, as MCPOPTIONS-041 says; its answer is no longer delivered (decision). Each time MCP is switched on, a new
  token is made, so that nobody comes back in with an old one. A Rustide that stops accepting agents removes only what it
  published itself, never what another running Rustide did (decision, 2026-12-19).
- **MCPOPTIONS-015** (stage 1) — **Off means all off.** Unticking the main switch also unticks every permission of the
  page Dangerous Actions, and OK writes them all as off, so that each time MCP is switched on it starts without any
  dangerous action (operator for the state after switching on; decision that this holds every time). While the main
  switch is not ticked, the permissions and both buttons are disabled, and the page says above them "Switch on MCP first,
  on the page General." A permission that is on in the settings file while `mcp.enabled` is not is not in force.
- **MCPOPTIONS-016** (stage 1) — **The icon in the status bar** (operator). While MCP is on, every Rustide window shows
  it at the right end of the status bar, left of the notifications bell (decision for the place), also when no agent is
  connected. It cannot be hidden and no other item pushes it out. While MCP is off it is not there. It appears and goes
  the moment MCP really starts or stops accepting agents, not with the check box: if the port cannot be opened, it does
  not show, and the message bar and the page say why (AGENTS.md rule 30): "MCP is switched on, but no AI agent can
  connect, because Rustide could not open a port for it:" and the reason the operating system gives.
- **MCPOPTIONS-017** (stage 1) — **What it shows** (decision): the glyph alone while all dangerous actions are off, and
  with a dot in the warning color while at least one is on (THEMEDARK-247). Its tooltip has a line for each of these:
  "MCP is on: AI agents can work in Rustide.", the line of MCPOPTIONS-013, and "Dangerous actions are off." or
  "Dangerous actions allowed: Commit, Push." A click opens the options window at the page General of this section
  (command `mcp.show-options`). Agents read the same as state in `shell.status-bar`.
- **MCPOPTIONS-013** (stage 1) — **Connected now** is a line that follows the truth while the page is open: "No agent is
  connected.", "1 agent is connected." or "3 agents are connected." From stage 2 on, a list below it shows for each the
  name it gave itself, since when it is connected, and the folders it was given besides the solution's. The heading of
  the names is "Name (as the agent calls itself)", because Rustide cannot check it (decision).
- **MCPOPTIONS-014** (stage 1) — **Folders are shown, not chosen.** They come from the solution and from the command
  line that starts the agent's connection (AGENTS.md rule 63). This page has no way to add more (decision, open question
  2).

### Dangerous Actions

- **MCPOPTIONS-020** (stage 1) — **The page**, from top to bottom: the introduction, the buttons, the groups of
  MCPOPTIONS-022, the notes of MCPOPTIONS-035 and the link of MCPOPTIONS-036. The introduction reads (decision): "These
  actions can lose your work, reach other people or run programs. AI agents can take them only if you allow it here;
  what you do yourself is not affected."
- **MCPOPTIONS-021** (stage 1) — **The buttons** stand next to each other: "Enable All" (operator) and "Disable All"
  (decision).
- **MCPOPTIONS-022** (stage 1) — **The permissions** are those of ADR 0006, each a check box with its name as the label
  and its description below it, and all are off at first (operator). The groups, their order and the texts are a
  decision:

  | Group | Permission | Description | Setting |
  |---|---|---|---|
  | Your Files | Discard Unsaved Work | "Agents may throw away work that is not saved or not committed: close documents without saving them, undo changes to files, delete stashes, and clear text such as the build output. Nothing brings it back." | `mcp.allow-discard-unsaved-work` |
  | Your Files | Delete Files | "Agents may delete files and folders, replace a file with another one, remove projects and build configurations, and throw away snapshots of the memory of programs. Rustide cannot bring them back." | `mcp.allow-delete-files-and-snapshots` |
  | Your Files | Rename and Move Files | "Agents may rename and move files, folders and projects, and take files out of a project. Nothing is deleted, but Rustide cannot undo it, and code that uses the old names may stop working." | `mcp.allow-rename-and-move-files` |
  | Your Files | Change Closed Files | "Agents may replace text in files that are not open, many at once, without showing them to you. Rustide can take this back only until it is closed." | `mcp.allow-change-closed-files` |
  | Git | Commit | "Agents may make, change and remove commits in your name. This includes merging, rebasing, resetting, pulling from a server, and deleting branches and tags on this computer. A removed commit is hard to get back." | `mcp.allow-commit` |
  | Git | Push | "Agents may send commits, branches and tags to a server, and replace or delete what is there. Other people can see it at once, and you may not be able to take it back." | `mcp.allow-push` |
  | Programs | Open Solutions | "Agents may open and close solutions, projects and folders, also ones you have never seen. A solution decides what runs on this computer when it is opened, built or started. Switch this on only if you trust the folders your agents may use." | `mcp.allow-open-solutions` |
  | Programs | Run Programs | "Agents may build, run, test and debug, install packages, open a terminal and open web addresses. They may also attach to your running programs, take snapshots of their memory and make them collect garbage, which stops them for a while, and end them. A program can do everything you can do on this computer, even what the other switches on this page forbid. Switch this on only if you trust the agent and the solution." | `mcp.allow-run-and-profile-programs` |
  | Programs | Read Program Output | "Agents may read what a program writes while it is debugged, which programs run on this computer, and which types and objects are in the memory of a program. That can hold passwords and other private text, and tells what you work on." | `mcp.allow-read-program-contents` |
  | Programs | Read Program Memory | "Agents may read the texts and values that a snapshot with contents holds of the memory of a program, and save them to a file. That can be anything the program works with, such as passwords, keys and the data of people." | `mcp.allow-read-program-memory` |
  | Rustide | Exit Rustide | "Agents may close Rustide while you are working in it. This also stops what is still running, such as a build." | `mcp.allow-exit-rustide` |
  | Rustide | Read the Clipboard | "Agents may read and paste what you copied, also in other programs. That can be private, such as a password." | `mcp.allow-read-the-clipboard` |
  | Containers | Run Containers | "Agents may start and stop containers, make new ones from images, and download images. A container runs programs on this computer with whatever its image and its settings give it, such as your files and your network." | `mcp.allow-run-containers` |
  | Containers | Remove Containers and Images | "Agents may remove containers and images, prune both, and give an image a name that another image had. The files and the log of a removed container are gone, and nothing brings them back." | `mcp.allow-remove-containers-and-images` |
  | Containers | Read Container Contents | "Agents may read the values of a container's environment variables and labels, the paths of its mounts and volumes, how the layers of an image were made, and descriptions, logs and files. These can hold passwords and other private text, and they lie outside the solution's folder." | `mcp.allow-read-container-contents` |
  | Packages | Ask Package Sources | "Agents may search the package sources, such as nuget.org, and load versions, details, texts and pictures of packages from them. What an agent searches for leaves this computer, and nobody can take it back. Agents also read what you have searched for in the NuGet windows and what was found." | `mcp.allow-ask-package-sources` |

  The group Packages belongs to the NuGet windows, which register its permission themselves (NUGET-043). Adding, changing, removing, switching, moving and mapping package
  sources needs Run Programs and Ask Package Sources, as installing a package does: a source decides which code a build runs, which the text of Run Programs covers with
  "install packages" (OPTNUGET-041; decision, 2026-12-29). The group Containers belongs to the Containers window, which registers its permissions itself (CONTAINERS-100); it
  stands below Rustide's own groups, as the group of any feature does.

  The descriptions of Delete Files, Run Programs and Read Program Output grew with the Memory Profiler (MEMPROF-142,
  MEMPROF-143). So these three have new setting names, as MCPOPTIONS-037 asks, and are off for everyone until the user
  switches them on again. The old names, `mcp.allow-delete-files`, `mcp.allow-run-programs` and
  `mcp.allow-read-program-output`, switch nothing on any more, and stay in the settings file as every unknown one does
  (decision, 2026-12-25).

- **MCPOPTIONS-023** (stage 1) — **What a permission covers** is decided by the command that names it (ADR 0006); the
  specs of the features say which. A command that needs two permissions runs only with both on (ADR 0006). One
  permission never switches on another, and no box depends on another (decision). Run Programs is the widest, which its
  text says.
- **MCPOPTIONS-026** (stage 1) — **On means allowed.** While a permission is on, agents do what it covers, as often as
  they want, and nobody is asked again (operator, 2026-12-18). No feature adds a limit or a confirmation of its own for
  agents. A question that a person would get too, such as the one before deleting files, still opens, and the agent
  answers it itself (QUESTION-063). What stays closed is only what no permission covers: commands for the user only, and
  files outside the folders agents may use.
- **MCPOPTIONS-024** (stage 1) — **A single check box does not ask** (operator). Ticking it and choosing OK is enough.
- **MCPOPTIONS-025** (stage 1) — **Not needed yet.** A permission that no working command of Rustide needs has its name
  in the not-implemented red, its box is disabled and off, and its description ends with "Nothing in Rustide needs this
  yet." Enable All leaves it out. When the first command that needs it arrives, it turns into an ordinary one, off and
  marked as in MCPOPTIONS-033 (decision, open question 3; AGENTS.md rule 30). A permission is needed too when something
  that agents read is kept from them while it is off, although no command names it, as with Read Container Contents
  (CONTAINERS-103; decision). The feature says so for its permission when it registers it. Saying it switches nothing
  on, and saying it twice is the same as saying it once. Said for a permission that is not registered, it shows
  nowhere, because the page and the state list registered permissions only; when that permission is registered later,
  it counts as needed from then on (decision).

### Enable All and Disable All

- **MCPOPTIONS-030** (stage 1) — **Enable All asks once** (operator), with a dialog in the look of Rustide's other
  questions ([../shell/question-dialog.md](../shell/question-dialog.md)):

  | Part | Text |
  |---|---|
  | Title | "Enable All Dangerous Actions" |
  | Question | "Do you want to let AI agents do all of this without asking you?" |
  | List | one line for each permission that can be switched on, in the order of the page, its name and its risk: |
  | Discard Unsaved Work | "throw away work you have not saved or committed" |
  | Delete Files | "delete and replace files and projects, and throw away memory snapshots" |
  | Rename and Move Files | "rename and move files and projects" |
  | Change Closed Files | "replace text in many files that are not open" |
  | Commit | "make, change and remove commits in your name" |
  | Push | "send your work to a server, where others see it, and delete what is there" |
  | Open Solutions | "open and close solutions, which can run programs on this computer" |
  | Run Programs | "run any program on this computer, with everything you are allowed to do" |
  | Read Program Output | "read what a debugged program writes, such as a password, which programs run, and what is in their memory" |
  | Read Program Memory | "read the texts and values in the memory of a program, such as passwords and the data of people" |
  | Exit Rustide | "close Rustide while you are working" |
  | Read the Clipboard | "read what you copied, also in other programs, such as a password" |
  | Run Containers | "start and stop containers, which run programs on this computer" |
  | Remove Containers and Images | "remove containers and images, with everything in them" |
  | Read Container Contents | "read the environment, labels, mounts, volumes, layers, logs and files of containers and images, such as a password" |
  | Ask Package Sources | "ask package sources such as nuget.org, which sends them what an agent looks for" |
  | Below the list | "Nothing is switched on until you choose OK in the Options window." |
  | Buttons | "Enable All" and "Cancel" |

  Cancel is the default button, so Enter does not switch anything on; Esc and the close button cancel (decision).
- **MCPOPTIONS-031** (stage 1) — The list always shows every permission that Enable All would tick, and scrolls if it
  has to. It is never shortened to "and 2 more" (decision; the rule for all questions, QUESTION-013, and here the list
  is the risk). Permissions already on are in it too. There is no "do not ask again".
- **MCPOPTIONS-032** (stage 1) — **Afterwards**, "Enable All" in the question ticks the boxes on the page and goes back
  to it. The user can untick some before choosing OK. **Disable All** unticks all boxes and does not ask. Each button is
  disabled while it would change nothing (decision).
- **MCPOPTIONS-033** (stage 1) — **A permission added later is off**, also when Enable All was used before (operator).
  Enable All ticks the boxes that are there at that moment; Rustide does not remember that it was used. A permission the
  user has not seen on this page yet has the word "New" after its name (THEMEDARK-244). On the very first visit, when
  all are new, the word is left out (decision).
- **MCPOPTIONS-034** (stage 1) — **What counts as seen:** when the user chooses OK after the page was shown, the values
  of all permissions that can be switched on are written, those that are off included. From then on they are no longer
  new. A permission whose name is missing from the settings file is new; those of MCPOPTIONS-025 are not written, so
  that they are new when they can be used (decision). The page counts as shown also while MCP is off and its boxes are
  disabled, since their texts can be read (decision, 2026-12-19).
- **MCPOPTIONS-035** (stage 1) — **Notes below the groups** (decision):
  - "Switching something off stops new actions at once. What an agent has already started goes on until it ends or you
    stop it."
  - "These switches limit what agents do through Rustide. They cannot stop an agent that runs programs in another way,
    for example in a terminal of its own."
- **MCPOPTIONS-036** (stage 1) — **The manual.** Last comes the link "Risks of AI agents, in the user manual". Until
  that section is written, the link is in the not-implemented red with the dimmer text "This part of the manual is not
  written yet." beside it (operator for the section; NOTDONE-004). Its command is `help.show-agent-risks`.
- **MCPOPTIONS-037** (stage 1) — **A permission never grows silently.** A new command gets an existing permission only
  if the description the user has read already covers what it does. If the description has to change to cover it, that
  is a new permission, or the old one under a new setting name, which is off for everyone (decision; it keeps Enable All
  and every ticked box from covering what the user has not seen).

### What happens when a permission changes

- **MCPOPTIONS-040** (stage 1) — **When it counts.** A permission is checked once, when an agent's command is about to
  start, against what is in force at that moment, before anything else is looked at (ADR 0006). It takes effect with OK,
  without a restart, for agents that are already connected as well (decision).
- **MCPOPTIONS-041** (stage 1) — **Switched off while something runs.** What has started goes on: stopping a merge or
  deletion halfway could do more harm. The user stops it as if it were their own, for example with Build > Cancel. What
  has not started is checked again when its turn comes: an operation that waits behind another one, and the agent's
  answer to a question that is still open (decision). It is checked for what it needs at that moment, which can be more
  than when it was asked for, and one that is refused then ends as failed with the text of MCPOPTIONS-043 (decision,
  2026-12-25).
- **MCPOPTIONS-042** (stage 1) — **Switched on.** A command that was refused before does not run by itself later. The
  agent has to run it again (decision).
- **MCPOPTIONS-043** (stage 1) — **The result of a refused command** names the permission and the way to it (ADR 0006),
  for example "This did not run. It needs the permission Push, which is off for AI agents. Only the user can turn it on,
  in Tools > Options > MCP > Dangerous Actions." With two missing, it names both. The text is the same for every
  feature. It names the permissions that are missing and no other: one that the command needs and that is on is not
  named, because the text says of each permission in it that it is off (decision). When it is MCP itself that was
  switched off before something that waited could start (MCPOPTIONS-041), the text is "This did not run. MCP was switched
  off meanwhile." (decision, 2026-12-25). When an agent has written what the projects are built from (MCPOPTIONS-061),
  a build and a restore name Open Solutions together with Run Programs (RESTORE-048). A start and a run of tests name Run
  Programs first, and Open Solutions when the agent runs the command again (decision, 2026-12-26).
- **MCPOPTIONS-044** (stage 1) — **Several Rustides.** They share one settings file, and agents may be working in one
  without a window. Switching MCP or a permission off must reach them all: before a dangerous command runs for an agent, and
  before an agent is given a state, the settings file is consulted, in the background, and if it holds the permission as
  off, the command is refused, and what the state keeps back is withheld (DEBUGRUN-082), even if this Rustide still has
  it as on. Switching one on reaches another Rustide when it is started again. A change made in
  this Rustide counts at once, also while it is still being written (decision; it adds to ADR 0004, whose other settings
  reach other instances only after a restart). So when MCP is switched off and on again in the file while this Rustide
  runs, it stays off here until the user switches it on in this Rustide or starts it again (decision, 2026-12-19).
- **MCPOPTIONS-045** (stage 1) — **Until the settings have been read** after the start, MCP and all permissions
  are off. The two pages show "Loading..." instead of their boxes for that moment (decision).
- **MCPOPTIONS-046** (stage 1) — **A settings file that cannot be read or understood** leaves MCP and all permissions off
  (ADR 0004: the defaults hold). So does any value that is not exactly true: the text "true", 1 or null count as off (ADR
  0004 for values of the wrong type). A file that was deleted while Rustide runs counts as one without any value. When the
  file cannot be read while Rustide runs, which can happen for a moment while another program writes it, Rustide tries
  again for up to one second. Until it succeeds no dangerous command starts for an agent; if it does not, MCP is off
  (decision, 2026-12-19).

### Not for agents

- **MCPOPTIONS-050** (stage 1) — **Only the user changes what is on these pages**, with the keyboard and mouse in this
  window or by editing the settings file outside of Rustide (operator; ADR 0006, point 7). Nothing else does: no
  command, argument or state, no other feature or extension, no file of a solution, project or repository, no command
  line option, and no later way of importing or synchronizing settings.
- **MCPOPTIONS-051** (stage 1) — For every setting whose name begins with `mcp.`: it is for the user only (OPTIONS-081),
  never shown at once (OPTIONS-053), and refused when another feature tries to register or change it (decision).
- **MCPOPTIONS-052** (stage 1) — **The question of Enable All is for the user only.** No agent can open it or give any
  answer, not even Cancel. This is the one exception to the rule that an agent can always cancel a question (ADR 0006,
  point 4), because cancelling here would be a way to interfere with the user's choice (decision).
- **MCPOPTIONS-053** (stage 1) — **What an agent gets when it tries**, through a command of the window, of this section
  or `options.change-setting`: "This did not run. Only the user can change what AI agents may do, in Tools > Options >
  MCP." Nothing changes, no window opens, and the log notes it (decision).
- **MCPOPTIONS-054** (stage 1) — **The settings file is closed to agents.** Rustide's folder in the user's configuration
  folder (ADR 0004), with everything in it, is refused to every command an agent runs, whatever its permissions (ADR
  0006; AGENTS.md rule 63; decision):
  - opening, creating, saving to, renaming, moving, copying or deleting anything in it, or replacing or moving a folder
    that contains it, also when the folder lies inside the solution's folder or one given on the command line, and also
    when it is reached through a link or another spelling of its path;
  - editing, undoing in or saving a document from it that the user has opened. An agent's Save All saves the other
    documents and says which one it left out;
  - an operation on a whole repository that could write there, such as a checkout, when the repository's folder contains
    it.

  The same holds for the folder `.rt` beside a solution and for the secret that marks its files (SOLSTATE-006).

  The result says "This did not run. AI agents cannot change Rustide's own settings files."

  **The text of a file in a closed folder is told to no agent** (decision, 2026-12-25), also while the user has it open as
  a document: here, in `.rt` and in Git's own data folder (GITBASE-098). An agent sees that the document is open, with
  its path and its tab. In the place of what its editor shows, the state has only `path` and `withheld`, which says why.
  The same goes for every other state with parts of that text: the navigation history names the document without its
  line, the steps of Undo and Redo are withheld, a peek view on such a file is withheld, and lists with lines of files or
  words about them, such as the Error List, the results of a search and the places of a symbol, have `withheld` in the
  place of the text. An agent cannot copy from such a document either. People are not affected.

  **Words that come from such a file are withheld elsewhere too** (decision, 2026-12-25), because they give away some of
  its text. No permission opens them:
  - the text of a search that a person took from a selection or from the word at the caret there, in every search box, as
    the last search, and what a search in such a document found or did not find; what somebody types in its place counts as
    in DEBUGRUN-082;
  - the name of the symbol over results that were asked for there (FINDREF-022, GODEF-014), in the title and on the tab of
    their window as well: an agent reads the name that the window has without results;
  - why a search for references or implementations, Go To Definition, Go To Base or Peek Definition that was asked for
    there found nothing or failed, because the reason can name the symbol and the file (FINDREF-022, PEEK-015): the
    window says only that the search failed, and in the status bar an agent reads the message before it;
  - the name of a global action that has changed such a file (UNDOREDO-063), wherever it stands.
- **MCPOPTIONS-055** (stage 1) — **This holds wherever an agent comes in:** with a window or without, through the
  command-line program or directly. The check is in the Rustide that carries the command out, at the one place that
  answers agents (ADR 0006, point 5), not in a program the agent starts itself (decision). What is in force can only come
  from the user's settings: no feature can run something for an agent with permissions of its own choice. A command that
  runs inside another one, or is left for later by one, is checked like one the agent runs itself (decision, 2026-12-19).
- **MCPOPTIONS-059** (stage 1) — **The folders an agent may use belong to its connection** (AGENTS.md rule 63; decision,
  2026-12-19). Whoever speaks for the agent says once, when it connects, which folders were given on the command line;
  Rustide adds the folder of the open solution, whichever is open at that moment. Nothing an agent sends later changes
  them. Rustide looks at them where it opens, changes or saves a file for an agent, at the same place as MCPOPTIONS-054,
  so it does not matter how the file was named: a path, a node of the Solution Explorer that links to a file elsewhere,
  an entry of the Error List, a line of the output, a search result. An agent that connects without saying anything may
  use the solution's folder only. The result says "This did not run. The file is outside the folders AI agents may use."
  A document that the user has open is no secret from agents (AGENTS.md rule 61), so an agent may go to it and read it,
  wherever its file lies, but not change or save it. It does not matter whether the user opened it or whether it came back
  when the user opened the solution (SOLSTATE-020). Closed folders are the exception: MCPOPTIONS-054 says what an agent
  sees of a document from there (decision, 2026-12-25).
  Each connection waits for itself: its requests are answered in the order in which they came, and one that waits, such as
  for a disk that does not answer, holds up no other connection (decision, 2026-12-26).
  When a folder given on the command line does not exist or cannot be followed to its end, the session does not start and
  says which folder it is. Whenever a session cannot start, the program ends with an exit code that says so, so that the
  agent's program notices.
- **MCPOPTIONS-061** (stage 1) — **A file that the build reads, written by an agent** (decision, 2026-12-25). Loading or
  evaluating a project can run what its files say and can read files anywhere. So Rustide remembers when an agent has
  written such a file since a person last let the whole solution be evaluated:
  - **Which files.** Project and solution files (every ending that ends in `proj`, and `.sln`, `.slnx` and `.slnf`),
    `.props`, `.targets`, `.tasks`, `.rsp` and `.user` files, `global.json`, `NuGet.config`, and every file whose name
    begins with `Directory.` and does not end in `.cs`, `.txt` or `.md`. Letter case makes no difference on any system, and it does not matter under which spelling
    or through which link the file was reached: its own name counts as well as the one it was given. For a project, each
    file that its last evaluation read, or would have read if it had been there, counts too, whatever its name. When it is
    not known which files those were, every file counts for that project (decision, 2026-12-25).
  - **What counts as writing.** Every way in which an agent decides what is in the file: saving a document or changed
    configurations, replacing in files, undoing that, choosing a version of a file whose save was cut off, exporting to it,
    changing the references of a project, adding a project to the solution file, and adding, renaming or copying a file to
    such a name. Text that an agent has put into a document counts when the
    document is saved, whoever saves it. Saving under a new name (FILECMD-048) writes the new file, so it counts for that
    one when an agent saves, and when a person saves a document that an agent has put text into since it was opened, also
    when that text was saved under the old name before. The text moves with the document: later saves of the new file count
    as those of any document, and the old file does not count for them (decision, 2026-12-25). Each operation of Git that
    an agent starts and that changes files of the work tree counts too, such as a checkout, a pull, a stash or undoing
    changes; where it is not known beforehand which files that will be, every file counts as written. It counts from the
    moment the writing begins. The entry that Rustide itself makes for a new item does not count (decision, 2026-12-25).
  - **What follows.** From then on, whatever an agent starts evaluates and loads nothing without Open Solutions. A
    command that would is refused before it changes anything, with the text of MCPOPTIONS-043. This holds for building,
    running tests and starting too, which need Open Solutions beside Run Programs then. Adding an item with such a
    name needs Open Solutions from the start, since it writes and evaluates in one step. Changing the references of a
    project is not refused: it writes the project file, and only what would be evaluated because of it waits (REFS-053).
  - **When it ends.** When a person lets the solution be evaluated as a whole: by opening it, loading it again, choosing
    another configuration or platform, or building it. An agent's doing so with Open Solutions does not end it, and
    neither does what evaluates only some projects, such as a person adding an item, or closing a document. Nor does the
    end of the session (MCPOPTIONS-067; decision, 2026-12-26).
  - **People are not affected.** What a person starts is loaded as always. An agent's change to a project file is like its
    change to code: it can be seen, and undone.
- **MCPOPTIONS-065** (stage 1) — **What Rustide evaluates by itself** (decision, 2026-12-25). An evaluation or a load that
  nobody has asked for just then follows MCPOPTIONS-061 as an agent without Open Solutions does: reading a project again
  after its file changed, reading projects or the solution again after a Git operation, whoever started it, has added or
  removed files (OUTSIDE-066; decision, 2026-12-26), looking for tests, and loading the solution into a language host that
  was started again after it had stopped. While what an agent has written stands in the way it waits. The status bar says "Rustide has not read the
  projects again, because an AI agent changed files that they are built from. Build the solution or open it again to go on."
  It goes on by itself as soon as a person does anything that evaluates, which asks the person nothing.
- **MCPOPTIONS-066** (stage 1) — **One place decides** (decision, 2026-12-25). Whether an evaluation, a load, a build with its
  restore, a run of tests or a start may go on is decided in one place, by who has caused it: a person may always, an
  agent by its permissions at that moment and by MCPOPTIONS-061, and Rustide itself by MCPOPTIONS-065. It is asked right
  before the language host, or the program, is told to begin, also for what has waited meanwhile, such as a start behind
  its build, and a build whose files were still being saved (BUILD-020; decision, 2026-12-26). Every build, run of tests
  and start of an agent is asked about with the permissions that are on then, not with those that were on when the
  command ran. Nothing that evaluates can be sent to a language host without its answer. What an agent or Rustide has had
  evaluated is dropped unread when the answer is no by the time it arrives, so that writing a file at the same time gains
  nothing.
- **MCPOPTIONS-067** (stage 1) — **What agents have written outlives the session** (decision, 2026-12-26). Otherwise an
  agent could write a project file, end its session and have the next one load it. So Rustide notes the files of
  MCPOPTIONS-061 for each solution in its private folder, where the secret of SOLSTATE-006 is too and which is closed to
  agents:
  - **When.** The note is on the disk before the writing begins. A crash between the two leaves a note about a file that
    was not written, which counts like any other. For something that changes files nobody knows beforehand, such as a
    checkout, the note says so.
  - **What it does.** When Rustide opens the solution later, it finds the notes and does what it would do within one
    session: a session without a window that opens the solution of its command line loads nothing and says the text of
    MCPOPTIONS-065. If Open Solutions is on for agents, it opens the solution, as its agent could; the notes stay. A
    person who opens the solution is asked nothing. A Rustide with a window that is started with a solution was started by
    a person, so that counts as a person's opening.
  - **For which solution.** A note counts for the solution that was open when the file was written, and for every solution
    whose folder is the file's folder, lies below it or contains it. So one solution file does not lead around the notes
    of another one beside it, and a file that was written with no solution open counts as well. Solutions elsewhere are not
    affected. It does not matter by which spelling or through which link the solution is opened.
  - **When it ends.** When a person goes on with a solution for which the note counts, as MCPOPTIONS-061 says. Nothing
    else ends it: not that the file was deleted, nor that a person, Git or another program has put the old text back,
    because Rustide does not compare. What is being written at that moment stays noted, also when another Rustide writes
    it.
  - **Which files.** Those that count when they are written. One that counts only because nobody knows yet what the
    projects read is noted too, or an agent would only have to be quick; the note goes when it is known that no project
    reads the file. The same file is noted once, however often it is written.
  - **Several Rustides** with the same solution see each other's notes, and none loses one of another. Before Rustide
    evaluates something by itself, it looks at them again, so an agent in a session without a window cannot have the
    Rustide with a window read what it wrote either.
  - **Notes that cannot be read** count as "something was written": a file that is broken, cut off, empty, larger than
    16 MiB or from another version of Rustide. A person who goes on ends that too, and later notes work again. When there
    is no file, nothing was written.
  - **Notes that cannot be written** make an agent's write fail before it begins, and an operation of Git too. The file
    stays as it was, and the agent is told "This did not run. Rustide could not note that an AI agent changes files that the
    projects are built from." The same holds where the system names no private folder. Files that count for nothing are
    written as always. A person's save never fails for this, also with text of an agent in it: it counts in this session
    then, and the log says that it could not be noted.
  - **Notes that cannot be deleted** (decision, 2026-12-26), because the folder can only be read, another program holds the
    file, or it is no file at all: a person who has gone on is not asked again in the same session, until an agent writes
    again. The log says that the note stays. A later session finds it, and waits once more until a person goes on.
  - Nothing of this waits on the user interface thread (AGENTS.md rule 24), and a person notices nothing of it.
  - **Known limits.** A solution that somebody has moved, copied or cloned to another folder begins without notes, because
    nobody can tell that it is the same one; agents have no command for that. Whoever deletes the private folder has
    forgotten the notes. When a person goes on in one Rustide while an agent writes in another one, that one makes its note
    again after the write; when it crashes in between, the note is lost. A file elsewhere, such as in another
    folder that the agent was given, is noted for the solution that is open, not for others that take it in with an
    import. On Windows the private folder is judged by its place, `%LOCALAPPDATA%`, which belongs to the user; when that
    variable is missing, or `XDG_STATE_HOME` or `XDG_RUNTIME_DIR` names a folder that others can use, Rustide does not
    notice it there.
- **MCPOPTIONS-068** (stage 1) — **Known limits of what agents may do** (decision, 2026-12-26). They are left as they are:
  - **Scripts that targets run.** A target of the user's project can run a script of the solution while the project is
    loaded. An agent can change that script, whose name says nothing to MCPOPTIONS-061, and nobody can list such files. A
    build needs Run Programs in any case; a load by Rustide itself does not.
  - **An ordinary save** that has begun goes on when MCP is switched off meanwhile, as MCPOPTIONS-041 says of what has
    started. Where it leads on the disk is still looked up right before the file is written.
  - **A save under a new name** goes on within the folders that its agent was given, also when the connection has ended
    (FILECMD-052). MCP, the closed folders and the open solution are looked up again.
  - **Short names of Windows** (`GIT~1`): the name decides first, and then where it leads on the disk. So a short name of a
    folder outside is refused as outside, and one of `.git` by its name.
  - **Files with several names on the disk** (hard links): a save gives the name that it writes a new file and leaves the
    content that the others share. Agents have no command that makes such a name.
  - **An agent's save while a person's build runs** counts as written from then on, also when the build ends later. The
    build that runs can read the new text, as it can that of any other program.
  - **Words that were read** from a file while its folder was open to the agent stay readable when the folder is closed
    later. They were open to the agent then.
- **MCPOPTIONS-062** (stage 1) — **A refusal tells nothing about what is outside** (decision, 2026-12-25). For every place
  outside the folders an agent may use, the answer is the same sentence of MCPOPTIONS-059: whether something is there or
  not, whether it is a file, a folder, Git's data (GITBASE-098), Rustide's own (MCPOPTIONS-054) or a link that leads
  nowhere. The sentences for closed folders are only for places inside the agent's folders. The name decides first: the
  disk is asked about a path only when its name lies in one of those folders. So a path on another computer is refused
  without that computer being contacted, unless one of the agent's folders is there.
- **MCPOPTIONS-063** (stage 1) — **Only the user can read how to connect** (decision, 2026-12-25). The file with the port
  and the token (ADR 0002) lies in a folder that only the user can open, and it is made anew each time, with rights for
  the user alone from its first moment. A file or a link that is at its place already is replaced, never written into or
  followed. Where the system names no such folder, Rustide uses one of its own that it makes with those rights. When that
  is not possible, it publishes nothing and says why, as for a port that cannot be opened (MCPOPTIONS-016).
- **MCPOPTIONS-064** (stage 1) — **What nobody has decided is for the user only** (decision, 2026-12-25). A command that is
  not implemented yet, and whose danger is not decided, never runs for an agent, whatever is switched on. The result says
  so. It gets its permission, or becomes harmless, when its spec says what it does.
- **MCPOPTIONS-056** (stage 1) — **What agents can read:**
  - `mcp.permissions`: each permission with its name, group, description, whether it is in force, and whether any
    working command needs it (`isImplemented`). Boxes that are ticked but not confirmed are not in force and say so in
    `options.window` only;
  - `mcp.connections`: how many agents are connected and, from stage 2 on, the list of
    MCPOPTIONS-013.

  The description of each command also names its permissions and whether they are on (ADR 0006), or that only the user
  can run it.
- **MCPOPTIONS-057** (stage 1) — **What each command needs** when an agent runs it:

  | Commands | For an agent |
  |---|---|
  | `mcp.enable-all-permissions`, `mcp.disable-all-permissions` | not possible, user only |
  | `window.answer-question` while the question of Enable All is open (QUESTION-066) | not possible, user only |
  | `mcp.show-options` | not possible, user only |
  | all commands of the options window | not possible, user only (OPTIONS-084) |
  | `help.show-agent-risks` | harmless (opens a page of Rustide's own manual) |
  | reading `mcp.permissions` and `mcp.connections` | harmless |

- **MCPOPTIONS-060** (stage 1) — **The clipboard** (operator, 2026-12-19). Every command that brings what is on the clipboard into
  Rustide needs Read the Clipboard when an agent runs it: `edit.paste` and all other ways to paste. No state shows
  what is on the clipboard. When a person pastes, the text is part of the document and can be read like the rest of it.
  Copying and cutting stay harmless. *Revised (2026-12-29):* the clipboard history is covered by the same permission
  (MENUBAR-064). Its commands need it, and its state `edit.clipboard-history`, the only one that shows copied texts, is
  withheld as a whole without it.
- **MCPOPTIONS-058** (stage 1) — Switching permissions off is closed to agents too, although it would be harmless: what
  is on these pages is only ever what the user chose (decision).

## Measurements

None; the product has no such page. Sizes are those of OPTIONS-041. A description starts in line with its label.

## Edge cases

- **The settings file is edited by hand while Rustide runs.** Switching a permission off there counts from the next
  dangerous command on (MCPOPTIONS-044), switching it on from the next start (ADR 0004).
- **A permission in the file that Rustide does not know**, from a newer version or an extension that was removed, is
  kept (ADR 0004) and not shown. If the extension comes back, its permission has the value the user gave it.
- **An extension that adds a permission** gets a group with its name below the others, unless it names an existing one.
- **All permissions are off and nobody is connected**: the pages look the same; nothing on them depends on it but the
  line of MCPOPTIONS-013.
- **Push is on, and force push is not allowed** (GITREMOTE-043): an agent cannot force push. The permission does not
  replace the limits that hold for everyone.
- **MCP is switched off while an agent waits for an answer**: its connection ends, as if Rustide had exited.
- **An agent with Run Programs** can start a program that edits the settings file, or a Rustide with other settings. No
  switch in Rustide can prevent that, which is why the description, the question and the second note say so.

## Out of scope

- The section of the user manual on risks.
- Asking the user at the moment an agent wants to do something dangerous ("allow once").
- Permissions for single agents, single solutions or a limited time.
- How an agent is set up to connect.

## Open questions

1. *Answered (operator, 2026-12-18):* only after the user switches MCP on; until then there is none.
2. Should you be able to name further folders here that agents may use? Default: no; only the solution's folder and the
   folders named when the agent is set up, as today.
3. Some permissions have nothing to allow yet, for example Push before Rustide can push. Should they be in the list
   already, in red and not yet possible to switch on? *Answered (operator, 2026-12-18):* yes. When the feature arrives, you switch it on then.
4. "Run Programs" covers building, testing, the terminal and installing packages together. Should it be split, for
   example to allow building but no terminal? *Answered (operator, 2026-12-18):* no, because a build can run any program too, so a split would
   only look safer.
5. *Answered (operator, 2026-12-18):* yes, an icon in the status bar whenever MCP is on (MCPOPTIONS-016).
