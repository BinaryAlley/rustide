//! The [`AgentFolders`] type.

use std::{collections::HashMap, sync::Arc};

use gpui::{App, Global};
use rustide_commands::AgentConnectionId;

use crate::{Evaluations, FolderPlace};

/// The folders whose files AI agents may use (MCPOPTIONS-059): those that were given to each agent when it connected, and the folder of the open solution,
/// which all may use. [`crate::FileAccess`] looks here when an agent wants a file.
///
/// Automation says once for each connection which folders its agent was given, with [`AgentFolders::give`]. They end with the connection
/// ([`crate::AgentConnections::end`]). What the agent started before can go on with the [`crate::FileAccess`] it took along, and whatever asks anew for the
/// agent may use the solution's folder only. [`crate::SolutionService`] says which solution is open.
#[derive(Debug, Default)]
pub struct AgentFolders {
    /// The folders given to the agent of each connection that was given some.
    given: HashMap<AgentConnectionId, Arc<[FolderPlace]>>,
    /// The folder of the open solution.
    solution: Option<Arc<FolderPlace>>,
}

impl Global for AgentFolders {}

impl AgentFolders {
    /// Gives `folders`, whose names were followed, to the agent of `connection`. A connection that was given folders before keeps those.
    pub fn give(app: &mut App, connection: AgentConnectionId, folders: Vec<FolderPlace>) {
        Evaluations::gate(app).add_agent_folders(folders.iter().map(|folder| folder.followed_path().unwrap_or_else(|| folder.path()).to_path_buf()));
        app.default_global::<Self>().given.entry(connection).or_insert_with(|| folders.into());
    }

    /// Takes back the folders that the agent of `connection` was given, when the connection has ended.
    pub(crate) fn take_back(app: &mut App, connection: AgentConnectionId) {
        app.default_global::<Self>().given.remove(&connection);
    }

    /// Makes `folder` the folder of the open solution, or takes the last one away.
    pub(crate) fn set_solution(app: &mut App, folder: Option<FolderPlace>) {
        app.default_global::<Self>().solution = folder.map(Arc::new);
    }

    /// Returns the folders that the agent of `connection` may use now. An agent without a connection was given none.
    pub(crate) fn of(app: &App, connection: Option<AgentConnectionId>) -> UsableFolders {
        app.try_global::<Self>().map_or_default(|folders| UsableFolders {
            given: connection.and_then(|id| folders.given.get(&id)).map_or_default(Arc::clone),
            solution: folders.solution.clone(),
        })
    }
}

/// The folders that one agent may use, as they were when somebody asked. It can go along to another thread.
#[derive(Debug, Clone, Default)]
pub(crate) struct UsableFolders {
    /// Those that the agent was given.
    given: Arc<[FolderPlace]>,
    /// The folder of the open solution.
    solution: Option<Arc<FolderPlace>>,
}

impl UsableFolders {
    /// Returns all of them.
    pub(crate) fn iter(&self) -> impl Iterator<Item = &FolderPlace> {
        self.given.iter().chain(self.solution.as_deref())
    }

    /// Returns the same given folders with the folder of the solution that is open now.
    pub(crate) fn renewed(&self, app: &App) -> Self {
        Self { given: Arc::clone(&self.given), solution: AgentFolders::of(app, None).solution }
    }

    /// Finds out where the name of the solution's folder leads when that is not known yet. This reads the disk. The places of the others, once found, stay as
    /// they are, so that nobody gets another folder by changing a link.
    pub(crate) fn follow(&self) -> Self {
        let solution = self.solution.as_ref().map(|folder| match folder.followed_path() {
            Some(_) => Arc::clone(folder),
            None => Arc::new(FolderPlace::clone(folder).follow()),
        });
        Self { given: Arc::clone(&self.given), solution }
    }
}

#[cfg(test)]
#[path = "../tests/unit/agent_folders.rs"]
mod tests;
