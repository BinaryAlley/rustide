//! The [`PartKind`] type.

/// What a part of a snapshot file is about (MEMPROF-123, ADR 0009). The numbers in files never change their meaning.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum PartKind {
    /// What a person sees of the snapshot beside its objects, as JSON.
    Description,
    /// How large the heap is, how much of it is held, and how many addresses led nowhere.
    Figures,
    /// The number of each type for the runtime, with the length of its name and what it is.
    Types,
    /// The names of the types one after the other, in UTF-8.
    TypeNames,
    /// The address of each object.
    Addresses,
    /// The type of each object.
    ObjectTypes,
    /// The size of each object, or the largest number for a large one.
    Sizes,
    /// The large objects.
    LargeObjects,
    /// Their sizes.
    LargeSizes,
    /// Where the objects of each type start.
    TypeStarts,
    /// The objects type by type.
    TypeMembers,
    /// The stretches of the heap.
    Stretches,
    /// Where the references of each object start.
    ReferenceStarts,
    /// The references object by object.
    ReferenceMembers,
    /// Where the holders of each object start.
    HolderStarts,
    /// The holders object by object.
    HolderMembers,
    /// The roots.
    Roots,
    /// The type of each static field, with the length of its name.
    StaticFields,
    /// The names of the static fields one after the other, in UTF-8.
    StaticFieldNames,
    /// The pinned objects.
    Pinned,
    /// How far each object is away from a root.
    Distances,
    /// The direct dominator of each object.
    Dominators,
    /// The held objects in the order of the tree of dominators.
    TreeOrder,
    /// Where what each of these retains ends.
    TreeEnds,
    /// The retained size of each object.
    RetainedSizes,
    /// The retained size of each type.
    TypeRetainedSizes,
    /// How many bytes an address has, and how many bytes of the objects are missing. This and what follows is only in a file with contents.
    ContentFigures,
    /// The bytes of the objects, one object after the other.
    Contents,
    /// Where the values of the objects of each type are.
    Layouts,
    /// The fields of the types, type by type, with the lengths of their names.
    Fields,
    /// The names of the fields one after the other, in UTF-8.
    FieldNames,
}

impl PartKind {
    /// Every kind that a file has whether it has contents or not, in the order in which they are written.
    pub(crate) const ALL: [Self; 26] = [
        Self::Description,
        Self::Figures,
        Self::Types,
        Self::TypeNames,
        Self::Addresses,
        Self::ObjectTypes,
        Self::Sizes,
        Self::LargeObjects,
        Self::LargeSizes,
        Self::TypeStarts,
        Self::TypeMembers,
        Self::Stretches,
        Self::ReferenceStarts,
        Self::ReferenceMembers,
        Self::HolderStarts,
        Self::HolderMembers,
        Self::Roots,
        Self::StaticFields,
        Self::StaticFieldNames,
        Self::Pinned,
        Self::Distances,
        Self::Dominators,
        Self::TreeOrder,
        Self::TreeEnds,
        Self::RetainedSizes,
        Self::TypeRetainedSizes,
    ];
    /// The kinds that only a file with contents has.
    pub(crate) const OF_CONTENTS: [Self; 5] = [Self::ContentFigures, Self::Contents, Self::Layouts, Self::Fields, Self::FieldNames];

    /// Returns its number in files, its name in messages, and how many bytes one entry has.
    const fn facts(self) -> (u32, &'static str, u64) {
        match self {
            Self::Description => (1, "description", 1),
            Self::Figures => (2, "figures", 8),
            Self::Types => (3, "types", 16),
            Self::TypeNames => (4, "names of the types", 1),
            Self::Addresses => (5, "addresses", 8),
            Self::ObjectTypes => (6, "types of the objects", 4),
            Self::Sizes => (7, "sizes", 4),
            Self::LargeObjects => (8, "large objects", 4),
            Self::LargeSizes => (9, "large sizes", 8),
            Self::TypeStarts => (10, "places of the objects by type", 4),
            Self::TypeMembers => (11, "objects by type", 4),
            Self::Stretches => (12, "stretches of the heap", 24),
            Self::ReferenceStarts => (13, "places of the references", 4),
            Self::ReferenceMembers => (14, "references", 4),
            Self::HolderStarts => (15, "places of the holders", 4),
            Self::HolderMembers => (16, "holders", 4),
            Self::Roots => (17, "roots", 12),
            Self::StaticFields => (18, "static fields", 8),
            Self::StaticFieldNames => (19, "names of the static fields", 1),
            Self::Pinned => (20, "pinned objects", 4),
            Self::Distances => (21, "distances from the roots", 4),
            Self::Dominators => (22, "dominators", 4),
            Self::TreeOrder => (23, "order of the dominators", 4),
            Self::TreeEnds => (24, "ends in the order of the dominators", 4),
            Self::RetainedSizes => (25, "retained sizes", 8),
            Self::TypeRetainedSizes => (26, "retained sizes of the types", 8),
            Self::ContentFigures => (27, "figures of the contents", 8),
            Self::Contents => (28, "contents", 1),
            Self::Layouts => (29, "layouts of the types", 16),
            Self::Fields => (30, "fields", 12),
            Self::FieldNames => (31, "names of the fields", 1),
        }
    }

    /// Returns the number that stands for it in files.
    pub(crate) const fn number(self) -> u32 {
        self.facts().0
    }

    /// Returns what messages call it.
    pub(crate) const fn name(self) -> &'static str {
        self.facts().1
    }

    /// Returns how many bytes one of its entries has.
    pub(crate) const fn entry_length(self) -> u64 {
        self.facts().2
    }

    /// Returns the kind with the number `number`, or `None` for one that a newer Rustide has written.
    pub(crate) fn from_number(number: u32) -> Option<Self> {
        Self::ALL.into_iter().chain(Self::OF_CONTENTS).find(|kind| kind.number() == number)
    }
}
