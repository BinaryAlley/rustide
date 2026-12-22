# Containers window

Observed in: Visual Studio 2022 (version not recorded), Windows 10, Dark theme, in the operator's captures of 2026-12-22
(marked **observed**); nothing was tried in the product for this spec
Observer: agent session, 2026-12-22, from the captures only
Sources: operator-provided captures of the product (not kept in the repository): 2026-12-22-20-35-10, 20-36-10,
20-37-10, 20-38-10, 20-40-10, 20-42-10, 20-43-10, 20-44-10, 20-45-10, 20-45-20, 20-45-30, 20-46-30, 20-46-40, 20-47-00,
20-47-10, 20-47-20, 20-48-20, 20-48-30, 20-48-40, 20-49-40, 20-49-50, 20-50-00, 20-50-10, 20-50-20 and 20-50-30. Public
documentation, as of December 2026:
https://learn.microsoft.com/en-us/visualstudio/containers/view-and-diagnose-containers (page dated 2026-10-20) and
https://learn.microsoft.com/en-us/visualstudio/containers/container-tools-configure (2026-10-20) for the window;
https://docs.docker.com/reference/cli/docker/ (the pages of `container ls`, `image ls`, `inspect`, `image history`,
`container logs`, `container prune`, `image prune` and `version`, which describe version 28.5 of the client) and the
engine API definition of the same version (https://github.com/moby/moby, `api/swagger.yaml`, Apache-2.0) for what the
client takes and prints

## Summary

The Containers window lists the containers and the images of the container engine on this computer. A user opens it to
see what runs, to look at a container's environment, labels, ports, volumes and log, to start, stop and remove
containers, and to remove images that are not needed any more.

Rustide talks to no engine itself. It runs the engine's command-line client as a program of its own and reads what the
client prints (CONTAINERS-010). Everything the client prints is treated as hostile (CONTAINERS-110 to CONTAINERS-119),
and everything that changes the engine is closed to AI agents until the user allows it (CONTAINERS-100 to
CONTAINERS-106).

The names in the captures are the operator's own and appear nowhere in this spec. The examples use sample names: a
container `web-shop` made from the image `sample/web-shop:1.0`.

**Stages.** Stage 1: the window, both lists, refreshing, and the detail tabs that only show what the client lists or
describes (Environment, Labels, Ports, Volumes, Details, Layers). Stage 2: the actions on containers and images, with
their questions. Stage 3: Logs, then Files. A requirement names its stage. What is listed under "Out of scope" has no
stage; its controls are there and are drawn as not implemented (NOTDONE-005).

## Requirements

### The window

- **CONTAINERS-001** (stage 1) — A tool window titled "Containers" (observed). The command `view.containers` shows it;
  its row "Containers" stands in View > Other Windows with the window's glyph, and its shortcut is Ctrl+K, Ctrl+O
  (observed, public documentation). The row has its alphabetical place among the rows of that submenu (decision, as
  MENUBAR-050).
- **CONTAINERS-002** (stage 1) — The window is closed at first. Shown, it is a tab below the documents, after the
  windows that are there already (decision; the product docks it at the bottom while the debugger runs, public
  documentation). It never opens by itself (decision; the product opens it when a project in a container is started,
  public documentation, which Rustide does not do yet).
- **CONTAINERS-003** (stage 1) — **Layout** (observed). The window has two panes side by side. The left pane is
  THEMEDARK-500 wide and holds, from top to bottom: the list tabs "Containers" and "Images", the toolbar of the selected
  list, and the list, which fills the rest inside a frame. The right pane takes what is left and holds the detail tabs
  and, below them, what the selected detail tab shows. The divider between the panes cannot be moved (decision; see
  Out of scope).
- **CONTAINERS-004** (stage 1) — **Tabs.** The list tabs and the detail tabs look alike (observed): text only, the
  selected one in a frame of one pixel (THEMEDARK-501 to THEMEDARK-503). A click selects a tab. Each tab is a command
  (CONTAINERS-120), so a tab whose content Rustide does not have yet is drawn in the not-implemented red (NOTDONE-005).
  "Containers" is selected at first. Each list remembers its own detail tab while Rustide runs (decision).
- **CONTAINERS-005** (stage 1) — The detail tabs are, for the Containers list: "Environment", "Labels", "Ports",
  "Volumes", "Files", "Logs", "Details"; for the Images list: "Labels", "Details", "Layers" (observed, public
  documentation). At first "Environment" is selected for containers and "Labels" for images (observed).

### Reading from the engine

- **CONTAINERS-010** (stage 1) — **The mechanism** (decision). Rustide runs the container engine's command-line client
  as a separate program, without a shell and without a console window, gives it no input, and reads what it prints in
  the client's JSON format. The client is started with its arguments as a list; nothing that the engine printed is ever
  put into a command line of a shell. Rustide links no library of an engine and opens no connection to one.
- **CONTAINERS-011** (stage 1) — **Which client** (decision, open question 1). Rustide looks for a program named
  `docker`, then for one named `podman`, where the operating system looks for programs, each time it reads; the first
  one that can be started is used. One that is installed while Rustide runs is therefore found by the next Refresh.
  There is no setting for it yet (the catalog names a choice of the runtime with "Auto" for newer versions, OPTCONT-001,
  which the round of that page decides). Rustide never installs, starts or configures an engine.
- **CONTAINERS-012** (stage 1) — **When it reads.** Nothing is read before the window is shown for the first time.
  The selected list is read when the window is first shown, when its list tab is selected for the first time, when
  Refresh is run (CONTAINERS-060), and after each action of CONTAINERS-061 to CONTAINERS-068 has ended, whether it went
  well or not (decision). The lists do not follow the engine by themselves in between (decision; the product's list
  follows containers as they come and go, public documentation; see Out of scope).
- **CONTAINERS-013** (stage 1) — **The details** of the selected container or image are read when it is selected, when
  another detail tab is selected whose content is not there yet, and when Refresh is run. Environment, Labels, Ports,
  Volumes and Details of a container come from one description of it; Labels and Details of an image from one
  description of it; Layers from the image's history (decision).
- **CONTAINERS-014** (stage 1) — **Late answers.** Every read has a number. An answer is used only when it belongs to
  the last read of its kind that was started and, for details, when its container or image is still the selected one.
  Any other answer is dropped, and its program is ended as soon as the newer read starts (decision).
- **CONTAINERS-015** (stage 1) — **Never on the UI thread.** Programs are started, read and ended on threads of their
  own. Showing the window, selecting, scrolling and every command return at once, whatever the client does (AGENTS.md
  rule 24).
- **CONTAINERS-016** (stage 1) — **What the window says** in place of a list, in the dimmer gray of THEMEDARK-019, in
  our own words (decision):

  | State | Text |
  |---|---|
  | reading, nothing shown yet | "Reading from the container engine..." |
  | no client can be started | "No container engine client was found. Rustide looks for the programs docker and podman." |
  | the client ended with an error | "The container engine did not answer. It may not be running." and, below it, what the client wrote as its error (CONTAINERS-113) |
  | the client took too long | "The container engine's client did not answer in time, so Rustide ended it." |
  | the client printed too much | "The container engine's client printed more than Rustide reads, so nothing is shown." |
  | nothing that it printed could be understood | "Rustide could not understand what the container engine's client printed." |
  | the list is empty | "There are no containers." or "There are no images." |

  While a list is shown and is read again, it stays as it is until the answer is there; when that read fails, the list
  is replaced by the text of the failure, so that nothing old looks current (AGENTS.md rule 30). The same texts stand
  in place of a detail tab's content when the details cannot be read.

### The list of containers

- **CONTAINERS-020** (stage 1) — The list is a tree of two levels: groups, and below each group its containers
  (observed). The client is asked for all containers, also those that do not run (public documentation: the window
  shows all containers on the machine).
- **CONTAINERS-021** (stage 1) — **Groups.** A container that the Compose tool has made carries the label
  `com.docker.compose.project` (documentation of Compose). While the setting "Group containers by the Compose project"
  is on (CONTAINERS-090), the containers with that label stand in a group named after the label's value, one group for
  each value, sorted by name. All other containers, and all containers while the setting is off, stand in the group
  "Other Containers", which comes last (observed for the group; the Compose groups are public documentation, their
  order a decision). A group without containers is not shown. The group "Solution Containers" of the product is not
  there, because Rustide starts no containers for projects yet (public documentation; open question 3).
- **CONTAINERS-022** (stage 1) — **A container's row** shows a glyph for its state and one text. The text is the image
  the container was made from, a space, and the container's name in round brackets, such as `sample/web-shop:1.0
  (web-shop)` (observed). The setting "Display string format" replaces it (CONTAINERS-090). Rows of a group are sorted
  by this text, without regard to letter case (inferred).
- **CONTAINERS-023** (stage 1) — **State glyphs** (observed for the first two): a round green glyph with a triangle
  for a container that runs; a round red glyph with a square for one that does not (the engine's states `created`,
  `exited` and `dead`); a round glyph with two bars for one that is `paused`, and the running glyph for `restarting`
  and `removing` (decision). A state that Rustide does not know gets the glyph of a stopped container, and its name
  shows in the state for agents as the client printed it (decision).
- **CONTAINERS-024** (stage 1) — **Selection.** One row is selected at a time (decision; the product selects several
  with Ctrl held, public documentation; see Out of scope). Selecting a container reads its details. A group can be
  selected as well; then, and while nothing is selected, the right pane says "Select a container to see its details."
  (decision). After the list was read again, the container with the same identifier stays selected; when it is gone,
  nothing is (decision).
- **CONTAINERS-025** (stage 1) — **Groups open and close** with their chevron, with a double click, and with Right and
  Left, as in every tree. All groups are open at first (observed). A group keeps being closed over reads, by its name.
  Collapse All closes every group (CONTAINERS-069).

### The list of images

- **CONTAINERS-030** (stage 1) — The list is a tree of two levels: a group for each registry, and below it the images
  kept on this computer (observed; public documentation: images are grouped in a tree).
- **CONTAINERS-031** (stage 1) — **Groups.** An image's name begins with the host of its registry when its first part,
  before the first slash, has a dot or a colon in it or is `localhost` (documentation of the client's image names); the
  group is named after that host. An image whose name has no host belongs to the client's default registry and stands
  in the group `docker.io` (observed). Groups are sorted by name, `docker.io` first (observed for one capture; decision
  in general).
- **CONTAINERS-032** (stage 1) — **An image's row** shows the tag glyph and the image's name without the host,
  a colon, and its tag, such as `sample/web-shop:1.0` (observed). An image with several tags has a row for each
  (inferred from the client's listing). Rows of a group are sorted by this text.
- **CONTAINERS-033** (stage 1) — **Images without a name** (the client lists them with `<none>` as name and tag,
  public documentation) stand in a last group "Untagged", each shown by the first twelve characters of its identifier
  (decision). The client is asked as it lists by default, so intermediate images are not shown (decision).
- **CONTAINERS-034** (stage 1) — Selection, opening and closing of groups and the text while nothing is selected
  ("Select an image to see its details.") are as for containers (CONTAINERS-024, CONTAINERS-025). The selected image is
  kept over reads by its identifier and its name.

### The detail tabs

- **CONTAINERS-040** (stage 1) — **Environment** (containers): a table with the columns "Name" and "Value" (observed),
  one row for each variable of the container's configuration, in the order of the description. An entry without `=` is
  a name without a value. The tab does not follow the container; it shows what the description said when it was read
  (public documentation). Empty text: "No environment variables are set."
- **CONTAINERS-041** (stage 1) — **Labels** (containers and images): a table with the columns "Name" and "Value"
  (observed), sorted by name. Empty text: "There are no labels."
- **CONTAINERS-042** (stage 1) — **Ports** (containers): a table with the columns "Container Port", "Host Port",
  "Host IP Address" and "Port Type" (observed). One row for each mapping of the description; a port of the container
  that is mapped to nothing has a row with the last three cells empty except the type (decision). The type is the
  protocol, such as `tcp`. Empty text: "This container maps no ports." (observed that there is a sentence; ours).
  Rustide makes no links of ports (see Out of scope).
- **CONTAINERS-043** (stage 1) — **Volumes** (containers): a table with the columns "Type", "Source", "Destination",
  "Permissions" and "Driver" (observed), one row for each mount of the description. Type is the mount's type with a
  capital first letter, such as "Volume" or "Bind"; Source is the volume's name when it has one and its source path
  otherwise (observed for a volume; decision for the rest); Permissions is "Read write" or "Read only" (observed for the
  first). Empty text: "This container has no volumes."
- **CONTAINERS-044** (stage 1) — **Details** (containers and images): the description as the client printed it, as
  JSON text with two spaces of indentation, in the font of the editor, read-only (observed; public documentation).
  Rustide shows it as plain lines: it has no folding and no colors there (decision; the product shows both, observed).
- **CONTAINERS-045** (stage 1) — **Layers** (images): a table with the columns "#", "Created By" and "Size"
  (observed). One row for each step of the image's history, the oldest first and numbered from 0 (observed); "Created
  By" is the command of the step on one line, "Size" as the client prints it, such as `87.7MB` (observed). Empty text:
  "This image has no layers."
- **CONTAINERS-046** (stage 1) — The tables are the shared list with columns (AGENTS.md rule 58): rows of one height,
  one line of text each, text that does not fit ends with "...", and the whole text of a cell shows as a tooltip. They
  are not sorted by a click and have no context menu (decision). Column widths are decisions (Measurements).

### Toolbars and menus

- **CONTAINERS-050** (stage 1) — **Toolbar of the Containers list**, left to right (observed; the labels are the
  tooltips of the captures):

  | # | Control | Command | Stage |
  |---|---|---|---|
  | 1 | Start | `containers.start` | 2 |
  | 2 | Stop | `containers.stop` | 2 |
  | 3 | Open Terminal Window | `containers.open-terminal` | out of scope |
  | 4 | Attach to Process | `containers.attach-to-process` | out of scope |
  | 5 | Remove | `containers.remove` | 2 |
  | — | separator | | |
  | 6 | Show All Containers, with a drop-down arrow | `containers.show-all-containers` | 1 |
  | 7 | Refresh | `containers.refresh` | 1 |
  | 8 | Prune | `containers.prune` | 2 |
  | 9 | Collapse All | `containers.collapse-all` | 1 |

  The drop-down of control 6 lists "Show All Containers" and "Show Only Solution Containers"
  (`containers.show-only-solution-containers`, out of scope) (observed). The button shows the filter in force, which is
  always the first one (CONTAINERS-021, open question 3).
- **CONTAINERS-051** (stage 1) — **Toolbar of the Images list**, left to right (observed; "Run" is inferred, its
  tooltip was not captured):

  | # | Control | Command | Stage |
  |---|---|---|---|
  | 1 | Run | `containers.run-image` | out of scope |
  | 2 | Run Interactive | `containers.run-image-interactive` | out of scope |
  | 3 | Pull | `containers.pull-image` | out of scope |
  | 4 | Tag | `containers.tag-image` | out of scope |
  | 5 | Copy Full Tag | `containers.copy-full-tag` | 2 |
  | 6 | Remove | `containers.remove-image` | 2 |
  | — | separator | | |
  | 7 | Refresh | `containers.refresh` | 1 |
  | 8 | Prune | `containers.prune-images` | 2 |

- **CONTAINERS-052** (stage 2) — **What is enabled** (observed for a running and a stopped container; the rest
  inferred). Start: a container is selected whose state is `created` or `exited`. Stop: one is selected whose state is
  `running`, `restarting` or `paused`. Remove: a container is selected. Copy Full Tag and Remove of images: an image is
  selected. Prune, Refresh and Collapse All: always, once a list was read. While an action runs (CONTAINERS-070), the
  commands that change the engine are disabled. A disabled command that is run says why in its outcome and does nothing
  (AGENTS.md rule 30).
- **CONTAINERS-053** (stage 2) — **Context menu of a container** (observed): Start, Stop, Open Terminal Window, Attach
  to Process, Remove, each with its glyph and enabled as in the toolbar. A right click selects the row first.
  **Context menu of an image** (public documentation names Remove; the rest is a decision): Copy Full Tag, Remove.
  A group has no context menu (decision).

### Actions

- **CONTAINERS-060** (stage 1) — **Refresh** reads the selected list again and the details of what is selected
  (CONTAINERS-012, CONTAINERS-013). While a read of the list runs, another Refresh starts a new read and the earlier
  answer is dropped (CONTAINERS-014).
- **CONTAINERS-061** (stage 2) — **Start** starts the selected container (public documentation). Nothing is asked.
- **CONTAINERS-062** (stage 2) — **Stop** stops the selected container, as the client does by default: the engine
  asks the container's program to end and ends it by force after its grace period (documentation of the client).
  Nothing is asked (inferred; no source shows a question).
- **CONTAINERS-063** (stage 2) — **Remove** (containers) removes the selected container, also one that runs, which
  the engine stops by force first (observed that Remove is enabled for a running container; the rest inferred). Before
  that Rustide asks (public documentation), in a dialog of its own (QUESTION-010): title "Remove Container"; text
  "Remove the container web-shop? Its files and its log are deleted and cannot be brought back.", and for one that runs
  "The container web-shop is running. Remove it anyway? It is stopped at once, and its files and its log are deleted
  and cannot be brought back."; buttons "Remove Container" and "Cancel", Cancel being the default and the way out. The
  setting "Confirm before removing a container" switches the question off (CONTAINERS-090).
- **CONTAINERS-064** (stage 2) — **Remove** (images) removes the selected name of an image, and the image itself when
  that was its last name; an image without a name is removed by its identifier (documentation of the client). An image
  that a container uses is not removed: the engine refuses, and its message is shown (CONTAINERS-071). Rustide never
  forces it (decision). Before that Rustide asks (public documentation): title "Remove Image"; text "Remove the image
  sample/web-shop:1.0 from this computer? It can be pulled or built again."; buttons "Remove Image" and "Cancel". The
  setting "Confirm before removing an image" switches the question off.
- **CONTAINERS-065** (stage 2) — **Prune** (containers) removes every container that is stopped (public
  documentation). Rustide asks first (public documentation): title "Remove Stopped Containers"; text "Remove all
  containers that are not running? Their files and logs are deleted and cannot be brought back."; the list of the
  dialog names every container of the list whose state is `created`, `exited` or `dead` (QUESTION-013); a note says
  that the engine decides what it removes, which can differ when something changed since the list was read; buttons
  "Remove Stopped Containers" and "Cancel". The setting "Confirm before pruning containers" switches the question off.
- **CONTAINERS-066** (stage 2) — **Prune** (images) removes every image that has no name and that no container uses
  (public documentation: dangling images). Rustide asks first (public documentation): title "Remove Unused Images";
  text "Remove all images without a name that no container uses? This frees space on the disk. They cannot be brought
  back, only built again."; buttons "Remove Unused Images" and "Cancel". The setting "Confirm before pruning images"
  switches the question off.
- **CONTAINERS-067** (stage 2) — The client is told not to ask anything itself for Prune, since nobody could answer
  it (documentation of the client: its own question is skipped with `--force`).
- **CONTAINERS-068** (stage 2) — **Copy Full Tag** puts the selected image's whole name on the clipboard: host, name
  and tag as the client lists them, such as `registry.example.test/sample/web-shop:1.0`, and without a host for the
  default registry (inferred from the label). An image without a name gives its identifier (decision).
- **CONTAINERS-069** (stage 1) — **Collapse All** closes every group of the Containers list (observed for the button;
  inferred).
- **CONTAINERS-070** (stage 2) — **One action at a time.** Start, Stop, Remove and Prune run in the background, one
  after the other: while one runs, the others are disabled (CONTAINERS-052). Each has a number, which its command
  returns, and the window's state keeps the last twenty with how they ended, so that an agent can read the result
  (decision, as GITBASE-030). The status bar says what runs ("Stopping web-shop...") and how it ended ("Stopped
  web-shop.") (decision).
- **CONTAINERS-071** (stage 2) — **When an action fails**, the status bar says which one, such as "Could not stop
  web-shop.", and the state of the action keeps what the client wrote as its error, cleaned as CONTAINERS-113 says.
  The message of the client is passed through; Rustide adds no guess of its own (AGENTS.md rule 15). The lists are read
  again either way (CONTAINERS-012).

### Logs and Files

- **CONTAINERS-080** (stage 3) — **Logs** shows what the container wrote to its output and its error output, as the
  client's log command gives it (public documentation), in the font of the editor, one row for each line. Rustide asks
  for the last 1,000 lines with the time of each line, puts the two outputs into one order by that time, and shows the
  lines without the time (decision). It is read when the tab is shown for a container and when the tab's Refresh is
  run. Empty text: "This container has written no log."
- **CONTAINERS-081** (stage 3) — **Toolbar of Logs** (observed; public documentation for Clear, Refresh and Stream):
  Clear (`containers.clear-logs`) empties what is shown without changing the container's log; Refresh
  (`containers.refresh-logs`) reads it again; "Stream" (`containers.toggle-log-stream`), a button with text that is on
  or off.
- **CONTAINERS-082** (stage 3, after CONTAINERS-080) — **Stream.** While Stream is on and the container runs, new
  lines are added as the container writes them, and the view stays at the end while it is at the end. Stream is on at
  first; switching it off pauses, and switching it on again goes on where it stopped (public documentation). It is
  disabled for a container that does not run (observed). At most 10,000 lines are kept; the oldest go first (decision).
- **CONTAINERS-085** (stage 3, after Logs) — **Files** shows the folders and files inside a running container as a
  tree, and opens a file as a read-only document on a double click (public documentation). For a container that does
  not run it says "Start the container to see its files." (observed that there is a sentence; ours). Reading a
  container's files means running a program inside it; the round that builds this decides how (open question 5).

### Settings

- **CONTAINERS-090** (stage 2) — The settings of the page Container Tools > Containers Window (OPTCONT-003):

  | Label on the page | Setting | Default | What it does |
  |---|---|---|---|
  | Confirm before pruning containers | `containers.confirm-before-pruning-containers` | on | off: Prune of containers runs without its question (CONTAINERS-065) |
  | Confirm before pruning images | `containers.confirm-before-pruning-images` | on | the same for images (CONTAINERS-066) |
  | Confirm before removing a container | `containers.confirm-before-removing-a-container` | on | the same for Remove (CONTAINERS-063) |
  | Confirm before removing an image | `containers.confirm-before-removing-an-image` | on | the same for Remove of images (CONTAINERS-064) |
  | Confirm before running large number of images | — | — | not built: it belongs to Run, which is out of scope; the row is on the page in the not-implemented red |
  | Display string format to use in the Containers window | `containers.display-string-format` | empty | how a container's row is named (CONTAINERS-091) |
  | Group containers by the Compose project | `containers.group-by-compose-project` | on | CONTAINERS-021 |

  The defaults are those of the public documentation. The four questions protect the user, so their settings are for
  the user only (OPTIONS-081); the other two are harmless for agents (decision). The product's dialogs have a check box
  that switches their question off (public documentation); Rustide's question dialog has none, so the options page is
  the one place (decision).
- **CONTAINERS-091** (stage 2) — **Display string format.** While the setting is empty, or holds only spaces, a row
  is named as CONTAINERS-022 says. Otherwise the row shows the setting's text with `{ContainerName}` replaced by the
  container's name, `{ImageName}` by its image, `{ContainerID}` by the first twelve characters of its identifier and
  `{ProjectName}` by the name of its Compose project, or by nothing when it has none (public documentation for the four
  names; what `{ProjectName}` stands for is a decision until Rustide starts containers for projects). Everything else
  in the text stays as it is. The options window has no text box yet (OPTIONS-041), so until it has one the row is on
  the page in the not-implemented red and the setting is changed in the settings file (decision).
- **CONTAINERS-092** (stage 2) — A change of a setting shows at once: the list is named and grouped anew from what was
  read last, without asking the engine again (decision).

### Security: what AI agents may do

- **CONTAINERS-100** (stage 2) — **Permissions.** The feature registers three permissions of its own, in a group
  "Containers" of the page MCP > Dangerous Actions, all off by default (ADR 0006, MCPOPTIONS-020):

  | Permission | Setting | Covers |
  |---|---|---|
  | Run Containers | `mcp.allow-run-containers` | starting and stopping containers, making new ones from images, and downloading images. A container runs programs on this computer with whatever its image and its settings give it |
  | Remove Containers and Images | `mcp.allow-remove-containers-and-images` | removing containers and images, pruning both, and giving an image a name that another image had. Nothing brings them back |
  | Read Container Contents | `mcp.allow-read-container-contents` | reading the values of a container's environment, its description, its log and its files, which can hold passwords and lie outside the solution's folder |

  The texts below their check boxes and the words for their risks in the question of Enable All are in MCPOPTIONS-022
  and MCPOPTIONS-030. No command names Read Container Contents: it is needed for what agents read (CONTAINERS-103), and
  the feature says so when it registers it, so that the user can switch it on (MCPOPTIONS-025).

- **CONTAINERS-101** (stage 2) — **Every command that changes the engine names its permission when it is registered**,
  also while it is not implemented, so that it cannot become open by being built (ADR 0006, point 8):

  | Command | Needs |
  |---|---|
  | `containers.start`, `containers.stop`, `containers.run-image`, `containers.pull-image` | Run Containers |
  | `containers.remove`, `containers.prune`, `containers.remove-image`, `containers.prune-images`, `containers.tag-image` | Remove Containers and Images |
  | `containers.open-terminal`, `containers.run-image-interactive`, `containers.attach-to-process` | Run Programs, and Run Containers |

  Every other command of the feature is harmless: it shows the window, selects, reads from the engine or changes what
  the window shows. `containers.copy-full-tag` only writes to the clipboard.
- **CONTAINERS-102** (stage 2) — **Questions.** The questions of CONTAINERS-063 to CONTAINERS-066 are kinds of their
  own (`containers.remove-container`, `containers.remove-image`, `containers.prune-containers`,
  `containers.prune-images`), each with the answers `remove`, which needs Remove Containers and Images, and `cancel`,
  the default and the way out, which needs nothing (QUESTION-062). An agent that has the permission gets the question as
  the outcome of its command and can answer it; one that has not never gets that far, because its command does not run.
  Nothing is removed before the answer `remove` was given, whoever asked. The settings that switch the questions off
  cannot be changed by an agent (CONTAINERS-090).
- **CONTAINERS-103** (stage 2) — **What an agent reads.** The state `containers.window` gives what the left pane
  shows: the selected tabs, the toolbars, the groups and rows of the selected list with names, images, identifiers and
  states, the selection, and the actions with their outcomes. The state `containers.details` gives what the selected
  detail tab shows of the selected container or image: the labels, the ports, the volumes and the layers. It gives the
  following only while Read Container Contents is on: the values of the environment variables (their names are always
  given), the text of Details, which repeats the environment and the command line, the lines of the log, and the names
  and contents of files inside a container. While it is off, each of these is absent and the field `withheld` says so,
  with the sentence "Withheld from AI agents. The user can allow it with Read Container Contents in Tools > Options >
  MCP > Dangerous Actions." (decision, open question 2). No command of the feature puts withheld text anywhere else an
  agent could read, such as the clipboard or a document.
- **CONTAINERS-104** (stage 2) — **A command acts on what the list shows.** A command that takes a container or an
  image as an argument accepts an identifier or a name, looks it up in the list that was read last, and fails when it
  is not there or when two rows fit. The text of the argument itself is never handed to the client (decision).
- **CONTAINERS-105** (stage 1) — **What Rustide hands to the client** is checked first, whoever asked: a container is
  named by its identifier, which must be 12 to 64 characters of `0`-`9` and `a`-`f`; an image by its name, which must
  be at most 512 characters of letters, digits and `. _ - / : @`, beginning with a letter or digit. Anything else is
  refused with "The container engine named something in a way that Rustide does not pass on." and no program is
  started. So nothing that the engine printed can become an option of the client (decision).
- **CONTAINERS-106** (stage 1) — **No other way in.** The feature starts only the client that CONTAINERS-011 names,
  only with the commands this spec lists, and never with a folder, a file or an address that came from the engine or
  from an agent. It reads and writes no file itself.

### Security: what the client prints

- **CONTAINERS-110** (stage 1) — **Time limits.** A client that has not ended is ended by force, with everything it
  started, after: 30 seconds for a list, a description, a history or a log; 120 seconds for Start, Stop and Remove; 300
  seconds for Prune (decision). The window then says so (CONTAINERS-016) or the action fails with "The container
  engine's client did not answer in time, so Rustide ended it." Nothing waits longer than that for a client.
- **CONTAINERS-111** (stage 1) — **Size limits.** Rustide reads at most 16 MiB of a client's output and 64 KiB of its
  error output. A client that prints more is ended by force, and what was read is thrown away: a list or description
  that is cut off is not shown in part (decision). A log is not thrown away: reading stops at the limit and the last
  row says "The log is longer than Rustide reads." (decision).
- **CONTAINERS-112** (stage 1) — **Broken output.** Output that is not UTF-8 is read with each wrong byte replaced.
  A line of a list that is not a JSON object, or that lacks an identifier, is left out, and the rest is shown; when no
  line of a list that has lines can be used, the window says that it could not understand the output
  (CONTAINERS-016). A field of the wrong type counts as absent. JSON nested deeper than 64 levels is not read. Nothing
  in the output can make Rustide panic or stop reading later lists (decision).
- **CONTAINERS-113** (stage 1) — **Characters.** Before any text of the client is shown, given to an agent, put into a
  question, a status message or the log of Rustide, it is cleaned: terminal escape sequences are removed as a whole;
  every other control character is removed, except that a tab becomes a space and, in text of several lines, line
  breaks stay; the characters that turn the direction of text around (U+202A to U+202E and U+2066 to U+2069) are
  removed; and a text of one line is cut after 1,024 characters with "..." (a line of a log or of Details after 4,096).
  An error of the client is cut after 20 lines (decision).
- **CONTAINERS-114** (stage 1) — **Many rows.** A list shows at most 10,000 containers or images and says below them
  when there were more; a table of a detail tab at most 10,000 rows (decision). Lists are drawn row by row as they
  scroll, so their size does not slow the window (AGENTS.md rule 24). The states give rows in parts (CONTAINERS-121).
- **CONTAINERS-115** (stage 1) — **No client.** When neither program can be started, the window says so
  (CONTAINERS-016) and every action fails with the same sentence. Nothing is retried by itself.
- **CONTAINERS-116** (stage 1) — **No engine, or a client that fails.** A client that ends with an error code makes
  the read or the action fail, with its cleaned error text (CONTAINERS-016, CONTAINERS-071). Rustide does not try to
  find out why, and offers nothing that would start an engine.
- **CONTAINERS-117** (stage 1) — **A client that dies or is ended from outside** counts as one that failed. A client
  that prints nothing and never ends is covered by CONTAINERS-110.
- **CONTAINERS-118** (stage 1) — **Leaving.** When Rustide exits, and when a newer read replaces an older one, the
  clients that still run for reads are ended by force. An action that runs when Rustide exits is not ended: the client
  finishes it or the engine does (decision).
- **CONTAINERS-119** (stage 1) — **Nothing is trusted twice.** What a list said is checked again when it is used: an
  identifier from a list is checked as CONTAINERS-105 says before each program that gets it, and a description is
  matched to the container or image it was asked for by its request number, not by what it says about itself.

### Automation

- **CONTAINERS-120** (stage 1) — **Commands.** Besides those of the toolbars: `containers.show-containers` and
  `containers.show-images` select a list tab; `containers.show-environment`, `containers.show-labels`,
  `containers.show-ports`, `containers.show-volumes`, `containers.show-files`, `containers.show-logs`,
  `containers.show-details` and `containers.show-layers` select a detail tab and fail for a list that does not have it;
  `containers.select-container` and `containers.select-image` select a row by the argument `container` or `image`
  (CONTAINERS-104); `containers.toggle-group` opens or closes the group named by the argument `group`. The commands of
  CONTAINERS-061 to CONTAINERS-064 and CONTAINERS-068 take the same optional argument and act on the selected row
  without it. All of them work without a window (AGENTS.md rule 22).
- **CONTAINERS-121** (stage 1) — **State.** `containers.window` and `containers.details` hold what CONTAINERS-103
  lists, and each says whether its content was read, is being read, or why it could not be read, in the words of
  CONTAINERS-016. Both are long states (LONGSTATE-001): the list of the first is the rows of the selected list, as the
  tree shows them from top to bottom; that of the second is the rows of the selected detail tab. An agent reads them
  after a command that started a read or an action to see how it went; nothing blocks while it reads (AGENTS.md rule
  63).
- **CONTAINERS-122** (stage 1) — Controls of what is out of scope are drawn in the not-implemented red and their
  commands return that they are not implemented (NOTDONE-005, AGENTS.md rule 30).

### Glyphs

- **CONTAINERS-130** (stage 1) — Our own drawings (AGENTS.md rule 16), in the style and the palette of Rustide's other
  glyphs (THEMEDARK-010, THEMEDARK-029 to THEMEDARK-034). Drawn for this window: the window's glyph (three blue boxes
  stacked in a light gray frame); a container that runs (a green disc with a triangle cut out), one that is stopped (a
  red disc with a square cut out) and one that is paused (a gold disc with two bars cut out); a group of containers (a
  blue box in front of the outline of another); a registry (two light gray units, one above the other, each with a
  blue light); Attach to Process (a blue arrow into a light gray frame); Prune (scissors); Run Interactive (a green
  triangle above a cursor line). The others are glyphs Rustide has already: Start, Stop, Remove, Open Terminal Window,
  Pull, Tag, which is also the glyph of an image's row, Copy Full Tag, Clear, the filter, Refresh and Collapse All.

## Measurements

| Element | Value | How measured |
|---|---|---|
| Left pane | 238 px wide, then a line of 1 px (THEMEDARK-500) | pixel run in capture 2026-12-22-20-36-10 |
| Tab of a tab strip in a tool window | 23 px high with its frame; text 6 px from the frame at each side; frame of 1 px #999999 around the selected tab; text #FAFAFA selected, #B2B2B2 otherwise (THEMEDARK-501 to THEMEDARK-503) | pixel runs and the brightest pixel of the glyphs in the same capture |
| Row of a list | as every tree: 19 px in the captures | pixel column in the same capture |
| Columns of Environment and Labels | Name 240 px, Value the rest | decision |
| Columns of Ports | 120 px each, Port Type the rest | decision |
| Columns of Volumes | Type 80 px, Source 280 px, Destination 280 px, Permissions 100 px, Driver the rest | decision |
| Columns of Layers | # 40 px, Size 80 px, Created By the rest between them | decision |
| Time limits | 30 s, 120 s, 300 s (CONTAINERS-110) | decision |
| Size limits | 16 MiB of output, 64 KiB of error output (CONTAINERS-111) | decision |
| Lengths | 1,024 characters for a text of one line, 4,096 for a line of a log or of Details, 20 lines of an error (CONTAINERS-113) | decision |
| Rows | 10,000 in a list or a table, 1,000 lines of a log asked for (CONTAINERS-114, CONTAINERS-080) | decision |

## Edge cases

- The window is shown while no engine runs: the list says so; Refresh after the engine was started lists.
- A container is removed outside Rustide between a read and Start: the client fails, its message is shown, and the list
  is read again.
- A container's name or an image's name holds escape sequences, line breaks or text that reads from right to left: the
  row shows the cleaned name, and commands act on the identifier, not on the name.
- Two containers with the same image and name text after cleaning: both rows are there; a command that names them by
  that text fails as ambiguous (CONTAINERS-104), and their identifiers still tell them apart.
- A container without a name in the listing: its row shows the first twelve characters of its identifier in the
  brackets.
- A Compose project label with an empty value: the container stands in "Other Containers".
- A label named `com.docker.compose.project` on a container that Compose did not make: it is grouped all the same; the
  label is all Rustide knows.
- The selected container disappears while its details are read: the answer is dropped (CONTAINERS-014).
- An image with the same name under two registries: two rows in two groups.
- A question is open and the list is read again: the question still names what it was asked about; the answer `remove`
  acts on that identifier.
- Remove is answered after the container is gone: the client fails and its message is shown.
- The setting file holds a display format with an unknown name in braces: it stays as text.
- An agent selects the Environment tab without Read Container Contents: the names of the variables are given, the
  values are not, and the window on the screen still shows both to the user.

## Out of scope

- **Open Terminal Window, Run Interactive**: Rustide has no terminal yet.
- **Attach to Process**: the debugger cannot attach to a process in a container yet.
- **Run, Pull, Tag**: Run needs choices that no source shows (ports, names, what "more than 10 at a time" counts), Pull
  needs progress and cancelling of a download of unknown length, and Tag needs a dialog for the new name that was not
  captured. Their buttons are there, in the not-implemented red, and their commands name their permissions already
  (CONTAINERS-101).
- **Show Only Solution Containers** and the group "Solution Containers": Rustide starts no containers for projects yet
  (open question 3).
- **Selecting several rows**, and the questions before starting or removing more than ten at once: the shared tree
  selects one row.
- **Following the engine** between reads, as the product's list does.
- **Moving the divider** between the two panes; folding and colors in Details; links for well-known ports.
- **Logs of several Compose containers in one view**, and the third button of the Logs toolbar and the four buttons of
  the Files toolbar, whose purpose no source names.
- **Pausing and resuming** a container: the product's toolbar has no button for it.
- **Installing or starting an engine**, signing in to a registry, pushing images, and everything that belongs to one
  vendor's cloud or registry.
- **A check box in the questions** that switches them off (CONTAINERS-090).

## Open questions

1. **Which client** (CONTAINERS-011). Built: `docker` first, then `podman`, by name, with no setting. The formats were
   checked against the documentation of the first one only; what the second one prints is read by the same tolerant
   reader (CONTAINERS-112) and has to be tried with the operator. Should the choice of the runtime of OPTCONT-001 come
   with this window or with its own page?
2. **What an agent reads** (CONTAINERS-103). Built: names, images, states, ports, volumes and labels are given;
   environment values, Details, logs and files need Read Container Contents. ADR 0006 says in point 6 that permissions
   do not limit what agents read, and MCPOPTIONS-026 that no feature adds a limit of its own; this is the first state
   that withholds something, as MCPOPTIONS-060 does for the clipboard by having no state at all. Is a permission for
   reading wanted, or should these be withheld from agents always, or given always? Because no command names the
   permission, the page of the dangerous actions counts it as needed for what agents read (MCPOPTIONS-025), which is a
   rule this spec added. Labels and volume paths can hold private text as well and are given.
3. **Solution containers** (CONTAINERS-021, CONTAINERS-050). Built: every container is in a Compose group or in "Other
   Containers", the filter is always "Show All Containers", and "Show Only Solution Containers" is red. What should
   count as a container of the solution before Rustide starts containers itself: those of a Compose project whose file
   lies in the solution's folder?
4. **Removing a running container** (CONTAINERS-063). Built: Remove stops it by force after the question. Should
   Rustide stop it gently first?
5. **Files** (CONTAINERS-085). Listing files runs a program inside the container, and opening one copies it out. Which
   permission should that need for the user's own containers, and where may the copy be kept?
6. **Following the engine.** Should the lists follow the engine's events, which needs a client that runs as long as
   the window is shown?
