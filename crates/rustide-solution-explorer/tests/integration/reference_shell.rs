//! [`ReferenceShell`]: the shell with a solution on disk whose projects reference one another, for the tests of project references
//! (specs/solution-explorer/references.md).

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use gpui::App;
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_user_interface::{
    CommandDispatcher, StateRegistry,
    fixtures::{switch_agent_permissions_off, switch_agent_permissions_on, switch_mcp},
    register_shell_states,
};
use rustide_workspace::fixtures::SampleSolutionFolder;
use serde_json::Value;

use crate::file_shell::FileShell;

/// The command that opens the dialog, or adds the projects that it is given (REFS-051).
pub(crate) const ADD_PROJECT_REFERENCE: &str = "solution-explorer.add-project-reference";

/// The command that selects a row of the dialog.
pub(crate) const SELECT_REFERENCE: &str = "solution-explorer.select-reference";

/// The command that turns the check box of a row over.
pub(crate) const TOGGLE_REFERENCE: &str = "solution-explorer.toggle-reference";

/// The command of the dialog's search box.
pub(crate) const SEARCH_REFERENCES: &str = "solution-explorer.search-references";

/// The command of the dialog's OK.
pub(crate) const CONFIRM_REFERENCES: &str = "solution-explorer.confirm-references";

/// The command of the dialog's Cancel.
pub(crate) const CANCEL_REFERENCES: &str = "solution-explorer.cancel-references";

/// The command that removes a reference.
pub(crate) const REMOVE: &str = "solution-explorer.remove";

/// The command that selects a node of the tree.
pub(crate) const SELECT_NODE: &str = "solution-explorer.select-node";

/// The shell with the solution of [`FileShell`], in which the test says what the projects reference.
pub(crate) struct ReferenceShell {
    /// The shell and the files.
    pub(crate) files: FileShell,
}

impl ReferenceShell {
    /// Sets up the shell with `further` projects beside the three with files. `references` has a project and those that its file names, for each project whose
    /// file is not as [`FileShell`] has it. The other further projects reference nothing.
    ///
    /// # Errors
    ///
    /// Returns why the shell or the solution could not be set up.
    pub(crate) fn new(further: usize, references: &[(&str, &[&str])]) -> Result<Self, String> {
        let files = FileShell::loading(further)?;
        for project in (0..further).map(|number| format!("Further{number:04}")) {
            write_project(&files.files.project_path(&project), &project_text(&[])).map_err(|error| error.to_string())?;
        }
        for (project, referenced) in references {
            write_project(&files.files.project_path(project), &project_text(referenced)).map_err(|error| error.to_string())?;
        }
        files.files.finish_everything();
        files.shell.context.run_until_parked();
        Ok(Self { files })
    }

    /// Sets up the shell with the projects that the solution file lists as `elements`, of which the three with files are loaded.
    ///
    /// # Errors
    ///
    /// Returns why the shell or the solution could not be set up.
    pub(crate) fn with_solution(elements: &str) -> Result<Self, String> {
        let files = FileShell::loading(0)?;
        fs::write(files.files.path("SampleSolution.slnx"), format!("<Solution>{elements}</Solution>")).map_err(|error| error.to_string())?;
        files.files.finish_everything();
        files.shell.context.run_until_parked();
        Ok(Self { files })
    }

    /// Sets up the shell with a solution of the projects that `prepare` returns, each by the path of its file, wherever it lies, with the projects that it
    /// references. `prepare` gets the folder of the solution, for links in it. The files of the projects are written, and the state of the status bar can be
    /// read.
    ///
    /// # Errors
    ///
    /// Returns why the shell or the solution could not be set up.
    pub(crate) fn with_projects(prepare: impl FnOnce(&SampleSolutionFolder) -> io::Result<Vec<(PathBuf, Vec<PathBuf>)>>) -> Result<Self, String> {
        let files = FileShell::loading(0)?;
        let projects = prepare(&files.files).map_err(|error| error.to_string())?;
        for (path, referenced) in &projects {
            let entries: Vec<String> = referenced.iter().map(|project| format!("<ProjectReference Include=\"{}\" />", project.to_string_lossy())).collect();
            let group = if entries.is_empty() { String::new() } else { format!("<ItemGroup>{}</ItemGroup>", entries.concat()) };
            write_project(path, &format!("<Project Sdk=\"Microsoft.NET.Sdk\">{group}</Project>\n")).map_err(|error| error.to_string())?;
        }
        let elements: Vec<String> = projects.iter().map(|(path, _)| format!("<Project Path=\"{}\" />", path.to_string_lossy())).collect();
        fs::write(files.files.path("SampleSolution.slnx"), format!("<Solution>{}</Solution>", elements.concat())).map_err(|error| error.to_string())?;
        files.files.finish_everything_with(&projects);
        files.shell.context.run_until_parked();
        let solution = files.shell.solution.clone();
        files.shell.context.update(|app| register_shell_states(app, &solution)).map_err(str::to_owned)?;
        Ok(Self { files })
    }

