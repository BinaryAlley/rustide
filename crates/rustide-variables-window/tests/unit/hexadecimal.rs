//! Unit tests for the conversion of values to hexadecimal.

use super::in_hexadecimal;

/// Covers VARIABLES-066: whole numbers and characters have as many digits as their type, negative ones are shown as their bits, and nothing else is changed.
#[test]
fn in_hexadecimal_when_given_a_value_should_convert_whole_numbers_and_characters_only() {
    // Arrange
    let cases = [
        ("12", "int", Some("0x0000000c")),
        ("-1", "int", Some("0xffffffff")),
        ("-2147483648", "int", Some("0x80000000")),
        ("255", "byte", Some("0xff")),
        ("-1", "sbyte", Some("0xff")),
        ("258", "short", Some("0x0102")),
        ("65535", "ushort", Some("0xffff")),
        ("7", "uint", Some("0x00000007")),
        ("-2", "long", Some("0xfffffffffffffffe")),
        ("18446744073709551615", "ulong", Some("0xffffffffffffffff")),
        ("120 'x'", "char", Some("0x0078 'x'")),
        ("32 ' '", "char", Some("0x0020 ' '")),
        ("1.5", "double", None),
        ("12", "string", None),
        ("<error>", "int", None),
        ("", "int", None),
        ("256", "byte", None),
        ("99999999999999999999999999999999999999999999", "ulong", None),
        ("x", "char", None),
    ];

    for (value, type_name, expected) in cases {
        // Act
        let converted = in_hexadecimal(value, type_name);

        // Assert
        assert_eq!(converted.as_deref(), expected, "case: {value} of {type_name}");
    }
}
