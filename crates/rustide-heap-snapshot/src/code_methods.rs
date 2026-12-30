//! The [`CodeMethods`] type.

use std::collections::{BTreeMap, HashMap};

use crate::numbers::{to_number, to_place};

/// How often the runtime has to tell all of its methods until one that it does not name counts as unknown for good. A method that was compiled while the first
/// telling ended is only in the second.
const ROUNDS_UNTIL_UNKNOWN: u8 = 2;

/// Finds the methods of addresses in code, also when the methods are told only after the addresses (MEMPROF-098).
///
/// Each address gets a number that stays, so that what was recorded with it gets its method later.
#[derive(Debug, Default)]
pub(crate) struct CodeMethods {
    /// The method of each number.
    methods: Vec<Option<u32>>,
    /// The present number of each address.
    numbers: HashMap<u64, u32>,
    /// The addresses in their order.
    addresses: BTreeMap<u64, u32>,
    /// The addresses that wait for their method, with how often the runtime has told all of its methods since.
    waiting: BTreeMap<u64, u8>,
    /// Where the code of each method begins, with the address behind it and the method.
    forms: BTreeMap<u64, (u64, u32)>,
}

impl CodeMethods {
    /// Returns the number of `address`.
    pub(crate) fn number(&mut self, address: u64) -> u32 {
        if let Some(number) = self.numbers.get(&address) {
            return *number;
        }
        let method = self.forms.range(..=address).next_back().filter(|(_, (end, _))| address < *end).map(|(_, (_, method))| *method);
        let number = to_number(self.methods.len());
        self.methods.push(method);
        self.numbers.insert(address, number);
        self.addresses.insert(address, number);
        if method.is_none() {
            self.waiting.insert(address, 0);
        }
        number
    }

    /// Returns the method of the address with the number `number`, if it is known.
    pub(crate) fn method(&self, number: u32) -> Option<u32> {
        self.methods.get(to_place(number)).copied().flatten()
    }

    /// Takes in that the code of `method` has `length` bytes from `start` on.
    pub(crate) fn take_form(&mut self, method: u32, start: u64, length: u32) {
        let end = start.saturating_add(u64::from(length));
        if end == start || self.forms.get(&start) == Some(&(end, method)) {
            return;
        }
        // The runtime uses the memory of code again that is not needed any more.
        while let Some(older) = self.forms.range(..end).next_back().filter(|(_, (older_end, _))| *older_end > start).map(|(older, _)| *older) {
            self.forms.remove(&older);
        }
        self.forms.insert(start, (end, method));
        let inside: Vec<_> = self.addresses.range(start..end).map(|(address, number)| (*address, *number)).collect();
        for (address, number) in inside {
            self.waiting.remove(&address);
            if let Some(known) = self.methods.get_mut(to_place(number))
                && *known.get_or_insert(method) != method
            {
                // What was recorded before keeps its method, and what comes gets the new one.
                self.numbers.remove(&address);
                self.addresses.remove(&address);
            }
        }
    }

    /// Takes in that the runtime has told all of its methods.
    pub(crate) fn finish_round(&mut self) {
        self.waiting.retain(|_, rounds| {
            *rounds += 1;
            *rounds < ROUNDS_UNTIL_UNKNOWN
        });
    }

    /// Returns whether an address still waits for its method.
    pub(crate) fn is_waiting(&self) -> bool {
        !self.waiting.is_empty()
    }

    /// Returns how many compiled forms of methods are known.
    pub(crate) fn form_count(&self) -> usize {
        self.forms.len()
    }
}

#[cfg(test)]
#[path = "../tests/unit/code_methods.rs"]
mod tests;
