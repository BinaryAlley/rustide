//! The [`AllocationSubject`], [`AllocationGrouping`], [`AllocationPart`] and [`AllocationFilter`] types.

/// Something that allocations of a selection can be about. Its number counts only in that selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AllocationSubject {
    /// All objects of the type with this number.
    Type(u32),
    /// What the method with this number has allocated itself.
    Method(u32),
    /// What the methods of the part with this number have allocated themselves.
    Part(AllocationPart, u32),
    /// What was allocated at the place with this number in the tree of calls, and not by the calls below it.
    Place(u32),
}

/// By what allocations are put together (MEMPROF-092).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AllocationGrouping {
    /// By the type of the objects.
    Type,
    /// By the method that allocated them.
    Method,
    /// By the part of the program that this method is in.
    Part(AllocationPart),
}

/// A kind of part of a program.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AllocationPart {
    /// The type that a method belongs to.
    Type,
    /// The namespace of that type.
    Namespace,
    /// The assembly that the method is in.
    Assembly,
}

/// Which allocations of a selection count.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AllocationFilter {
    /// Only those about this, or all without it.
    pub of: Option<AllocationSubject>,
    /// None of those about one of these: the parts that were taken out.
    pub without: Vec<AllocationSubject>,
}
