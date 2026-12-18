//! The session: the open solution, its projects as MSBuild evaluates them, and the language host that evaluates them and
//! answers the language services' requests.

mod error;
mod file_kind;
mod file_nesting;
mod host_connection;
mod host_launch_options;
mod host_session;
mod language_host_client;
mod language_host_event;
mod loaded_project;
mod navigation_history;
mod navigation_place;
mod node_id;
mod node_key;
mod node_kind;
mod pending_response;
mod project_kind;
mod project_tree_builder;
mod search_query;
mod searched_tree;
mod settings_file;
mod settings_lock;
mod sln_reader;
mod slnx_reader;
mod solution_entry;
mod solution_file;
mod solution_load;
mod solution_load_event;
mod solution_node;
mod solution_session;
mod solution_tree;
mod text_file;

#[cfg(any(test, feature = "fixtures"))]
#[path = "../tests/fixtures/fixtures.rs"]
pub mod fixtures;

pub use error::{SettingsFileError, TextFileError, WorkspaceError};
pub use file_kind::FileKind;
pub use host_connection::HostConnection;
pub use host_launch_options::HostLaunchOptions;
pub use language_host_client::LanguageHostClient;
pub use language_host_event::LanguageHostEvent;
pub use loaded_project::LoadedProject;
pub use navigation_history::NavigationHistory;
pub use navigation_place::NavigationPlace;
pub use node_id::NodeId;
pub use node_key::NodeKey;
pub use node_kind::{DependencyGroupKind, NodeKind};
pub use pending_response::PendingResponse;
pub use project_kind::ProjectKind;
pub use search_query::SearchQuery;
pub use searched_tree::SearchedTree;
pub use settings_file::SettingsFile;
pub use solution_entry::SolutionEntry;
pub use solution_file::SolutionFile;
pub use solution_load::SolutionLoad;
pub use solution_load_event::SolutionLoadEvent;
pub use solution_node::SolutionNode;
pub use solution_session::{ProjectState, SolutionSession};
pub use solution_tree::SolutionTree;
pub use text_file::TextFile;
