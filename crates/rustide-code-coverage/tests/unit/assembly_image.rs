//! Unit tests for [`AssemblyImage`].

use proptest::{collection, prelude::*};

use crate::{assembly_image::AssemblyImage, sample_assembly::sample_assembly};

/// Covers COVERAGE-015: the name of an assembly is the one that it gives itself.
#[test]
fn read_when_the_assembly_is_whole_should_return_its_name() {
    for name in ["Shop", "Shop.Core.Tests", "Lädchen", &"a".repeat(500)] {
        // Act
        let image = AssemblyImage::read(&sample_assembly(name, b"content"));

        // Assert
        assert_eq!(image, AssemblyImage::Whole(name.to_owned()));
    }
}

/// Covers COVERAGE-015: what was only begun is told apart from what never was an assembly.
#[test]
fn read_when_the_file_is_no_whole_assembly_should_say_what_it_is() {
    // Arrange
    let whole = sample_assembly("Shop", b"content");
    let mut without_name = whole.clone();
    // Without the place of the header of .NET it is a program like any other.
    without_name[296..300].fill(0);
    let cases = [
        ("nothing", Vec::new(), AssemblyImage::Partial),
        ("only its first letters", b"MZ".to_vec(), AssemblyImage::Partial),
        ("its first half", whole.split_at(whole.len() / 2).0.to_vec(), AssemblyImage::Partial),
        ("without its last byte", whole.split_at(whole.len() - 1).0.to_vec(), AssemblyImage::Partial),
        ("a text", b"These are my notes.".to_vec(), AssemblyImage::Other),
        ("only zeros", vec![0; whole.len()], AssemblyImage::Other),
        ("a program", without_name, AssemblyImage::Nameless),
    ];

    for (case, bytes, expected) in cases {
        // Act
        let image = AssemblyImage::read(&bytes);

        // Assert
        assert_eq!(image, expected, "case: {case}");
    }
}

proptest! {
    #[test]
    fn read_when_bytes_are_changed_should_return(changes in collection::vec((0_usize..600, any::<u8>()), 0..=24)) {
        // Arrange
        let mut bytes = sample_assembly("Shop", &[1; 200]);
        for (place, value) in changes {
            if let Some(byte) = bytes.get_mut(place) {
                *byte = value;
            }
        }

        // Act
        let image = AssemblyImage::read(&bytes);

        // Assert
        prop_assert_eq!(image == AssemblyImage::Other, !bytes.starts_with(b"MZ"));
    }
}
