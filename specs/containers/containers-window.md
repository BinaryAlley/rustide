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
`container logs`, `container prune`, `image prune` and `version`, which describe version 28.5 of the client), the page
on the templates of `--format` (https://docs.docker.com/engine/cli/formatting/), the client's source of that version for
how a listing prints the labels (https://github.com/docker/cli, `cli/command/formatter/container.go` and
`templates/templates.go`, Apache-2.0) and the engine API definition of the same version
(https://github.com/moby/moby, `api/swagger.yaml`, Apache-2.0) for what the client takes and prints;
https://docs.podman.io/en/latest/markdown/podman-ps.1.html for the listing of the second client;
https://doc.rust-lang.org/std/process/ (the pages of the module and of `Command`) for how a program is found and
started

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
  put into a command line of a shell. Rustide links no library of an engine and opens no connection to one. The one
  case in which a shell stands between Rustide and the client is that of CONTAINERS-018.
- **CONTAINERS-011** (stage 1) — **Which client** (decision, open question 1). Rustide looks for a program named
  `docker`, then for one named `podman`, where the operating system looks for programs, each time it reads; the first
  one that can be started is used. One that is installed while Rustide runs is therefore found by the next Refresh.
  There is no setting for it yet (the catalog names a choice of the runtime with "Auto" for newer versions, OPTCONT-001,
  which the round of that page decides). Rustide never installs, starts or configures an engine.
- **CONTAINERS-017** (stage 1) — **A client that the user names** (decision, open question 1). When the environment
  variable `RUSTIDE_CONTAINER_CLIENT` is set while Rustide starts, its value is the only program that Rustide tries as
  the client, as a path or as a name. `docker` and `podman` are then not looked for, also not when the named program
  cannot be started or the value is empty: the window then says that no client was found, and names the program that was
  tried in place of the two that were not (CONTAINERS-016, CONTAINERS-115). Of a path only the last part, the
  name of the program, stands there, for a person and an agent alike, because the folders of a path can hold a name that
  is nobody's business (decision, 2026-12-24). It is cleaned and cut as CONTAINERS-113 says for a text of one line; a
  value of which nothing is left then counts as an empty one. When the variable is not
  set, the lookup is that of CONTAINERS-011. The variable is read once, when
  Rustide starts, in the desktop program and in `rustide-cli` alike, and no command, setting or state changes what it
  said. The tests that start Rustide as a program set it to a program that does not exist, so that none of them can
  run the client that is installed on the computer.
- **CONTAINERS-018** (stage 1) — **What counts as the program** (documentation of Rust's standard library, which
  starts it). On Windows a program that is looked for by its name alone is a file with the ending `.exe`: a script
  `docker.cmd` or `docker.bat` in a folder of the path is not found as `docker`, and so is not the client. A file with
  another ending is started only when it is named with that ending, which only CONTAINERS-017 does. A `.cmd` or `.bat`
  file that is named so cannot run by itself: Windows runs it with its command interpreter, and the standard library
  writes each argument for that interpreter, in quotes where the argument needs them, and starts nothing when it cannot
  write one safely. So the client still gets the template of CONTAINERS-106 as one argument. Everything else that
  Rustide hands to a client is a fixed word of CONTAINERS-106, or an identifier or a name that CONTAINERS-105 has
  checked, which holds no character that means something to the interpreter. The standard library says that it may
  stop running such files one day; from then on a client has to be a program.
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
  rule 24). What the client printed is read there too, and the rows of a list are named, grouped and sorted in the
  background: when a list arrives, when a group is opened or closed, and when a setting of CONTAINERS-092 changes. The
  list keeps its rows until the new ones are there, and a list counts as `read` (CONTAINERS-121) only when it shows its
  rows. Rows that were made for a list, for closed groups or for settings that are no longer the current ones are
  dropped. A change of any other setting makes no rows anew (decision).
- **CONTAINERS-016** (stage 1) — **What the window says** in place of a list, in the dimmer gray of THEMEDARK-019, in
  our own words (decision):

  | State | Text |
  |---|---|
  | reading, nothing shown yet | "Reading from the container engine..." |
  | no client can be started | "No container engine client was found. Rustide looks for the programs docker and podman." |
  | the client that `RUSTIDE_CONTAINER_CLIENT` names cannot be started | "No container engine client was found. RUSTIDE_CONTAINER_CLIENT names the program my-client, and Rustide looks for no other." |
  | `RUSTIDE_CONTAINER_CLIENT` is set and empty | "No container engine client was found. RUSTIDE_CONTAINER_CLIENT is set but names no program, and Rustide looks for no other." |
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
  is on (CONTAINERS-090), the containers with that label stand in a group named after the label's value
  (CONTAINERS-026), one group for each value, sorted by name. All other containers, and all containers while the
  setting is off, stand in the group "Other Containers", which comes last (observed for the group; the Compose groups
  are public documentation, their order a decision). A project whose name begins with "Other Containers", whatever
  spaces stand before it, has " (Compose project)" behind its name as the name of its group, so that no project can look
  like the group of the other containers or be taken for it: the two are two groups in the list, in the state, in the
  selection and for the commands (decision). A group without containers is not shown. The group "Solution
  Containers" of the product is not there, because Rustide starts no containers for projects yet (public
  documentation; open question 3).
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
- **CONTAINERS-026** (stage 1) — **Where the project of a row comes from** (decision). The client prints the labels of
  a listed container as one text, `name=value` with commas between the labels, in which a comma or an equals sign
  inside a value looks like one between two labels (the client's source). Whoever can give a container a label could
  so make it look like a container of any Compose project. Rustide therefore does not read the project from that
  text, nor from anything else in the object of the line. It asks the client for the value of exactly the label
  `com.docker.compose.project`, which the client then prints as a JSON text of its own behind the object on each line
  (CONTAINERS-106). The group of a row comes from this value and from nothing else: no name and no value of another
  label can put a container into a Compose group, take it out of one or move it to another. A container whose label
  `app` has the value `x,com.docker.compose.project=evil` stands in "Other Containers", and a container with the two
  labels `app` with the value `x` and `com.docker.compose.project` with the value `evil` stands in the group "evil",
  although the client prints the same text of labels for both. What becomes of a line whose second value is missing
  or broken is in CONTAINERS-112.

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
  kept over reads by its identifier and its name. The client can list an image several times without a tag, once for
  each name that it was pulled under; these rows look the same, and each is a row of its own that can be selected. Of
  rows with the same identifier and the same name, the one at the same place among them stays selected; when there are
  fewer than that, nothing is (decision). The same holds for containers that are listed with the same identifier.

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
  are not sorted by a click and have no context menu (decision). Column widths at first are decisions (Measurements).

  The lines between the headings can be dragged, and the headings to another place (asked for by the operator,
  2026-12-24), as [../shell/list-columns.md](../shell/list-columns.md) says (LISTCOL-001 to LISTCOL-013). One setting,
  `containers.columns`, holds the widths and the order of all tables, so Environment and Labels, which have the same
  columns, share theirs (decision). The commands are `containers.move-column` and `containers.set-column-width`. They
  change what the setting holds whichever tab is shown, also on a tab without a table and before the window was ever
  shown, and start no read. A column cannot be moved before one of another table (decision).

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
  (AGENTS.md rule 30). "Once a list was read" means, for Prune and Collapse All, that their list is there, so not
  after a read that failed; for Refresh, that a read of the selected list was started at least once, so Refresh can
  read again after a read that failed. This comes before CONTAINERS-115: while no list could be read, also because
  there is no client, a command that names a container or an image fails in the words of CONTAINERS-104 and Prune
  with "The containers were not read from the container engine yet." or "The images were not read from the container
  engine yet." (decision).
- **CONTAINERS-053** (stage 2) — **Context menu of a container** (observed): Start, Stop, Open Terminal Window, Attach
  to Process, Remove, each with its glyph and enabled as in the toolbar. A right click selects the row first.
  **Context menu of an image** (public documentation names Remove; the rest is a decision): Copy Full Tag, Remove.
  A group has no context menu (decision). Shift+F10 and the menu key open the menu of the selected row (CTXMENU-010).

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
  web-shop.") (decision). A question of CONTAINERS-063 to CONTAINERS-066 can still be open when another action starts.
  The answer `remove` then fails with "Another action on the container engine is still running.", nothing is done, and
  the question stays open, so that the answer can be given again when that action has ended (QUESTION-070, decision).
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

  The defaults are those of the public documentation. OPTCONT-003 lists five settings that confirm something; this
  feature builds four of them, because the fifth asks before Run, which is out of scope and asks nothing yet. It gets
  its setting, for the user only like the others, in the round that builds Run. The four questions protect the user,
  so their settings are for the user only (OPTIONS-081); the other two only change what the list shows and are
  harmless for agents (decision). A page says that of a setting with the control that shows it (OPTIONS-070), and
  the display format has no control yet (CONTAINERS-091). So until it has one, `options.settings` gives it without a
  page and for the user only, like every setting that nothing was said about (OPTIONS-081). The
  product's dialogs have a check box that switches their question off (public documentation); Rustide's question
  dialog has none, so the options page is the one place (decision).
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
  | Read Container Contents | `mcp.allow-read-container-contents` | reading the values of a container's environment and labels, the paths of its mounts and volumes, what the layers of an image were created by, its description, its log and its files, which can hold passwords and lie outside the solution's folder |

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

  The permission is checked before the feature looks at an argument (MCPOPTIONS-040). An agent that lacks it gets the
  refusal of MCPOPTIONS-043 whatever it gave: a row of the list, something that is not in the list, or no argument at
  all. So a refusal tells it nothing about the list. Only an agent that has the permission gets the failures of
  CONTAINERS-104. What the MCP tools refuse before any command starts, such as an argument that the tool does not
  have, is theirs to say and is an error as well (decision).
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
  following only while Read Container Contents is on: the values of the environment variables and of the labels (their
  names are always given), the source and the destination of a volume (its type, permissions and driver are always given),
  what a layer was created by (its number and size are always given), which repeats commands and arguments of the build,
  the text of Details, which repeats the environment and the command line, the lines of the log, and the names
  and contents of files inside a container (decision, 2026-12-25, for labels, volumes and layers). While it is off, each of these is absent and the field `withheld` says so,
  with the sentence "Withheld from AI agents. The user can allow it with Read Container Contents in Tools > Options >
  MCP > Dangerous Actions." (operator, 2026-12-23; ADR 0006, point 6; open question 2). No command of the feature
  puts withheld text anywhere else an agent could read, such as the clipboard or a document.

  The permission counts at each read of the state, by what is in force at that moment, and no read of a state runs
  the client. `withheld` holds the sentence whenever a container or an image is selected and the selected tab is
  Environment, Labels, Volumes, Layers, Details, Logs or Files, whether its content was read, is being read or could not be read; in every
  other case it is null. On such a tab the field `clientError` is withheld too, because the client gives what a
  container wrote to its error output as error output of its own, so the error of a log that could not be read holds
  lines of the log; the sentence of CONTAINERS-016 that says how the read failed is still given (decision).

  A state is the same whoever reads it. Every read of a state comes through automation, which is how agents reach
  Rustide (ADR 0006, point 5), so only the permission decides and not who asks: a read that comes without the
  name of an agent gets no more than any other. The user reads the values in the window on the screen, which is drawn
  from what the client printed and not from the state, and which shows everything whatever the permission says
  (decision; part of open question 2).
- **CONTAINERS-104** (stage 2) — **A command acts on what the list shows.** A command that takes a container or an
  image as an argument accepts an identifier or a name, looks it up in the list that was read last, and fails when it
  is not there or when two rows fit. The text of the argument itself is never handed to the client (decision).

  An argument fits a row only when it is, character for character, the whole identifier of the row as the state gives
  it, or its whole name; for an image the name is the whole name with its tag, as the state gives it in `reference`.
  The beginning of an identifier, its first twelve characters, another letter case, and a name with a space before
  or after it fit no row. An empty argument fits no row either: a container or an image without a name is named by
  its identifier. A group is named by its whole name in the same way. The command fails with one of these sentences,
  in which the argument stands cleaned and cut as CONTAINERS-113 says for a text of one line (decision):

  | When | The command fails with |
  |---|---|
  | no container of the list fits the argument | "No container in the list has the identifier or the name web-sho." |
  | more than one container fits it | "More than one container in the list fits web-shop. Name it by its identifier." |
  | no image of the list fits the argument | "No image in the list has the identifier or the name sample/web-sho." |
  | more than one row of images fits it, as an identifier with two names does | "More than one image in the list fits sha256:0a1b... Name it by its whole name." (with the whole identifier) |
  | there is no argument and no container is selected | "No container is selected." |
  | there is no argument and no image is selected | "No image is selected." |
  | the selected list has no group of that name | "The list of containers has no group called shop." or "The list of images has no group called shop." |
  | a command that only selects a row, or opens and closes a group, got no argument | "The argument container is missing.", with the name of the argument |

  `containers.select-container` and `containers.select-image` also accept the identifier of a row, which no two rows of a
  list share: the identifier of the container or image, `#`, and the number of the row among the rows of the list with
  that identifier, from 1 on in the order in which the client listed them, such as `sha256:0a1b...#2`. It is looked at
  before the other two. A click selects with it, so it selects the row that was clicked, whatever else has its name or
  its identifier. The commands that act on the engine or copy do not accept it, because after the next read the number
  can belong to another row: they act on the selected row, or on one that its name or its identifier tells apart
  (decision).
- **CONTAINERS-105** (stage 1) — **What Rustide hands to the client** is checked first, whoever asked: a container is
  named by its identifier, which must be 12 to 64 characters of `0`-`9` and `a`-`f`; an image by its name, which must
  be at most 512 characters of letters, digits and `. _ - / : @`, beginning with a letter or digit. Anything else is
  refused with "The container engine named something in a way that Rustide does not pass on." and no program is
  started. So nothing that the engine printed can become an option of the client (decision).

  The check is on the identifier or the name exactly as the client printed it, before any cleaning. Letters and
  digits are those of ASCII: `a`-`z`, `A`-`Z` and `0`-`9`; a letter or a digit of another script is refused, and so
  are the capital letters `A`-`F` in an identifier, an identifier with `sha256:` in front, and a space anywhere. An
  image without a name is handed over by its identifier, which is checked as a name is. A row whose identifier or
  name fails the check is still listed, with its cleaned texts, so that the user sees that it is there; it can be
  selected, and nothing else can be done with it. The sentence then shows where the answer of the program would have
  shown: in place of the details of the selected row (CONTAINERS-016), with the status `failed`, and as the failure of
  Start, Stop or Remove in the command's outcome or in the status bar and the list of actions (CONTAINERS-071). An
  agent cannot get around the check with an argument, because an argument only chooses a row (CONTAINERS-104). Remove
  of such a row fails with the sentence before its question is asked: nobody is asked about what cannot be done. For
  an agent the missing permission still comes first (CONTAINERS-101).
- **CONTAINERS-106** (stage 1) — **No other way in.** The feature starts only the client that CONTAINERS-011 names,
  only with the commands this spec lists, and never with a folder, a file or an address that came from the engine or
  from an agent. It reads and writes no file itself.

  These are all the command lines that the feature runs, word for word. Each word is one argument of the program, and
  so is the whole template of the first line, although it holds spaces, braces, round brackets and backquotes: the
  client gets it as its sixth argument. `<id>` is the identifier of a container and `<name>` the name of an image, or
  its identifier when it has no name, each from the list and checked as CONTAINERS-105 says. No other word of a
  command line comes from the engine, from an agent or from a setting (the formats: documentation of the client,
  version 28.5):

  | For | Arguments of the client |
  |---|---|
  | the list of containers | `container` `ls` `--all` `--no-trunc` `--format` ``{{json .}} {{json (.Label `com.docker.compose.project`)}}`` |
  | the list of images | `image` `ls` `--no-trunc` `--format` `json` |
  | the description of a container | `container` `inspect` `<id>` |
  | the description of an image | `image` `inspect` `<name>` |
  | the layers of an image | `image` `history` `--no-trunc` `--format` `json` `<name>` |
  | the log of a container | `container` `logs` `--timestamps` `--tail` `1000` `<id>` |
  | Start | `container` `start` `<id>` |
  | Stop | `container` `stop` `<id>` |
  | Remove of a container that does not run | `container` `rm` `<id>` |
  | Remove of a container that runs | `container` `rm` `--force` `<id>` |
  | Remove of an image | `image` `rm` `<name>` |
  | Prune of containers | `container` `prune` `--force` |
  | Prune of images | `image` `prune` `--force` |

  With the template, the client prints for each container one line: the JSON object that `--format json` prints for
  it, a space, and the value of the label `com.docker.compose.project` as a JSON text, which is `""` for a container
  without that label (documentation of the client: `json` and `.Label` in a template; CONTAINERS-026). Whether
  `podman` prints the same for this template is not known (open question 1).

### Security: what the client prints

- **CONTAINERS-110** (stage 1) — **Time limits.** A client that has not ended is ended by force, with everything it
  started, after: 30 seconds for a list, a description, a history or a log; 120 seconds for Start, Stop and Remove; 300
  seconds for Prune (decision). The window then says so (CONTAINERS-016) or the action fails with "The container
  engine's client did not answer in time, so Rustide ended it." Nothing waits longer than that for a client. The time
  counts from when the client runs: how long the operating system takes to start it is not the client's time (decision).
- **CONTAINERS-111** (stage 1) — **Size limits.** Rustide reads at most 16 MiB of a client's output and 64 KiB of its
  error output. A client that prints more is ended by force, and what was read is thrown away: a list or description
  that is cut off is not shown in part (decision). A log is not thrown away: reading stops at the limit and the last
  row says "The log is longer than Rustide reads." (decision). The line at which reading stopped is not shown: of each
  of the two outputs, a last line that no line break ends is left out then, so that half a time never counts as a time
  and half a line never as a line.
- **CONTAINERS-112** (stage 1) — **Broken output.** Output that is not UTF-8 is read with each wrong byte replaced.
  A line of a list that is not a JSON object, or that lacks an identifier, is left out, and the rest is shown; when no
  line of a list that has lines can be used, the window says that it could not understand the output
  (CONTAINERS-016). A field of the wrong type counts as absent. JSON nested deeper than 64 levels is not read. Nothing
  in the output can make Rustide panic or stop reading later lists (decision).

  Every field that a row is read from is a text (documentation of the client): of a container `ID`, `Names`, `Image`
  and `State`, of an image `ID`, `Repository` and `Tag`. `Names` holds the names with commas between them, of which
  the first one counts. The identifier is read from `Id` when there is no `ID`, which is how a description spells
  it. A name that is given as a list, like any other field that is no text, is absent, and the row shows what
  CONTAINERS-022 or CONTAINERS-033 says for a container or an image without a name.

  An identifier that is empty, or empty once it is cleaned, counts as lacking. A line of the list of containers is an
  object and, behind it, the value of the Compose label as a JSON text (CONTAINERS-106). The object alone decides
  whether there is a row. The row has no project, and so stands in "Other Containers", when nothing follows the
  object, when what follows is not a JSON text (a number, a list, an object, a word, or a text that does not end),
  and when the text is empty or holds only spaces once it is cleaned. Nothing behind the second value is read: the
  row keeps the project that the second value gives, whatever follows it. The second value is kept to the same limits
  as a name: it counts toward the size of CONTAINERS-111, wrong bytes in it are replaced, and it is cleaned and cut
  as CONTAINERS-113 says for a text of one line. A client that prints all containers as one list of objects, without
  second values, gives rows without projects.

  A description is one object, or a list whose first entry is an object. An empty object is a description in which
  every field is absent: each table says that it has nothing to show, and Details shows the object as it was
  printed. Output that is empty, an empty list, a list whose first entry is no object, and everything else count as
  not understood (CONTAINERS-016).
- **CONTAINERS-113** (stage 1) — **Characters.** Before any text of the client is shown, given to an agent, put into a
  question, a status message or the log of Rustide, it is cleaned: terminal escape sequences are removed as a whole;
  every other control character is removed, except that a tab becomes a space and, in text of several lines, line
  breaks stay; the characters that turn the direction of text around (U+202A to U+202E and U+2066 to U+2069) are
  removed; and a text of one line is cut after 1,024 characters with "..." (a line of a log or of Details after 4,096).
  An error of the client is cut after 20 lines (decision).

  An escape sequence begins with the escape character U+001B and is, by what follows it (decision, after the control
  functions of ECMA-48):

  | After U+001B | Removed with it |
  |---|---|
  | `[` | a control sequence: every following character from `0` to `?`, then every following character from space to `/`, then one character from `@` to `~` when one is there |
  | `]`, `P`, `X`, `^` or `_` | a string: everything up to and with the bell U+0007, the string end U+009C, or another U+001B with the `\` behind it when there is one; or up to the end of the line when none of them comes |
  | a character from space to `/` | every following character from space to `/`, then one character from `0` to `~` when one is there |
  | any other character | that one character |
  | nothing | nothing more |

  U+009B stands for U+001B with `[` and is removed with the same control sequence. A control character is one of
  U+0000 to U+001F and U+007F to U+009F. Removed characters are not replaced by anything, also in a question: so the
  dialog of QUESTION-068, which shows such characters as U+FFFD, finds none of them in a text of the client. Other
  characters that cannot be seen stay, such as the soft hyphen U+00AD, the zero-width characters U+200B to U+200D and
  U+FEFF, and the marks U+200E, U+200F and U+061C: names in some scripts need them, and none of them turns the order
  of the letters around. Two names that differ only in such a character are different names and look alike; that is
  why a row has its identifier in the state and why an action is done to an identifier (CONTAINERS-104).
- **CONTAINERS-114** (stage 1) — **Many rows.** A list shows at most 10,000 containers or images and says below them
  when there were more; a table of a detail tab at most 10,000 rows (decision). Lists are drawn row by row as they
  scroll, so their size does not slow the window (AGENTS.md rule 24). The states give rows in parts (CONTAINERS-121).
  When a list had more, the sentence "The container engine listed more than Rustide shows." stands below its rows, and
  the state `containers.window` holds it in the field `notice`, which is null otherwise; `rowCount` counts the rows
  that are shown, groups included, not those that were left out. What the client printed behind the first row that is
  left out is not looked at any more (decision).

  When a table of a detail tab had more, "Rustide shows only the first 10,000 rows." stands below it, and for a log, of
  which the last lines are kept, "Rustide shows only the last 10,000 lines." The state `containers.details` holds that
  sentence in its field `notice`, which is null otherwise, also while the rows themselves are withheld (CONTAINERS-103).
  A log that is longer than Rustide reads says so in its last row (CONTAINERS-111) and needs no sentence below it for
  that (decision).
- **CONTAINERS-115** (stage 1) — **No client.** When no program that Rustide tries can be started, the window says so
  (CONTAINERS-016) and every action that gets as far as starting the client fails with the same sentence. A command
  that cannot run for another reason says that reason first (CONTAINERS-052). Nothing is retried by itself.
- **CONTAINERS-116** (stage 1) — **No engine, or a client that fails.** A client that ends with an error code makes
  the read or the action fail, with its cleaned error text (CONTAINERS-016, CONTAINERS-071). Rustide does not try to
  find out why, and offers nothing that would start an engine.
- **CONTAINERS-117** (stage 1) — **A client that dies or is ended from outside** counts as one that failed. A client
  that prints nothing and never ends is covered by CONTAINERS-110. On Windows a program that was ended from outside
  ends with an exit code like one that failed by itself, so there the two cannot be told apart, and need not be.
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
  (CONTAINERS-104); `containers.select-group` selects the group named by the argument `group` (CONTAINERS-024), and
  `containers.toggle-group` opens or closes it; both fail for a name that the selected list has no group of. The
  commands of CONTAINERS-061 to CONTAINERS-064 and CONTAINERS-068 take the argument `container` or `image` too, but
  can do without it: then they act on the selected row. `containers.move-column` and `containers.set-column-width`
  arrange the columns of the tables (CONTAINERS-046). All of them work without a window (AGENTS.md rule 22).
- **CONTAINERS-121** (stage 1) — **State.** `containers.window` and `containers.details` hold what CONTAINERS-103
  lists, the second also the columns of its table in the order shown and their widths (LISTCOL-012), and each says
  whether its content was read, is being read, or why it could not be read, in the words of CONTAINERS-016. Both are long states (LONGSTATE-001): the list of the first is the rows of the selected list, as the
  tree shows them from top to bottom; that of the second is the rows of the selected detail tab. An agent reads them
  after a command that started a read or an action to see how it went; nothing blocks while it reads (AGENTS.md rule
  63).

  The field `status` of each is `not-read`, `reading`, `read` or `failed`, and `message` holds the sentence that stands
  in place of the rows, or null. While a list that shows is read again, its status is `reading` and its rows are still
  those of the read before; `message` is null then, because the rows are there. So `reading` says only that an answer
  is on its way, and an agent that waits for the outcome of a read waits until the status is `read` or `failed`. The
  status is `reading` too from the moment a group is opened or closed or a setting of CONTAINERS-092 changes until the
  rows made for it show, so that nobody takes the rows of before for the new ones (decision, 2026-12-24).
  `clientError` holds what the client wrote as its error (CONTAINERS-016), or null. The field `operations` of
  `containers.window` lists the last twenty actions, the newest first, each with its `number`, its command as
  `action`, the name of what it acts on as `target`, its `state` (`running`, `done` or `failed`) and, when it failed,
  why as `message`. A row of a container or an image whose identifier another row of the list has too holds the
  identifier of the row (CONTAINERS-104) as `rowId`, and so does `selected` for such a row; the others have no such field.
  A command that started an action returns that number as its operation, so whoever ran it finds its
  action by the number. The answer to a question is given with the command of the shell, which returns no number
  (QUESTION-061): the action that the answer `remove` started is in `operations` when that command has returned,
  as the newest one. Who reads a state makes no difference to what it gives (CONTAINERS-103).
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
- A label whose value holds a comma and then the name of the Compose label with a value: the container stays where
  its own Compose label, or the lack of one, puts it (CONTAINERS-026).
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
   - **The listing of containers with `podman`** (CONTAINERS-106). The template of the listing was checked against the
     first client only. The documentation of `podman ps` says that `--format` takes "JSON or a Go template" and lists
     `.Label` with a label's name among the placeholders, but shows no `json` function in a template, and neither does
     the documentation of `podman inspect`. So it is not known whether `podman` prints the same line for this
     template, fails, or prints something else; no client was run to find out, and no second line was guessed. What
     Rustide does with each outcome is fixed all the same: a line without a second value gives a row without a
     project, lines that are no objects are left out, and a client that fails is said to have failed
     (CONTAINERS-112, CONTAINERS-116). It has to be tried with the operator before `podman` can count as supported.
   - **`RUSTIDE_CONTAINER_CLIENT`** (CONTAINERS-017) was added so that the tests which start Rustide as a program can
     never run the installed client. It is also a way for a user to name a client, which nothing else offers yet. Is
     the variable wanted as it is, under this name, beside the setting of OPTCONT-001 when that comes? While it names
     the client, the sentence for a client that cannot be started still says that Rustide looks for `docker` and
     `podman`, which it then does not.
   - **Scripts as clients** (CONTAINERS-018). A `docker.cmd` or `docker.bat` on the path is not found, because only
     `.exe` files are found by name. Should Rustide look for those endings itself?
2. **What an agent reads** (CONTAINERS-103). Names, images, states and ports are given;
   the values of the environment and of labels, the paths of volumes, what a layer was created by, Details, logs and
   files need Read Container Contents. This is the first state that withholds
   something, as MCPOPTIONS-060 does for the clipboard by having no state at all. Is a permission for reading wanted,
   or should these be withheld from agents always, or given always? *Answered (operator, 2026-12-23):* a permission.
   Whatever is sensitive is an option of the user for agents, off by default, and that holds for reading as it does
   for acting. ADR 0006 says so in point 6 since that day: content that can hold secrets and does not come from the
   folders an agent may use, such as the environment values, the details and the logs of a container, needs a
   permission for reading it, which only the user turns on. While it is off an agent gets none of that content and is
   told what is withheld and which permission it needs, and the window on the screen shows the user everything all the
   same. So Read Container Contents stands as built (CONTAINERS-100, CONTAINERS-103), and so does the rule that the
   page of the dangerous actions counts a permission as needed when it guards what agents read, although no command
   names it (MCPOPTIONS-025). The answer left three things open:
   - Labels and volume paths can hold private text as well. Do they count as sensitive content too? *Answered
     (2026-12-25):* yes, and so does what a layer was created by (CONTAINERS-103).
   - A state is the same whoever reads it, so the user's own tools that read states get no more than an agent while
     the permission is off (CONTAINERS-103); the other way would be to tell readers apart, which automation does not
     do for states today. Is that wanted?
   - When another Rustide switches the permission off, should a read of a state that withholds consult the settings file
     as a command does? *Answered (2026-12-24):* yes, every read of a state for an agent does (MCPOPTIONS-044).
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
