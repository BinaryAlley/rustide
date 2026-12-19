//! What belongs to the section MCP of the options window besides its pages: the commands, the question of Enable All, the states and the icon in the status bar
//! (specs/options/mcp-page.md). No agent can run one of the commands or answer the question (ADR 0006, point 7).

use std::rc::Rc;

use gpui::App;
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandId};

use crate::{
    AgentAcceptance, AgentConnections, AgentPermissionEntry, AgentPermissions, CommandDispatcher, GroupPlace, Question, QuestionAnswer, QuestionItem,
    QuestionKind, QuestionService, RegistrationError, SettingsRegistry, StateRegistry, StatusBarGroup, StatusBarItem, StatusBarSide,
    agent_permissions::MCP_ENABLED,
    mcp_pages::{GENERAL_PAGE, register_mcp_pages},
    options_window::OptionsWindow,
    register_status_bar_group,
};

/// Ticks every permission on the page Dangerous Actions, once the user has confirmed it.
pub(crate) const ENABLE_ALL_PERMISSIONS: CommandId = CommandId::new("mcp.enable-all-permissions");

/// Unticks every permission on the page Dangerous Actions.
pub(crate) const DISABLE_ALL_PERMISSIONS: CommandId = CommandId::new("mcp.disable-all-permissions");

/// Opens the options window at the page General of the section.
const SHOW_MCP_OPTIONS: CommandId = CommandId::new("mcp.show-options");

/// Opens the user manual where it says what agents can do. It is not written yet (MCPOPTIONS-036).
pub(crate) const SHOW_AGENT_RISKS: CommandId = CommandId::new("help.show-agent-risks");

/// Why no agent can use the section (MCPOPTIONS-053).
const USER_ONLY_REASON: &str = "Only the user can change what AI agents may do, in Tools > Options > MCP.";

/// The access of agents to the commands of the section.
const USER_ONLY: AgentAccess = AgentAccess::UserOnly { reason: USER_ONLY_REASON };

/// The answer that ticks the boxes.
const ENABLE_ALL: &str = "enable-all";

/// The answer that does nothing.
const CANCEL: &str = "cancel";

/// Whether all permissions are ticked (MCPOPTIONS-030).
const ENABLE_ALL_QUESTION: QuestionKind = QuestionKind {
    id: "mcp.enable-all-permissions",
    description: "Whether AI agents may do everything dangerous without asking.",
    answers: &[
        QuestionAnswer { id: ENABLE_ALL, permissions: &[], is_default: false, is_way_out: false },
        QuestionAnswer { id: CANCEL, permissions: &[], is_default: true, is_way_out: true },
    ],
    user_only: Some(USER_ONLY_REASON),
};

/// Registers the section MCP: its pages, commands, question and states, and the icon that shows while agents can connect.
///
/// # Errors
///
/// Returns why something could not be registered, which means that this was called twice.
pub fn register_mcp(app: &mut App) -> Result<(), RegistrationError> {
    QuestionService::register(app, ENABLE_ALL_QUESTION)?;
    register_commands(app)?;
    register_states(app).map_err(|id| RegistrationError::DuplicateState { id })?;
    app.observe_global::<SettingsRegistry>(|settings_app| {
        let is_on = AgentPermissions::is_mcp_on(settings_app);
        SettingsRegistry::watch_file_for_agents(settings_app, is_on);
    })
    .detach();
    let items = Rc::new(status_bar_items);
    // It stands left of the notifications bell, and everything else further left (MCPOPTIONS-016).
    register_status_bar_group(app, StatusBarGroup { id: "mcp.agents", side: StatusBarSide::Right, place: GroupPlace::new(900), items })?;
    register_mcp_pages(app)
}

/// Registers the commands of the section.
///
/// # Errors
///
/// Returns why a command could not be registered.
fn register_commands(app: &mut App) -> Result<(), RegistrationError> {
    let user_only = |id: CommandId, label: &'static str| Command::new(id, label).with_agent_access(USER_ONLY);
    let enable = Rc::new(|_: &CommandArguments, handler_app: &mut App| ask_to_enable_all(handler_app));
    CommandDispatcher::register(app, user_only(ENABLE_ALL_PERMISSIONS, "Enable All"), Some(enable))?;
    CommandDispatcher::set_enablement(app, ENABLE_ALL_PERMISSIONS, Rc::new(|enabled_app| would_change(enabled_app, true)));
    let disable = Rc::new(|_: &CommandArguments, handler_app: &mut App| {
        check_would_change(handler_app, false)?;
        OptionsWindow::tick_permissions(handler_app, false);
        Ok(())
    });
    CommandDispatcher::register(app, user_only(DISABLE_ALL_PERMISSIONS, "Disable All"), Some(disable))?;
    CommandDispatcher::set_enablement(app, DISABLE_ALL_PERMISSIONS, Rc::new(|enabled_app| would_change(enabled_app, false)));
    let show = Rc::new(|_: &CommandArguments, handler_app: &mut App| OptionsWindow::open(handler_app, Some(GENERAL_PAGE)));
    CommandDispatcher::register(app, user_only(SHOW_MCP_OPTIONS, "MCP Options...").with_icon("mcp"), Some(show))?;
    CommandDispatcher::register_placeholder(app, Command::new(SHOW_AGENT_RISKS, "Risks of AI Agents"))?;
    Ok(())
}

