//! [`LayoutShell`]: a Rustide that keeps where its tool windows are in a folder, for the tests of what is there after a restart (DOCK-049 to DOCK-054).

use std::{collections::BTreeSet, fs, path::Path, time::Duration};

use gpui::{App, AppContext as _, Entity, TestAppContext};
use rustide_commands::{Command, CommandArguments, CommandError, CommandId, CommandOrigin, CommandOutcome};
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, CommandDispatcher, DOCK_TOOL_WINDOW, DefaultPlace, DockSide, DockingService, FloatingHost, GroupPlace, RegisteredToolWindow, StatusMessage,
    ToolWindowEntry, ToolWindowId, WindowLayout, register_docking_commands, register_tool_window, tool_window,
};
use serde_json::{Value, json};

use crate::docking::BlankToolWindow;

/// The name of the file.
pub(crate) const FILE: &str = "window-layout.json";

/// The name that a file gets which makes no sense.
pub(crate) const BROKEN_FILE: &str = "window-layout.broken.json";

/// Longer than it takes until a change is written.
const LONG_ENOUGH: Duration = Duration::from_secs(5);

/// A tool window of the tests.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Tool {
    /// Its identifier.
    pub(crate) id: ToolWindowId,
    /// The command that shows it.
    show: CommandId,
    /// Where it is at first.
    place: DefaultPlace,
    /// Whether it is closed until something shows it.
    is_closed_at_first: bool,
}

/// Docked at the right.
pub(crate) const EXPLORER: Tool = tool("explorer", "test.show-explorer", DefaultPlace::Edge(DockSide::Right));

/// The first tab below the documents.
pub(crate) const ERRORS: Tool = tool("errors", "test.show-errors", DefaultPlace::BelowDocuments(GroupPlace::new(100)));

/// The tab below the documents that is between the other two.
pub(crate) const COVERAGE: Tool = tool("coverage", "test.show-coverage", DefaultPlace::BelowDocuments(GroupPlace::new(150)));

/// The last tab below the documents.
pub(crate) const OUTPUT: Tool = tool("output", "test.show-output", DefaultPlace::BelowDocuments(GroupPlace::new(200)));

/// Floats, and is closed until somebody shows it.
pub(crate) const FINDER: Tool = tool("finder", "test.show-finder", DefaultPlace::Floating { width: 538, height: 569, dock_beside: EXPLORER.id });

/// Goes below the documents, and is closed until somebody shows it.
pub(crate) const RESULTS: Tool = Tool { is_closed_at_first: true, ..tool("results", "test.show-results", DefaultPlace::BelowDocuments(GroupPlace::new(300))) };

/// The tab behind the explorer.
pub(crate) const CHANGES: Tool = tool("changes", "test.show-changes", DefaultPlace::TabAfter(EXPLORER.id));

/// Docked at the left.
pub(crate) const HISTORY: Tool = tool("history", "test.show-history", DefaultPlace::Edge(DockSide::Left));

/// The tool windows of most tests.
pub(crate) const USUAL: [Tool; 4] = [EXPLORER, ERRORS, OUTPUT, FINDER];

/// Returns the tool window `id`, which the command `show` shows and which is at `place` at first.
const fn tool(id: &'static str, show: &'static str, place: DefaultPlace) -> Tool {
    Tool { id: ToolWindowId::new(id), show: CommandId::new(show), place, is_closed_at_first: false }
}

/// Where a tool window is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Place {
    /// Whether it is open.
    pub(crate) is_open: bool,
    /// Whether its group is hidden to a tab at the edge of the main window.
    pub(crate) is_auto_hidden: bool,
    /// The edge of the main window that it is at; `None` when it floats.
    pub(crate) side: Option<DockSide>,
    /// All tabs of its group.
    pub(crate) tabs: Vec<ToolWindowId>,
    /// The tab that its group shows.
    pub(crate) shown: Option<ToolWindowId>,
    /// The left and upper edge, the width and the height of the window that it floats in.
    pub(crate) bounds: Option<[String; 4]>,
}

/// One running Rustide with tool windows.
pub(crate) struct LayoutShell {
    /// The application.
    pub(crate) context: TestAppContext,
    /// The tool windows.
    pub(crate) docking: Entity<DockingService>,
}

