//! The command registry: every user action as a command with a stable id, and the menus that run them.

mod agent_access;
mod agent_connection_id;
mod agent_permission;
mod command;
mod command_arguments;
mod command_availability;
mod command_id;
mod command_origin;
mod command_outcome;
mod command_parameter;
mod command_registry;
mod error;
mod menu_command_row;
mod menu_item;
mod parameter_kind;
mod permission_need;
mod shortcut_keystrokes;

pub use agent_access::AgentAccess;
pub use agent_connection_id::AgentConnectionId;
pub use agent_permission::AgentPermission;
pub use command::Command;
pub use command_arguments::CommandArguments;
pub use command_availability::CommandAvailability;
pub use command_id::CommandId;
pub use command_origin::CommandOrigin;
pub use command_outcome::CommandOutcome;
pub use command_parameter::CommandParameter;
pub use command_registry::CommandRegistry;
pub use error::CommandError;
pub use menu_command_row::MenuCommandRow;
pub use menu_item::MenuItem;
pub use parameter_kind::ParameterKind;
pub use permission_need::PermissionNeed;
pub use shortcut_keystrokes::shortcut_keystrokes;