    /// Returns the full path of the file of `project`, as text.
    pub(crate) fn path(&self, project: &str) -> String {
        self.files.files.project_path(project).to_string_lossy().into_owned()
    }

    /// Returns the key of the reference of `project` to `referenced` in the tree.
    pub(crate) fn reference_key(&self, project: &str, referenced: &str) -> String {
        format!("{}/|dependencies/Projects/{referenced}", self.files.key(project))
    }

    /// Runs the command `id` with `pairs` as a person, and lets what it started finish.
    pub(crate) fn run(&self, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        self.files.shell.run(id, pairs)
    }

    /// Runs the command `id` with `pairs` as an agent without a connection, which may use the solution's folder only, and lets nothing else happen yet.
    pub(crate) fn start_as_an_agent(&self, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let arguments = pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value));
        let run = |app: &mut App| CommandDispatcher::run(CommandId::new(id), &arguments, app);
        self.files.shell.context.update(|app| CommandDispatcher::run_for(app, CommandOrigin::Agent(None), run))
    }

    /// Runs the command `id` with `pairs` as [`Self::start_as_an_agent`] does, and lets what it started finish.
    pub(crate) fn run_as_an_agent(&self, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let outcome = self.start_as_an_agent(id, pairs);
        self.files.shell.context.run_until_parked();
        outcome
    }

    /// Runs the command `id` with `pairs` as an agent without a connection, and lets what it started finish. Until then the user has MCP and the permissions
    /// `names` on, because what an agent has started is checked again when its turn comes (MCPOPTIONS-041).
    pub(crate) fn run_as_an_agent_with(&self, names: &[&'static str], id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        self.switch_on(names);
        let outcome = self.run_as_an_agent(id, pairs);
        self.switch_off(names);
        outcome
    }

    /// Switches MCP and the permissions `names` on, as the user does.
    pub(crate) fn switch_on(&self, names: &[&str]) {
        self.files.shell.context.update(|app| {
            switch_mcp(app, true);
            switch_agent_permissions_on(app, names);
        });
    }

    /// Switches the permissions `names` off, as the user does. MCP stays on.
    pub(crate) fn switch_off(&self, names: &[&str]) {
        self.files.shell.context.update(|app| switch_agent_permissions_off(app, names));
    }

    /// Adds references of `project` to `projects`, as an agent does it, but as a person.
    pub(crate) fn add(&self, project: &str, projects: &str) -> CommandOutcome {
        self.run(ADD_PROJECT_REFERENCE, &[("node", &self.files.key(project)), ("projects", projects)])
    }

    /// Opens the dialog for `project`.
    pub(crate) fn open(&self, project: &str) -> CommandOutcome {
        self.run(ADD_PROJECT_REFERENCE, &[("node", &self.files.key(project))])
    }

    /// Turns the check box of `project` in the dialog over.
    pub(crate) fn toggle(&self, project: &str) -> CommandOutcome {
        self.run(TOGGLE_REFERENCE, &[("project", &self.path(project))])
    }

    /// Returns the state of the dialog, `null` while it is closed.
    pub(crate) fn dialog(&self) -> Value {
        self.files.shell.context.read(|app| StateRegistry::read(app, "solution-explorer.references")).unwrap_or_default()
    }

    /// Returns the state of the dialog as an agent without a connection reads it.
    pub(crate) fn dialog_for_an_agent(&self) -> Value {
        self.state_for_an_agent("solution-explorer.references")
    }

    /// Returns the state `name` as an agent without a connection reads it.
    pub(crate) fn state_for_an_agent(&self, name: &str) -> Value {
        let read = |app: &mut App| StateRegistry::read(app, name).unwrap_or_default();
        self.files.shell.context.update(|app| CommandDispatcher::run_for(app, CommandOrigin::Agent(None), read))
    }

    /// Returns the rows of the dialog, one text for each: `x` or `-` for the check, `!` when it is disabled, and the name.
    pub(crate) fn rows(&self) -> Vec<String> {
        outline(&self.dialog())
    }

    /// Returns `name` of the row of `project` in the dialog.
    pub(crate) fn row_value(&self, project: &str, name: &str) -> Value {
        let dialog = self.dialog();
        let rows = dialog.get("rows").and_then(Value::as_array).cloned().unwrap_or_default();
        let row = rows.iter().find(|row| row.get("name").and_then(Value::as_str) == Some(project));
        row.and_then(|found| found.get(name)).cloned().unwrap_or_default()
    }

    /// Returns the text of the file of `project`.
    pub(crate) fn text(&self, project: &str) -> String {
        fs::read_to_string(self.files.files.project_path(project)).unwrap_or_default()
    }

    /// Returns the names under Dependencies > Projects of `project` in the tree, all of whose nodes are expanded for it.
    pub(crate) fn referenced(&self, project: &str) -> Vec<String> {
        self.run("solution-explorer.expand-all-descendants", &[("node", &self.files.key(project))]);
        let tree = self.files.shell.rows();
        let is_deeper = |row: &&String, than: usize| row.len() - row.trim_start().len() > than;
        let below = |rows: &[String], name: &str| -> Vec<String> {
            let Some(start) = rows.iter().position(|row| row.trim() == name) else { return Vec::new() };
            let depth = rows.get(start).map_or(0, |row| row.len() - row.trim_start().len());
            rows.iter().skip(start + 1).take_while(|row| is_deeper(row, depth)).cloned().collect()
        };
        below(&below(&below(&tree, project), "Dependencies"), "Projects").iter().map(|row| row.trim().to_owned()).collect()
    }

    /// Returns why the last operation failed, or an empty text.
    pub(crate) fn failure(&self) -> String {
        let operations = self.files.operations();
        let reason = operations.last().and_then(|operation| operation.pointer("/failures/0/reason")).and_then(Value::as_str);
        reason.unwrap_or_default().to_owned()
    }
}

