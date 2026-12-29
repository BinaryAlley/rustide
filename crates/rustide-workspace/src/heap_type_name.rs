//! The [`HeapTypeName`] type.

use std::{iter::Peekable, mem, str::Chars};

/// How deep the arguments of generic types may lie in each other. No program that a person has written comes near it.
const MAXIMUM_DEPTH: usize = 64;

/// The names of the types of the namespace `System` that C# has words for.
const WORDS: [(&str, &str); 18] = [
    ("Boolean", "bool"),
    ("Byte", "byte"),
    ("SByte", "sbyte"),
    ("Char", "char"),
    ("Decimal", "decimal"),
    ("Double", "double"),
    ("Single", "float"),
    ("Int32", "int"),
    ("UInt32", "uint"),
    ("IntPtr", "nint"),
    ("UIntPtr", "nuint"),
    ("Int64", "long"),
    ("UInt64", "ulong"),
    ("Int16", "short"),
    ("UInt16", "ushort"),
    ("Object", "object"),
    ("String", "string"),
    ("Void", "void"),
];

/// The name of a type as C# writes it, made from the one that a runtime has told (MEMPROF-053).
///
/// A name that cannot be read, because the program made it up or because it was cut, stays as it was told.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeapTypeName {
    /// The name without namespaces.
    name: String,
    /// The namespace of the type, or of its elements when it is an array. Empty when it has none.
    namespace: String,
    /// The name with all namespaces.
    full_name: String,
}

impl HeapTypeName {
    /// Reads `told`, the name in the runtime's way of writing, such as ``System.Collections.Generic.List`1[Shop.Order]``.
    pub fn from_told(told: &str) -> Self {
        let mut characters = told.chars().peekable();
        let parsed = ParsedType::read(&mut characters, 0).filter(|_| characters.next().is_none());
        let Some(parsed) = parsed else {
            return Self { name: told.to_owned(), namespace: String::new(), full_name: told.to_owned() };
        };
        let (mut name, mut full_name) = (String::new(), String::new());
        parsed.write(&mut name, Namespaces::LeftOut);
        parsed.write(&mut full_name, Namespaces::Written);
        Self { name, namespace: parsed.namespace, full_name }
    }

    /// Returns the full name of the type `told` as the events of the runtime tell it: a nested type without the types around it and without a namespace, but
    /// with the arguments of all of them (MEMPROF-045, MEMPROF-053). A dump tells the types around it, so this is where both have the same name.
    pub(crate) fn as_in_events(told: &str) -> String {
        let mut characters = told.chars().peekable();
        let Some(parsed) = ParsedType::read(&mut characters, 0).filter(|_| characters.next().is_none()) else { return told.to_owned() };
        let mut name = String::new();
        parsed.without_outer_types().write(&mut name, Namespaces::Written);
        name
    }

    /// Returns the name without namespaces, such as `List<Order>`.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Returns the namespace of the type, or of its elements when it is an array. It is empty when there is none.
    pub fn namespace(&self) -> &str {
        &self.namespace
    }

    /// Returns the name with all namespaces, such as `System.Collections.Generic.List<Shop.Order>`.
    pub fn full_name(&self) -> &str {
        &self.full_name
    }
}

/// Whether the namespaces are written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Namespaces {
    /// They are not.
    LeftOut,
    /// They are.
    Written,
}

/// A type as the runtime has told it.
#[derive(Debug)]
struct ParsedType {
    /// The namespace, or nothing.
    namespace: String,
    /// The type, after the types around it if the runtime tells them.
    parts: Vec<NamePart>,
    /// What stands behind it, in the order of the runtime: the innermost first.
    suffixes: Vec<Suffix>,
}

/// The name of one type without what is around it.
#[derive(Debug)]
struct NamePart {
    /// The name, without the number of parameters.
    name: String,
    /// How many parameters the name says that it has.
    parameter_count: usize,
    /// The arguments for them.
    arguments: Vec<ParsedType>,
}

