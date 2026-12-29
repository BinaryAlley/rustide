//! Unit tests for what the address of a source holds.

use super::{is_same_server, is_source_address, shown_address, told_address, with_account_of};

/// Covers OPTNUGET-020: an account and a password in an address are shown to nobody, and agents get only the server.
#[test]
fn shown_address_when_an_address_holds_an_account_should_leave_it_out() {
    let cases = [
        ("https://packages.invalid/v3/index.json", "https://packages.invalid/v3/index.json", "https://packages.invalid"),
        ("https://ann:word@packages.invalid/v3?key=1", "https://packages.invalid/v3?key=1", "https://packages.invalid"),
        ("https://ann@packages.invalid:8443/v3", "https://packages.invalid:8443/v3", "https://packages.invalid:8443"),
        ("https://ann:wo@rd@packages.invalid/v3", "https://packages.invalid/v3", "https://packages.invalid"),
        ("https://ann:wo/rd@packages.invalid/v3", "https://packages.invalid/v3", "https://packages.invalid"),
        ("https://packages.invalid/@scope/v3", "https://packages.invalid/@scope/v3", "https://packages.invalid"),
        ("https://[::1]:80/a@b", "https://[::1]:80/a@b", "https://[::1]:80"),
        (r"D:\Packages@Home", r"D:\Packages@Home", r"D:\Packages@Home"),
        ("file:///D:/Packages", "file:///D:/Packages", "file:///D:/Packages"),
        ("", "", ""),
    ];
    for (address, shown, told) in cases {
        // Act
        let results = (shown_address(address), told_address(address));

        // Assert
        assert_eq!(results, (shown.to_owned(), told.to_owned()), "address: {address}");
    }
}

/// Covers OPTNUGET-020: an account goes only to the server that it was written for.
#[test]
fn with_account_of_when_the_server_changes_should_not_take_the_account_along() {
    let earlier = "https://ann:word@packages.invalid/v2";
    let cases = [
        ("https://packages.invalid/v3", "https://ann:word@packages.invalid/v3"),
        ("https://other.invalid/v3", "https://other.invalid/v3"),
        ("http://packages.invalid/v3", "http://packages.invalid/v3"),
        ("https://eve:own@packages.invalid/v3", "https://eve:own@packages.invalid/v3"),
        (r"D:\Packages", r"D:\Packages"),
    ];
    for (address, expected) in cases {
        // Act
        let written = with_account_of(earlier, address);

        // Assert
        assert_eq!(written, expected, "address: {address}");
    }
}

/// Covers OPTNUGET-020.
#[test]
fn is_same_server_when_scheme_server_or_port_differ_should_be_false() {
    let cases = [
        ("https://A.invalid/one", "https://a.invalid/two", true),
        ("https://a.invalid", "http://a.invalid", false),
        ("https://a.invalid:1", "https://a.invalid:2", false),
        (r"D:\One", r"D:\One", false),
    ];
    for (first, second, expected) in cases {
        // Act
        let is_same = is_same_server(first, second);

        // Assert
        assert_eq!(is_same, expected, "addresses: {first}, {second}");
    }
}

/// Covers OPTNUGET-014: which texts can be the address of a source.
#[test]
fn is_source_address_when_text_is_no_server_or_full_path_should_be_false() {
    let too_long = format!("https://a.invalid/{}", "p".repeat(2_048));
    let cases = [
        ("https://packages.invalid/v3/index.json", true),
        ("HTTP://packages.invalid", true),
        ("https://[::1]/v3", true),
        (r"D:\Packages", true),
        ("D:/Packages", true),
        (r"\\server\share", true),
        ("/home/packages", true),
        (r"%PACKAGES%\own", true),
        ("file:///D:/Packages", true),
        ("", false),
        ("Packages", false),
        (r"..\Packages", false),
        ("https://", false),
        ("https:///v3", false),
        ("https://packages.invalid/a b", false),
        ("ftp://packages.invalid", false),
        ("javascript://packages.invalid", false),
        ("D:\\Pack\nages", false),
        ("%PACKAGES", false),
        (too_long.as_str(), false),
    ];
    for (address, expected) in cases {
        // Act
        let is_address = is_source_address(address);

        // Assert
        assert_eq!(is_address, expected, "address: {address}");
    }
}
