//! Unit tests for the comparison of a source file with what symbol files say of it (OPTDEBUG-025).

use std::{fs, io, path::Path};

use sha2::{Digest as _, Sha256};

use crate::{
    source_comparison::SourceComparison,
    symbol_checksums::tests::symbol_file::{SHA_256, SymbolFile},
};

/// The text of the source file.
const TEXT: &str = "class Cart;\n";

/// A comparison: its description, the modules with the text that each was built from, and whether the source file counts as changed.
type ComparedCase<'case> = (&'case str, &'case [(&'case str, &'case str)], bool);

/// Writes the symbol file of the module `name` in `folder`, which says that `source` had the text `built_from`.
///
/// # Errors
///
/// Returns why the file could not be written.
fn write_symbols(folder: &Path, name: &str, source: &Path, built_from: &str) -> io::Result<()> {
    let is_wide = name.len() > 8;
    let symbols = SymbolFile::new(is_wide).with_source(&source.to_string_lossy(), SHA_256, &Sha256::digest(built_from)).to_bytes();
    fs::write(folder.join(name).with_extension("pdb"), symbols)
}

/// Covers OPTDEBUG-025: a file is changed only when the symbols of a module say so and none says that it was built from the file as it is.
#[test]
fn is_changed_when_modules_name_the_file_should_be_true_only_if_none_was_built_from_it() {
    // Arrange
    let cases: [ComparedCase<'_>; 6] = [
        ("built from it", &[("Shop.dll", TEXT)], false),
        ("built from another text", &[("Shop.dll", "class Order;")], true),
        ("the second one was built from it", &[("Shop.dll", "class Order;"), ("Shop.Tests.dll", TEXT)], false),
        ("neither was", &[("Shop.dll", "class Order;"), ("Shop.Tests.dll", "class Price;")], true),
        ("no module", &[], false),
        ("another line ending only", &[("Shop.dll", "class Cart;\r\n")], true),
    ];
    for (case, modules, expected) in cases {
        let folder = tempfile::tempdir().expect("a folder can be made");
        let source = folder.path().join("Cart.cs");
        fs::write(&source, TEXT).expect("the source file can be written");
        for (name, built_from) in modules {
            write_symbols(folder.path(), name, &source, built_from).expect("the symbols can be written");
        }
        let paths = modules.iter().map(|(name, _)| folder.path().join(name)).collect();

        // Act
        let is_changed = SourceComparison::new(source, paths).is_changed();

        // Assert
        assert_eq!(is_changed, expected, "case: {case}");
    }
}

/// Covers OPTDEBUG-025: what cannot be compared counts as matching.
#[test]
fn is_changed_when_a_file_is_missing_should_be_false() {
    // Arrange
    let folder = tempfile::tempdir().expect("a folder can be made");
    let source = folder.path().join("Cart.cs");
    write_symbols(folder.path(), "Shop.dll", &source, TEXT).expect("the symbols can be written");
    fs::create_dir_all(folder.path().join("Folder.pdb")).expect("a folder can be made in the place of the symbols");
    let cases = [("no source file", "Shop.dll"), ("no symbol file", "Order.dll"), ("a folder instead of the symbol file", "Folder.dll")];

    for (case, module) in cases {
        // Act
        let is_changed = SourceComparison::new(source.clone(), vec![folder.path().join(module)]).is_changed();

        // Assert
        assert!(!is_changed, "case: {case}");
    }
}