impl LayoutShell {
    /// Starts Rustide with `tools` and the layout in `folder`, or with one that is kept nowhere. Nothing is read yet.
    ///
    /// # Errors
    ///
    /// Returns [`CommandError::DuplicateId`] when one of the commands is registered twice.
    pub(crate) fn start(folder: Option<&Path>, tools: &[Tool]) -> Result<Self, CommandError> {
        Self::start_on(FloatingHost::OwnWindow, folder, tools)
    }

    /// Does what [`LayoutShell::start`] does on a desktop where floating tool windows are in `host` (DOCK-070).
    ///
    /// # Errors
    ///
    /// Returns [`CommandError::DuplicateId`] when one of the commands is registered twice.
    pub(crate) fn start_on(host: FloatingHost, folder: Option<&Path>, tools: &[Tool]) -> Result<Self, CommandError> {
        let context = TestAppContext::single();
        let docking = context.update(|app| {
            app.set_global(ActiveTheme(Theme::dark()));
            app.set_global(StatusMessage::default());
            WindowLayout::start(app, folder.map(Path::to_path_buf));
            let docking = app.new(|_| DockingService::new(0.25).with_floating_host(host));
            register_docking_commands(app, &docking)?;
            for tool in tools {
                let view = app.new(|view_context| BlankToolWindow::new(view_context));
                let registered = tool_window(ToolWindowEntry::new(tool.id.as_str(), &view, app), tool.place);
                let registered = if tool.is_closed_at_first { RegisteredToolWindow::closed_at_first(registered) } else { registered };
                register_tool_window(app, &docking, tool.id, registered, Command::new(tool.show, tool.id.as_str()))?;
            }
            WindowLayout::follow(app, &docking);
            Ok(docking)
        })?;
        Ok(Self { context, docking })
    }

    /// Does what [`LayoutShell::start`] does, and lets the layout in `folder` be read.
    ///
    /// # Errors
    ///
    /// Returns [`CommandError::DuplicateId`] when one of the commands is registered twice.
    pub(crate) fn open(folder: &Path, tools: &[Tool]) -> Result<Self, CommandError> {
        let shell = Self::start(Some(folder), tools)?;
        shell.context.run_until_parked();
        Ok(shell)
    }

    /// Lets everything that waits happen, and enough time pass for changes to be written.
    pub(crate) fn settle(&self) {
        self.context.run_until_parked();
        self.pass(LONG_ENOUGH);
    }

    /// Lets `duration` pass.
    pub(crate) fn pass(&self, duration: Duration) {
        self.context.executor().advance_clock(duration);
        self.context.run_until_parked();
    }

    /// Runs `command` for `tool` with more `arguments`.
    pub(crate) fn run(&self, command: CommandId, tool: Tool, arguments: &[(&'static str, &str)]) -> CommandOutcome {
        let all = arguments.iter().fold(CommandArguments::default().with("toolWindow", tool.id.as_str()), |all, (name, value)| all.with(*name, *value));
        self.run_with(command, &all)
    }

    /// Runs `command` without arguments.
    pub(crate) fn run_alone(&self, command: CommandId) -> CommandOutcome {
        self.run_with(command, &CommandArguments::default())
    }

    /// Runs `command` with exactly `arguments`.
    pub(crate) fn run_with(&self, command: CommandId, arguments: &CommandArguments) -> CommandOutcome {
        let outcome = self.context.update(|app| CommandDispatcher::run(command, arguments, app));
        self.context.run_until_parked();
        outcome
    }

    /// Runs `command` for `tool` on behalf of an agent that has no permission at all.
    pub(crate) fn run_as_agent(&self, command: CommandId, tool: Tool) -> CommandOutcome {
        let arguments = CommandArguments::default().with("toolWindow", tool.id.as_str());
        let run = |app: &mut App| CommandDispatcher::run(command, &arguments, app);
        self.context.update(|app| CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), BTreeSet::new(), run))
    }

    /// Docks `tool` as the last tab of the group of `neighbor`, where it is the one in front.
    pub(crate) fn dock_beside(&self, tool: Tool, neighbor: Tool) -> CommandOutcome {
        let group = self.context.read(|app| self.docking.read(app).layout().group_of(neighbor.id).map_or(0, |group| group.id.0));
        self.run(DOCK_TOOL_WINDOW, tool, &[("target", &format!("group:{group}:center"))])
    }

