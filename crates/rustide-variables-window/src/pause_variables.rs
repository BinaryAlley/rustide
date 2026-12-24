//! The [`PauseVariables`] type.

use std::{collections::HashMap, sync::Arc};

use rustide_debug_adapter::DebuggedVariable;

use crate::{
    member_list::{MemberList, PART},
    node_numbers::{NodeId, NodeNumbers},
};

/// What is known of the variables of one frame at one pause.
#[derive(Debug, Default)]
pub(crate) struct PauseVariables {
    /// Every variable and member that was fetched.
    nodes: HashMap<NodeId, Arc<DebuggedVariable>>,
    /// The members of each value that was opened, and the variables of the frame for `None`.
    lists: HashMap<Option<NodeId>, MemberList>,
}

impl PauseVariables {
    /// Returns the variable or member `id`.
    pub(crate) fn node(&self, id: NodeId) -> Option<&Arc<DebuggedVariable>> {
        self.nodes.get(&id)
    }

    /// Returns the members of `owner`, or the variables of the frame for `None`, once they were asked for.
    pub(crate) fn list(&self, owner: Option<NodeId>) -> Option<&MemberList> {
        self.lists.get(&owner)
    }

    /// Returns whether the debugger has listed the variables of the frame, or refused to.
    pub(crate) fn has_answer(&self) -> bool {
        self.list(None).is_some_and(|list| list.is_listed || list.failure.is_some())
    }

    /// Returns whether the debugger is asked for anything.
    pub(crate) fn is_fetching(&self) -> bool {
        self.lists.values().any(|list| list.is_asked)
    }

    /// Notes that the debugger is asked for members of `owner`.
    pub(crate) fn ask(&mut self, owner: Option<NodeId>) {
        self.lists.entry(owner).or_default().is_asked = true;
    }

    /// Forgets the members of `owner` if the debugger refused to list them, so that it is asked again.
    pub(crate) fn forget_failure(&mut self, owner: NodeId) {
        if self.list(Some(owner)).is_some_and(|list| list.failure.is_some()) {
            self.lists.remove(&Some(owner));
        }
    }

    /// Keeps `reason` as why the debugger did not list the members of `owner`.
    pub(crate) fn fail(&mut self, owner: Option<NodeId>, reason: String) {
        let list = self.lists.entry(owner).or_default();
        list.is_asked = false;
        list.failure = Some(reason);
    }

    /// Adds the next `variables` of `owner`, whose numbers are in `numbers`. Those of a value come in parts, and no part has more than was asked for.
    pub(crate) fn add(&mut self, owner: Option<NodeId>, mut variables: Vec<DebuggedVariable>, numbers: &mut NodeNumbers) {
        let part = usize::try_from(PART).unwrap_or(usize::MAX);
        let is_full = owner.is_some() && variables.len() >= part;
        if owner.is_some() {
            variables.truncate(part);
        }
        let total = owner.and_then(|id| self.node(id)).and_then(|node| node.named_count);
        let list = self.lists.entry(owner).or_default();
        list.is_asked = false;
        list.is_listed = true;
        let has_any = !variables.is_empty();
        for variable in variables {
            let count = list.names.entry(variable.name.clone()).or_default();
            let id = numbers.number(owner, &variable.name, *count);
            *count = count.saturating_add(1);
            list.ids.push(id);
            self.nodes.insert(id, Arc::new(variable));
        }
        list.has_more = owner.is_some() && has_any && total.map_or(is_full, |count| u64::from(list.fetched()) < count);
    }
}
