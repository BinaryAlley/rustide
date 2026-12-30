//! The [`WantedSource`] type.

use rustide_workspace::HeapTypeName;

use crate::type_text::TypeText;

/// The beginnings of the names that the compiler gives the methods of a property or an event.
const ACCESSORS: [&str; 4] = ["get_", "set_", "add_", "remove_"];

/// A type or a method whose declaration is searched in the solution (MEMPROF-052, MEMPROF-093).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WantedSource {
    /// What a person reads of it.
    pub(crate) shown: String,
    /// The type, or the one that declares the method.
    pub(crate) kind: TypeText,
    /// The name of the member as the source has it.
    pub(crate) member: Option<String>,
}

impl WantedSource {
    /// Returns the search for the type `kind`.
    pub(crate) fn of_type(kind: TypeText) -> Self {
        Self { shown: kind.full_name.clone(), kind, member: None }
    }

    /// Returns the search for the type that the runtime calls `told`.
    pub(crate) fn of_told_type(told: &str) -> Self {
        Self::of_type(type_text(told))
    }

    /// Returns the search for the method that the runtime calls `told`, such as `Shop.Cart+<Fill>d__3.MoveNext` for the asynchronous `Shop.Cart.Fill`, or
    /// `None` when it names no type.
    pub(crate) fn of_told_method(told: &str) -> Option<Self> {
        let constructor = [".ctor", ".cctor"].into_iter().find_map(|name| told.strip_suffix(name)?.strip_suffix('.'));
        let (mut type_name, mut member) = match constructor {
            Some(type_name) => (type_name, None),
            None => told.rsplit_once('.').map(|(type_name, name)| (type_name, Some(source_name(name))))?,
        };
        let is_constructor = constructor.is_some();
        // The compiler makes a type of its own for a method with a state and for what is written inside of a method. It stands inside of the real one.
        while let Some((around, made)) = type_name.rsplit_once('+').filter(|(_, inner)| inner.starts_with('<')) {
            member = Some(source_name(made)).filter(|name| !name.is_empty()).or(member);
            type_name = around;
        }
        let kind = type_text(type_name);
        // A constructor is called like its type.
        let own_name = || kind.name.split(['<', '[']).next().and_then(|name| name.rsplit('.').next()).map(str::to_owned);
        let member = if is_constructor && member.is_none() { own_name() } else { member.map(str::to_owned) };
        Some(Self { shown: told.to_owned(), kind, member })
    }
}

/// Returns how the source names what the compiler calls `name`: `Fill` for `<Fill>b__0`, `Total` for `get_Total`.
fn source_name(name: &str) -> &str {
    if name.starts_with('<') {
        // A function inside of a function has the name of the outer one in brackets twice.
        return name.trim_start_matches('<').split_once('>').map_or(name, |(method, _)| method);
    }
    ACCESSORS.into_iter().find_map(|beginning| name.strip_prefix(beginning)).unwrap_or(name)
}

/// Returns how the type that the runtime calls `told` is written.
fn type_text(told: &str) -> TypeText {
    let name = HeapTypeName::from_told(told);
    TypeText { name: name.name().to_owned(), namespace: name.namespace().to_owned(), full_name: name.full_name().to_owned() }
}

#[cfg(test)]
#[path = "../tests/unit/wanted_source.rs"]
mod tests;
