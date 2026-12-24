//! Unit tests for reading checksums from symbol files (OPTDEBUG-025), among them files that are broken.

use std::path::Path;

use proptest::{collection::vec, prelude::*};

use crate::symbol_checksums::checksum_of;

#[path = "../integration/symbol_file.rs"]
pub(crate) mod symbol_file;

use symbol_file::{SHA_256, SymbolFile};

/// The checksum of the source file that the tests look for.
const CHECKSUM: [u8; 32] = [0xAB; 32];

/// Returns a symbol file with three source files, of which the second, `/shop/Cart.cs`, has [`CHECKSUM`].
fn shop_symbols(has_wide_places: bool) -> Vec<u8> {
    SymbolFile::new(has_wide_places)
        .with_source("/shop/Order.cs", SHA_256, &[1; 32])
        .with_source("/shop/Cart.cs", SHA_256, &CHECKSUM)
        .with_source("C:\\shop\\Price.cs", SHA_256, &[3; 32])
        .to_bytes()
}

/// Covers OPTDEBUG-025: the checksum is that of the file with the wanted path, with both widths of places and both separators.
#[test]
fn checksum_of_when_the_file_is_listed_should_return_its_checksum() {
    // Arrange
    let cases = [
        ("narrow places", false, "/shop/Cart.cs", Some(CHECKSUM)),
        ("wide places", true, "/shop/Cart.cs", Some(CHECKSUM)),
        ("the other separator", false, "C:\\shop\\Price.cs", Some([3; 32])),
        ("the first one", true, "/shop/Order.cs", Some([1; 32])),
        ("one that is not listed", false, "/shop/Stock.cs", None),
    ];

    for (case, has_wide_places, path, expected) in cases {
        let symbols = shop_symbols(has_wide_places);

        // Act
        let checksum = checksum_of(&symbols, |listed| listed.as_os_str() == path);

        // Assert
        assert_eq!(checksum, expected, "case: {case}");
    }
}

/// Covers OPTDEBUG-025: a checksum of another kind, or of a wrong length, is none.
#[test]
fn checksum_of_when_the_checksum_is_of_another_kind_should_return_none() {
    // Arrange
    let cases: [(&str, [u8; 16], &[u8]); 3] = [("another algorithm", [7; 16], &CHECKSUM), ("too short", SHA_256, &[1; 20]), ("empty", SHA_256, &[])];

    for (case, algorithm, listed) in cases {
        let symbols = SymbolFile::new(false).with_source("/shop/Cart.cs", algorithm, listed).to_bytes();

        // Act
        let checksum = checksum_of(&symbols, |_| true);

        // Assert
        assert_eq!(checksum, None, "case: {case}");
    }
}

/// A file that ends too early, at whatever place, is read without a checksum that is not in it.
#[test]
fn checksum_of_when_the_file_is_cut_off_should_return_none_or_the_checksum() {
    // Arrange
    let symbols = shop_symbols(false);
    let is_cart = |listed: &Path| listed == Path::new("/shop/Cart.cs");

    for length in 0..symbols.len() {
        // Act
        let checksum = checksum_of(symbols.get(..length).unwrap_or_default(), is_cart);

        // Assert
        assert!(checksum.is_none_or(|found| found == CHECKSUM), "length: {length}");
    }
}

/// A file that names more source files than it has, or places outside of it, is no reason to go on for long or to panic.
#[test]
fn checksum_of_when_every_number_is_as_large_as_possible_should_return_none() {
    // Arrange
    let symbols = shop_symbols(false);

    for start in 4..symbols.len() {
        let mut broken = symbols.clone();
        broken.iter_mut().skip(start).take(4).for_each(|byte| *byte = 0xFF);

        // Act
        let checksum = checksum_of(&broken, |_| false);

        // Assert
        assert_eq!(checksum, None, "start: {start}");
    }
}

proptest! {
    /// Whatever the bytes are, reading them ends without a panic.
    #[test]
    fn checksum_of_when_the_bytes_are_arbitrary_should_not_panic(mut noise in vec(any::<u8>(), 0..400), is_signed in any::<bool>()) {
        // Arrange
        if is_signed {
            noise.splice(0..0, *b"BSJB");
        }

        // Act
        let checksum = checksum_of(&noise, |_| false);

        // Assert
        prop_assert_eq!(checksum, None);
    }
}
