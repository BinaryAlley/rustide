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

    /// Notes that the debugger is asked for nothing any more.
    pub(crate) fn forget_asked(&mut self) {
        for list in self.lists.values_mut() {
            list.is_asked = false;
        }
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

    /// Adds `value` as `id`. It is in no list: a watch has its value here, which is no variable of the frame.
    pub(crate) fn add_value(&mut self, id: NodeId, value: Arc<DebuggedVariable>) {
        self.nodes.insert(id, value);
    }

    /// Adds the next part of the members of `owner`, whose numbers are in `numbers`. No part has more than was asked for, and one without members is the last.
    pub(crate) fn add_members(&mut self, owner: NodeId, mut members: Vec<DebuggedVariable>, numbers: &mut NodeNumbers) {
        let part = usize::try_from(PART).unwrap_or(usize::MAX);
        let (is_full, has_any) = (members.len() >= part, !members.is_empty());
        members.truncate(part);
        let total = self.node(owner).and_then(|node| node.named_count);
        let list = self.add(Some(owner), members, numbers);
        list.has_more = has_any && total.map_or(is_full, |count| u64::from(list.fetched()) < count);
    }

    /// Takes `variables` as those of the frame, whose numbers are in `numbers`. `has_more` says whether the frame has others that are not kept.
    pub(crate) fn add_frame(&mut self, variables: Vec<DebuggedVariable>, has_more: bool, numbers: &mut NodeNumbers) {
        self.add(None, variables, numbers).has_more = has_more;
    }

    /// Adds `variables` to those of `owner`, whose numbers are in `numbers`, and returns the list.
    fn add(&mut self, owner: Option<NodeId>, variables: Vec<DebuggedVariable>, numbers: &mut NodeNumbers) -> &mut MemberList {
        let list = self.lists.entry(owner).or_default();
        list.is_asked = false;
        list.is_listed = true;
        list.parts = list.parts.saturating_add(1);
        for variable in variables {
            let count = list.names.entry(variable.name.clone()).or_default();
            let id = numbers.number(owner, &variable.name, *count);
            *count = count.saturating_add(1);
            list.ids.push(id);
            self.nodes.insert(id, Arc::new(variable));
        }
        list
    }
}