/// Returns the rows of the dialog's state `dialog` as [`ReferenceShell::rows`] has them. A row whose name is withheld has a question mark for it.
pub(crate) fn outline(dialog: &Value) -> Vec<String> {
    let rows = dialog.get("rows").and_then(Value::as_array).cloned().unwrap_or_default();
    let is = |row: &Value, name: &str| row.get(name).and_then(Value::as_bool).unwrap_or_default();
    let line = |row: &Value| {
        let mark = if is(row, "isChecked") { "x" } else { "-" };
        let disabled = if is(row, "isEnabled") { "" } else { "!" };
        format!("{mark}{disabled} {}", row.get("name").and_then(Value::as_str).unwrap_or("?"))
    };
    rows.iter().map(line).collect()
}

/// Returns the text of a project file that references `projects`.
pub(crate) fn project_text(projects: &[&str]) -> String {
    let entries: Vec<String> = projects.iter().map(|name| format!("    <ProjectReference Include=\"..\\{name}\\{name}.csproj\" />\n")).collect();
    let group = if entries.is_empty() { String::new() } else { format!("  <ItemGroup>\n{}  </ItemGroup>\n", entries.concat()) };
    format!("<Project Sdk=\"Microsoft.NET.Sdk\">\n{group}</Project>\n")
}

/// Writes `text` as the project file at `path`, with its folder.
///
/// # Errors
///
/// Returns why it could not be written.
pub(crate) fn write_project(path: &Path, text: &str) -> io::Result<()> {
    path.parent().map_or(Ok(()), fs::create_dir_all)?;
    fs::write(path, text)
}

/// Returns the message of an `outcome` that failed, or an empty text.
pub(crate) fn failed_message(outcome: &CommandOutcome) -> &str {
    match outcome {
        CommandOutcome::Failed { message } => message,
        CommandOutcome::Completed
        | CommandOutcome::Started { .. }
        | CommandOutcome::Asked { .. }
        | CommandOutcome::NotImplemented { .. }
        | CommandOutcome::Unknown => "",
    }
}