/// What makes another type of a type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Suffix {
    /// An array with so many dimensions.
    Array(usize),
    /// An array with one dimension that need not begin at 0.
    ArrayFromAnywhere,
    /// A pointer.
    Pointer,
    /// A reference.
    Reference,
}

impl ParsedType {
    /// Reads a type that lies in the arguments of `depth` others, or returns `None` when there is none.
    fn read(characters: &mut Peekable<Chars<'_>>, depth: usize) -> Option<Self> {
        if depth > MAXIMUM_DEPTH {
            return None;
        }
        let (namespace, mut parts) = read_name(characters)?;
        let mut suffixes = Vec::new();
        let mut arguments = Vec::new();
        while let Some(sign) = characters.next_if(|character| matches!(character, '[' | '*' | '&')) {
            match (sign, characters.peek()) {
                ('*', _) => suffixes.push(Suffix::Pointer),
                ('&', _) => suffixes.push(Suffix::Reference),
                (_, Some(']' | ',' | '*')) => suffixes.push(read_array(characters)?),
                _ if arguments.is_empty() && suffixes.is_empty() => arguments = read_arguments(characters, depth)?,
                _ => return None,
            }
        }
        share_arguments(&mut parts, arguments)?;
        Some(Self { namespace, parts, suffixes })
    }

    /// Returns the type without the types around it and around its arguments. A type that had some has no namespace then.
    fn without_outer_types(self) -> Self {
        let is_nested = self.parts.len() > 1;
        let (mut innermost, mut arguments) = (None, Vec::new());
        for mut part in self.parts {
            arguments.extend(mem::take(&mut part.arguments).into_iter().map(Self::without_outer_types));
            innermost = Some(part);
        }
        let parts = innermost.into_iter().map(|part| NamePart { arguments: mem::take(&mut arguments), ..part }).collect();
        Self { namespace: if is_nested { String::new() } else { self.namespace }, parts, suffixes: self.suffixes }
    }

    /// Writes the type as in C# at the end of `output`.
    fn write(&self, output: &mut String, namespaces: Namespaces) {
        if let Some(word) = self.word() {
            output.push_str(word);
        } else {
            if namespaces == Namespaces::Written && !self.namespace.is_empty() {
                output.push_str(&self.namespace);
                output.push('.');
            }
            for (index, part) in self.parts.iter().enumerate() {
                if index > 0 {
                    output.push('.');
                }
                part.write(output, namespaces);
            }
        }
        // The runtime writes an array of arrays from the inside, and C# from the outside.
        for run in self.suffixes.chunk_by(|first, second| first.is_array() && second.is_array()) {
            run.iter().rev().for_each(|suffix| suffix.write(output));
        }
    }

    /// Returns the word that C# has for the type.
    fn word(&self) -> Option<&'static str> {
        let [part] = self.parts.as_slice() else { return None };
        let is_plain = self.namespace == "System" && part.arguments.is_empty();
        WORDS.iter().find(|(name, _)| is_plain && *name == part.name).map(|(_, word)| *word)
    }
}

impl NamePart {
    /// Creates the part with the name `told`, which ends in the number of its parameters when it is generic.
    fn from_told(told: &str) -> Self {
        let counted = told.rsplit_once('`').and_then(|(name, count)| Some((name, count.parse().ok()?)));
        let (name, parameter_count) = counted.filter(|(name, _)| !name.is_empty()).unwrap_or((told, 0));
        Self { name: name.to_owned(), parameter_count, arguments: Vec::new() }
    }

    /// Writes the part as in C# at the end of `output`.
    fn write(&self, output: &mut String, namespaces: Namespaces) {
        output.push_str(&self.name);
        for (index, argument) in self.arguments.iter().enumerate() {
            output.push_str(if index == 0 { "<" } else { ", " });
            argument.write(output, namespaces);
        }
        if !self.arguments.is_empty() {
            output.push('>');
        }
    }
}

