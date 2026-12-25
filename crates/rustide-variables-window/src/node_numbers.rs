//! The [`NodeId`], [`MethodNumbers`] and [`NodeNumbers`] types: what tells variables and members apart, also from pause to pause (VARIABLES-063).

use std::{collections::HashMap, mem};

/// The number of a variable or a member. The same one has the same number at every pause in one method, and no number is ever used again for another one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct NodeId(u32);

/// What makes a variable or a member the same one as before: what it is a member of, its name, and how many of that name come before it there.
#[derive(Debug, PartialEq, Eq, Hash)]
struct NodePlace {
    /// What it is a member of; `None` for a variable of the frame.
    owner: Option<NodeId>,
    /// Its name.
    name: String,
    /// How many of the same name come before it.
    same_before: u32,
}

/// The numbers of the variables and members that were listed in one method.
#[derive(Debug, Default)]
pub(crate) struct MethodNumbers(HashMap<NodePlace, NodeId>);

/// The number of every variable and member that was listed in the method that is shown.
#[derive(Debug, Default)]
pub(crate) struct NodeNumbers {
    /// The numbers.
    numbers: MethodNumbers,
    /// The number that is given next.
    next: u32,
}

impl NodeId {
    /// Returns the number that `text` is, as [`Self::to_text`] writes it.
    pub(crate) fn from_text(text: &str) -> Option<Self> {
        text.parse().ok().map(Self)
    }

    /// Returns the number as text.
    pub(crate) fn to_text(self) -> String {
        self.0.to_string()
    }
}

impl NodeNumbers {
    /// Returns the number of the member `name` of `owner`, or of the variable `name` without one, when `same_before` of that name come before it.
    pub(crate) fn number(&mut self, owner: Option<NodeId>, name: &str, same_before: u32) -> NodeId {
        let next = &mut self.next;
        *self.numbers.0.entry(NodePlace { owner, name: name.to_owned(), same_before }).or_insert_with(|| {
            let id = NodeId(*next);
            *next = next.saturating_add(1);
            id
        })
    }

    /// Forgets which variables there were, so that all that are listed from now on are others, and returns their numbers for [`Self::restore`].
    pub(crate) fn forget(&mut self) -> MethodNumbers {
        mem::take(&mut self.numbers)
    }

    /// Takes `numbers`, which [`Self::forget`] has returned, in place of the present ones: the variables of that method are the same ones again.
    pub(crate) fn restore(&mut self, numbers: MethodNumbers) {
        self.numbers = numbers;
    }
}