    /// Returns where `tool` is, or `None` when the layout does not know it.
    pub(crate) fn place_of(&self, tool: Tool) -> Option<Place> {
        self.context.read(|app| {
            let layout = self.docking.read(app).layout();
            let group = layout.group_of(tool.id)?;
            let floating = layout.floating().iter().find(|floating| floating.group.id == group.id);
            let bounds = floating.map(|found| [found.bounds.x, found.bounds.y, found.bounds.width, found.bounds.height].map(|length| length.to_string()));
            Some(Place {
                is_open: layout.is_open(tool.id),
                is_auto_hidden: layout.is_auto_hidden(tool.id),
                side: floating.is_none().then(|| layout.auto_hide_side(group.id)),
                tabs: group.windows.clone(),
                shown: layout.shown_window(group),
                bounds,
            })
        })
    }

    /// Returns the whole layout without what is only good for one run, such as the numbers of groups.
    pub(crate) fn layout(&self) -> Value {
        let state = self.state();
        let closed = list(&state, "closed");
        let floating: Vec<Value> =
            list(&state, "floating").iter().map(|group| json!({ "group": lasting(&group["group"]), "bounds": group["bounds"] })).collect();
        json!({ "docked": state.get("docked").map(lasting), "floating": floating, "closed": closed })
    }

    /// Returns what can be seen of the docked layout: which panes there are, and how the room is shared among them.
    pub(crate) fn panes(&self) -> Option<Value> {
        self.state().get("docked").and_then(panes)
    }

    /// Returns the layout as automation shows it.
    fn state(&self) -> Value {
        self.context.read(|app| self.docking.read(app).layout().to_json())
    }
}

/// Returns the list called `name` in `value`.
fn list<'value>(value: &'value Value, name: &str) -> &'value [Value] {
    value.get(name).and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

/// Returns the shares of `weights`, as texts that do not show rounding.
fn shares(weights: &[f64]) -> Vec<String> {
    let total: f64 = weights.iter().sum();
    weights.iter().map(|weight| format!("{:.4}", weight / total)).collect()
}

/// Returns `node` of the docked layout, as automation shows it, without what is only good for one run.
fn lasting(node: &Value) -> Value {
    match node["kind"].as_str() {
        Some("group") => {
            json!({ "windows": node["windows"], "open": node["openWindows"], "shown": node["shownWindow"], "isAutoHidden": node["isAutoHidden"] })
        }
        Some("split") => {
            let children = list(node, "children");
            let weights: Vec<f64> = children.iter().map(|child| child["weight"].as_f64().unwrap_or_default()).collect();
            let nodes: Vec<Value> = children.iter().map(|child| lasting(&child["node"])).collect();
            json!({ "axis": node["axis"], "shares": shares(&weights), "children": nodes })
        }
        Some(_) | None => json!("documents"),
    }
}

/// Returns the panes that can be seen in `node` of the docked layout, as automation shows it, or `None` when there are none.
fn panes(node: &Value) -> Option<Value> {
    match node["kind"].as_str() {
        Some("group") => (node["isAutoHidden"] == json!(false) && !list(node, "openWindows").is_empty()).then(|| node["openWindows"].clone()),
        Some("split") => {
            let visible = |child: &Value| Some((child["weight"].as_f64().unwrap_or_default(), panes(&child["node"])?));
            let shown: Vec<(f64, Value)> = list(node, "children").iter().filter_map(visible).collect();
            if let [(_, only)] = shown.as_slice() {
                return Some(only.clone());
            }
            let weights: Vec<f64> = shown.iter().map(|(weight, _)| *weight).collect();
            let nodes: Vec<Value> = shown.into_iter().map(|(_, pane)| pane).collect();
            (!nodes.is_empty()).then(|| json!({ "axis": node["axis"], "shares": shares(&weights), "children": nodes }))
        }
        Some(_) | None => Some(json!("documents")),
    }
}

/// Returns what the file in `folder` holds, or null when there is none or it is not JSON.
pub(crate) fn file_in(folder: &Path) -> Value {
    fs::read(folder.join(FILE)).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
}

/// Returns `value` without the monitors, which differ from run to run, and without the empty lists and the switches that are off, which say nothing.
pub(crate) fn telling(value: &Value) -> Value {
    match value {
        Value::Object(entries) => {
            let says_something = |name: &str, entry: &Value| name != "monitor" && *entry != json!([]) && *entry != json!(false);
            entries.iter().filter(|(name, entry)| says_something(name, entry)).map(|(name, entry)| (name.clone(), telling(entry))).collect()
        }
        Value::Array(entries) => entries.iter().map(telling).collect(),
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => value.clone(),
    }
}