impl Suffix {
    /// Returns whether it makes an array.
    const fn is_array(self) -> bool {
        matches!(self, Self::Array(_) | Self::ArrayFromAnywhere)
    }

    /// Writes the suffix at the end of `output`.
    fn write(self, output: &mut String) {
        match self {
            Self::Array(dimensions) => {
                output.push('[');
                output.extend((1..dimensions).map(|_| ','));
                output.push(']');
            }
            Self::ArrayFromAnywhere => output.push_str("[*]"),
            Self::Pointer => output.push('*'),
            Self::Reference => output.push('&'),
        }
    }
}

/// Reads the namespace and the names up to a bracket, a comma or the end. A backslash stands before a sign that belongs to a name.
fn read_name(characters: &mut Peekable<Chars<'_>>) -> Option<(String, Vec<NamePart>)> {
    let (mut namespace, mut name, mut parts) = (String::new(), String::new(), Vec::new());
    // The compiler puts names with dots into angle brackets, as in `<Shop.IStock.Count>d__3`.
    let mut angle_depth = 0_usize;
    while let Some(character) = characters.next_if(|character| !matches!(character, '[' | ']' | ',' | '*' | '&')) {
        match character {
            '\\' => name.push(characters.next()?),
            '.' if angle_depth == 0 && parts.is_empty() && !name.is_empty() => {
                if !namespace.is_empty() {
                    namespace.push('.');
                }
                namespace.push_str(&mem::take(&mut name));
            }
            '+' if angle_depth == 0 && !name.is_empty() => parts.push(NamePart::from_told(&mem::take(&mut name))),
            other => {
                match other {
                    '<' => angle_depth = angle_depth.saturating_add(1),
                    '>' => angle_depth = angle_depth.saturating_sub(1),
                    _ => {}
                }
                name.push(other);
            }
        }
    }
    if name.is_empty() {
        return None;
    }
    parts.push(NamePart::from_told(&name));
    Some((namespace, parts))
}

/// Reads the rest of an array after its first bracket.
fn read_array(characters: &mut Peekable<Chars<'_>>) -> Option<Suffix> {
    let mut dimensions = 1_usize;
    let is_from_anywhere = characters.next_if_eq(&'*').is_some();
    while !is_from_anywhere && characters.next_if_eq(&',').is_some() {
        dimensions = dimensions.saturating_add(1);
    }
    characters.next_if_eq(&']')?;
    Some(if is_from_anywhere { Suffix::ArrayFromAnywhere } else { Suffix::Array(dimensions) })
}

/// Reads the arguments of a type that lies in the arguments of `depth` others, after their first bracket.
fn read_arguments(characters: &mut Peekable<Chars<'_>>, depth: usize) -> Option<Vec<ParsedType>> {
    let mut arguments = Vec::new();
    loop {
        // An argument in brackets of its own has its assembly behind a comma.
        let is_in_brackets = characters.next_if_eq(&'[').is_some();
        arguments.push(ParsedType::read(characters, depth.saturating_add(1))?);
        if is_in_brackets {
            characters.find(|character| *character == ']')?;
        }
        match characters.next()? {
            ',' => {}
            ']' => return Some(arguments),
            _ => return None,
        }
    }
}

/// Gives each of `parts` its arguments. Those of the types around come first, and a type that is told without them has all.
fn share_arguments(parts: &mut [NamePart], arguments: Vec<ParsedType>) -> Option<()> {
    let expected = parts.iter().fold(0_usize, |sum, part| sum.saturating_add(part.parameter_count));
    let mut rest = arguments.into_iter();
    if let [part] = parts {
        part.arguments = rest.collect();
        return (part.arguments.len() >= expected).then_some(());
    }
    if rest.len() != expected {
        return None;
    }
    for part in parts {
        part.arguments = rest.by_ref().take(part.parameter_count).collect();
    }
    Some(())
}

#[cfg(test)]
#[path = "../tests/unit/heap_type_name.rs"]
mod tests;