/// Registers the states of the section.
///
/// # Errors
///
/// Returns the identifier of a state that is already registered.
fn register_states(app: &mut App) -> Result<(), &'static str> {
    StateRegistry::register(
        app,
        "mcp.permissions",
        "What the user allows AI agents: each permission with its name, its group, what it covers, whether it is on now, and whether any command that works needs it. Only the user can change this, in the Options window.",
        Rc::new(AgentPermissions::state),
    )?;
    StateRegistry::register(app, "mcp.connections", "How many AI agents are connected to this Rustide.", Rc::new(AgentConnections::state))
}

/// Returns whether ticking all permissions in the options window, or unticking them unless `is_on`, would change a box.
fn would_change(app: &App, is_on: bool) -> bool {
    let needed = AgentPermissions::needed_names(app);
    let mut entries = AgentPermissions::entries(app).iter().filter(|entry| needed.contains(entry.permission.name));
    OptionsWindow::is_open(app) && OptionsWindow::is_ticked(app, MCP_ENABLED.name) && entries.any(|entry| OptionsWindow::is_ticked(app, entry.setting) != is_on)
}

/// Checks what [`would_change`] returns, for a command that also runs while its button is not there.
///
/// # Errors
///
/// Returns that nothing would change.
fn check_would_change(app: &App, is_on: bool) -> Result<(), String> {
    if would_change(app, is_on) { Ok(()) } else { Err("The Options window has no permission to change now.".to_owned()) }
}

/// Asks whether agents may do everything, naming every risk, and ticks the boxes when the user wants it. Only OK in the options window puts it in force.
///
/// # Errors
///
/// Returns why nothing is asked.
fn ask_to_enable_all(app: &mut App) -> Result<(), String> {
    check_would_change(app, true)?;
    let needed = AgentPermissions::needed_names(app);
    let line = |entry: &AgentPermissionEntry| QuestionItem::new(entry.permission.name).with_detail(entry.risk);
    let question = Question {
        kind: ENABLE_ALL_QUESTION.id,
        origin: CommandDispatcher::origin(app),
        title: "Enable All Dangerous Actions".into(),
        text: "Do you want to let AI agents do all of this without asking you?".into(),
        items: AgentPermissions::entries(app).iter().filter(|entry| needed.contains(entry.permission.name)).map(line).collect(),
        note: Some("Nothing is switched on until you choose OK in the Options window.".into()),
        labels: vec![(ENABLE_ALL, "Enable All".into()), (CANCEL, "Cancel".into())],
    };
    let answered = |answer: &'static str, answer_app: &mut App| {
        // The window can have been closed meanwhile, or MCP can have been switched off by another Rustide.
        if answer == ENABLE_ALL && would_change(answer_app, true) {
            OptionsWindow::tick_permissions(answer_app, true);
        }
    };
    QuestionService::ask(app, question, answered).map(drop).map_err(|error| error.to_string())
}

/// Returns the icon in the status bar while agents can connect (MCPOPTIONS-016, MCPOPTIONS-017).
fn status_bar_items(app: &App) -> Vec<StatusBarItem> {
    if AgentConnections::acceptance(app) != AgentAcceptance::On {
        return Vec::new();
    }
    let item = StatusBarItem::from_icon("mcp")
        .with_id("mcp.agents")
        .with_command(SHOW_MCP_OPTIONS)
        .always_shown()
        .with_tooltip(|tooltip_app| tooltip(tooltip_app).into());
    vec![if AgentPermissions::names_on(app).is_empty() { item } else { item.with_warning_dot() }]
}

/// Returns the tooltip of the icon: that MCP is on, who is connected and what is allowed.
fn tooltip(app: &App) -> String {
    let on = AgentPermissions::names_on(app);
    let names: Vec<&str> = AgentPermissions::entries(app).iter().map(|entry| entry.permission.name).filter(|name| on.contains(name)).collect();
    let dangerous = if names.is_empty() { "Dangerous actions are off.".to_owned() } else { format!("Dangerous actions allowed: {}.", names.join(", ")) };
    format!("MCP is on: AI agents can work in Rustide.\n{}\n{dangerous}", AgentConnections::sentence(app))
}
