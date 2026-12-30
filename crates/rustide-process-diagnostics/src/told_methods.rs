//! The [`ToldMethods`], [`ToldMethod`] and [`ToldModule`] types.

use crate::{RuntimeMethodId, RuntimeModuleId};

/// Some compiled methods of a program that its runtime has told together (MEMPROF-098).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ToldMethods {
    /// The methods. The same one can be told several times, and with each of its compiled forms.
    pub methods: Vec<ToldMethod>,
    /// The modules that methods are in. The same one can be told several times.
    pub modules: Vec<ToldModule>,
}

impl ToldMethods {
    /// Returns whether this says nothing.
    pub const fn is_empty(&self) -> bool {
        self.methods.is_empty() && self.modules.is_empty()
    }
}

/// One compiled form of a method.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToldMethod {
    /// The number by which the runtime names the method. All of its compiled forms have the same.
    pub id: RuntimeMethodId,
    /// The module that it is in.
    pub module_id: RuntimeModuleId,
    /// The address at which its code begins.
    pub start: u64,
    /// How many bytes its code has.
    pub length: u32,
    /// The full name of its type, as the runtime writes it.
    pub type_name: String,
    /// Its own name.
    pub name: String,
    /// Its parameters and its result, as the runtime writes them.
    pub signature: String,
}

/// A module of the program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToldModule {
    /// The number by which the runtime names it.
    pub id: RuntimeModuleId,
    /// The name of its file without the folder and the ending. It is empty when it has no file.
    pub name: String,
}
