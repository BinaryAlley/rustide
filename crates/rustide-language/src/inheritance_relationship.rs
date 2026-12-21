//! The [`InheritanceRelationship`] type.

/// How an [`crate::InheritanceTarget`] relates to the declaration it is listed under (INHERIT-004).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InheritanceRelationship {
    /// An interface a class or struct implements.
    ImplementedInterface,
    /// A base class or struct.
    BaseType,
    /// A class or struct that derives from this type.
    DerivedType,
    /// An interface this interface inherits from.
    InheritedInterface,
    /// A class, struct or interface that implements this interface.
    ImplementingType,
    /// An interface member this member implements.
    ImplementedMember,
    /// A member of a base type that this member overrides.
    OverriddenMember,
    /// A member of a derived type that overrides this member.
    OverridingMember,
    /// A member that implements this interface member.
    ImplementingMember,
    /// A global import in scope at the top of the document.
    InheritedImport,
}
