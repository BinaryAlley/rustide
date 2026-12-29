//! The [`ContentsFixture`] type.

use rustide_testkit::{DeterministicRandom, Override};

use crate::{
    AddressWidth, AnalysisProgress, FieldKind, FieldLayout, HeapObjectsBuffer, ObjectAddresses, ObjectContents, ObjectShape, ObjectSizesBuffer, TypeLayout,
    numbers::{to_count, to_number},
};

/// The type of the strings that a fixture makes.
pub const TEXT_TYPE: u32 = 0;

/// The type of the other objects that a fixture makes. They have a number `Count` and a reference `Next`.
pub const NODE_TYPE: u32 = 1;

/// Objects of a made-up program with their bytes, as lists that are easy to write down.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentsOfHeap {
    /// The strings, which come first.
    pub texts: Vec<String>,
    /// The other objects: the number and the reference of each.
    pub nodes: Vec<(i32, u64)>,
}

impl ContentsOfHeap {
    /// Returns the objects, which are of the types [`TEXT_TYPE`] and [`NODE_TYPE`], in a program of 64 bits.
    ///
    /// # Panics
    ///
    /// Panics when the objects are refused, which those of a fixture never are.
    #[expect(clippy::expect_used, reason = "A fixture creates valid values only.")]
    pub fn objects(&self) -> HeapObjectsBuffer {
        let progress = AnalysisProgress::default();
        let lengths: Vec<u64> = self.object_bytes().iter().map(|bytes| to_count(bytes.len()) + 16).collect();
        let addresses = lengths.iter().scan(0x1000, |next, length| {
            let address = *next;
            *next += length;
            Some(address)
        });
        let addresses = ObjectAddresses::new(addresses.collect::<Vec<u64>>());
        let kinds = self.texts.iter().map(|_| TEXT_TYPE).chain(self.nodes.iter().map(|_| NODE_TYPE));
        let sizes = ObjectSizesBuffer::new(&lengths, &progress).expect("the sizes of a fixture are small");
        HeapObjectsBuffer::new(addresses.into(), kinds.collect::<Vec<u32>>(), sizes, 2, &progress).expect("the arrays of a fixture fit together")
    }

    /// Returns the contents of [`Self::objects`].
    ///
    /// # Panics
    ///
    /// Panics when the bytes do not fit to the objects, which those of a fixture always do.
    #[expect(clippy::expect_used, reason = "A fixture creates valid values only.")]
    pub fn contents(&self) -> ObjectContents {
        let bytes = self.object_bytes().concat();
        ObjectContents::new(&self.objects().as_objects(), bytes.into(), layouts(), AddressWidth::Eight, &AnalysisProgress::default())
            .expect("the bytes of a fixture fit to its objects")
    }

    /// Returns the bytes of each object.
    pub fn object_bytes(&self) -> Vec<Vec<u8>> {
        let texts = self.texts.iter().map(|text| text_bytes(text));
        let nodes = self.nodes.iter().map(|(count, next)| [&next.to_le_bytes()[..], &count.to_le_bytes(), &[0; 4]].concat());
        texts.chain(nodes).collect()
    }
}

/// Creates [`ContentsOfHeap`] values for tests.
#[derive(Debug, Default)]
pub struct ContentsFixture {
    /// The random source for generated values.
    random: DeterministicRandom,
}

impl ContentsFixture {
    /// Creates objects with random contents.
    pub fn create(&mut self) -> ContentsOfHeap {
        self.create_with(ContentsOverrides::default())
    }

    /// Creates objects from the values pinned in `overrides`, and random values for the rest.
    pub fn create_with(&mut self, overrides: ContentsOverrides) -> ContentsOfHeap {
        let texts = overrides.texts.resolve(|| (0..self.random.usize_in(1..=20)).map(|_| format!("text {}", self.random.u64_in(0..=9))).collect());
        let nodes = overrides.nodes.resolve(|| {
            let numbers = (0..self.random.usize_in(1..=20)).map(|_| self.random.u64_in(0..=1_000));
            numbers.map(|number| (i32::try_from(number).unwrap_or(0), 0)).collect()
        });
        ContentsOfHeap { texts, nodes }
    }

    /// Creates `count` heaps with random contents.
    pub fn create_many(&mut self, count: usize) -> Vec<ContentsOfHeap> {
        (0..count).map(|_| self.create()).collect()
    }
}

/// The values to pin when [`ContentsFixture::create_with`] creates a [`ContentsOfHeap`]. Every field left at [`Override::Random`] gets a random valid value.
#[derive(Debug, Default)]
pub struct ContentsOverrides {
    /// The strings.
    pub texts: Override<Vec<String>>,
    /// The number and the reference of each other object.
    pub nodes: Override<Vec<(i32, u64)>>,
}

/// Returns the layouts of [`TEXT_TYPE`] and [`NODE_TYPE`].
pub fn layouts() -> Vec<TypeLayout> {
    let field = |place, kind, name: &str| FieldLayout { place, kind, name: name.to_owned() };
    vec![
        TypeLayout { shape: ObjectShape::Text, first: 4, element_length: 2, fields: Vec::new() },
        TypeLayout { fields: vec![field(0, FieldKind::Reference, "Next"), field(8, FieldKind::Signed32, "Count")], ..TypeLayout::default() },
    ]
}

/// Returns the bytes of a string with `text`: how many characters it has, the characters, and a zero.
pub fn text_bytes(text: &str) -> Vec<u8> {
    let units: Vec<u16> = text.encode_utf16().collect();
    let mut bytes = to_number(units.len()).to_le_bytes().to_vec();
    bytes.extend(units.into_iter().chain([0]).flat_map(u16::to_le_bytes));
    bytes
}
