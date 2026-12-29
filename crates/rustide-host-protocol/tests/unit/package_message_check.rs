//! Unit tests for [`check_package_message`]. How much each field can hold is tested with whole lines, in the integration tests.

use crate::{
    FoundPackage, HostReadyNotification, ListPackageSourcesOutcome, ListPackageSourcesResponse, MessageFromHost, PROTOCOL_VERSION, PackageIconFormat,
    PackageMessageLimits, PackageOwner, PackageSource, PackageSourcePlace, ProtocolError, ReadPackageIconOutcome, ReadPackageIconResponse, RequestId,
    SearchPackagesOutcome, SearchPackagesResponse, package_message_check::check_package_message,
};

/// Returns the answer that lists one source on a server at `address`.
fn source_at(address: &str) -> MessageFromHost {
    let source = PackageSource { name: "Own".to_owned(), place: PackageSourcePlace::Server { address: address.to_owned() }, is_enabled: true };
    let outcome = ListPackageSourcesOutcome::Listed { sources: vec![source] };
    MessageFromHost::ListPackageSourcesResponse(ListPackageSourcesResponse { request_id: RequestId::new(3), outcome })
}

/// Returns the answer to a search that found a package whose owner has a page at `address`.
fn owner_at(address: &str) -> MessageFromHost {
    let package = FoundPackage {
        name: "River".to_owned(),
        version: "1.2.0".to_owned(),
        description: None,
        authors: None,
        owners: vec![PackageOwner { name: "river".to_owned(), address: Some(address.to_owned()) }],
        download_count: None,
        is_name_reserved: false,
    };
    let outcome = SearchPackagesOutcome::Found { packages: vec![package], may_have_more: false };
    MessageFromHost::SearchPackagesResponse(SearchPackagesResponse { request_id: RequestId::new(3), outcome })
}

/// Returns the answer with the picture `content`.
fn icon(content: String) -> MessageFromHost {
    let outcome = ReadPackageIconOutcome::Read { format: PackageIconFormat::Png, content };
    MessageFromHost::ReadPackageIconResponse(ReadPackageIconResponse { request_id: RequestId::new(3), outcome })
}

#[test]
fn check_package_message_when_the_message_is_about_something_else_should_pass() {
    // Arrange
    let message = MessageFromHost::HostReadyNotification(HostReadyNotification { protocol_version: PROTOCOL_VERSION });

    // Act
    let result = check_package_message(&message);

    // Assert
    assert_eq!(result, Ok(()));
}

/// Covers NUGET-061 and NUGET-066.
#[test]
fn check_package_message_when_an_address_holds_an_account_should_fail_without_repeating_it() {
    // Arrange
    let addresses =
        ["https://ann:secret@a.example", "https://ann:secret@a.example/index.json", "HTTPS://secret@a.example?x=1", "https://ann:secret@a.example\\x"];

    for address in addresses {
        // Act
        let results = [check_package_message(&source_at(address)), check_package_message(&owner_at(address))];

        // Assert
        for result in results {
            let hides_it = matches!(&result, Err(ProtocolError::InvalidMessage { reason }) if !reason.contains("secret"));
            assert!(hides_it, "address: {address}, unexpected result: {result:?}");
        }
    }
}

/// Covers NUGET-061: a server is told with its scheme, its host and its port, since the rest can hold a key.
#[test]
fn check_package_message_when_a_source_tells_more_than_its_server_should_fail() {
    // Arrange
    let cases = [
        ("https://a.example", true),
        ("http://a.example:8080", true),
        ("https://a.example/", false),
        ("https://a.example/auth/key/index.json", false),
        ("https://a.example?key=1", false),
        ("https://a.example#key", false),
    ];

    for (address, expected) in cases {
        // Act
        let result = check_package_message(&source_at(address));

        // Assert
        assert_eq!(result.is_ok(), expected, "address: {address}");
    }
}

/// Covers NUGET-066.
#[test]
fn check_package_message_when_a_link_leads_to_no_page_should_fail() {
    // Arrange
    let cases = [
        ("https://a.example/river@1.2.0?by=ann@b.example", true),
        ("http://a.example", true),
        ("", false),
        ("a.example", false),
        ("https://", false),
        ("https:///river", false),
        ("file://a.example/river", false),
        ("javascript:alert(1)", false),
        ("javascript://a.example/%0Aalert(1)", false),
    ];

    for (address, expected) in cases {
        // Act
        let result = check_package_message(&owner_at(address));

        // Assert
        assert_eq!(result.is_ok(), expected, "address: {address}");
    }
}

/// Covers NUGET-065 and NUGET-066.
#[test]
fn check_package_message_when_a_picture_is_no_base64_or_too_large_should_fail() {
    // Arrange: 1,048,576 bytes are 349,525 groups of three and one byte more.
    let groups = PackageMessageLimits::ICON_BYTES / 3;
    let cases = [
        ("three bytes", "/9j+".to_owned(), true),
        ("two bytes", "/9g=".to_owned(), true),
        ("one byte", "/w==".to_owned(), true),
        ("nothing", String::new(), false),
        ("a group that is not full", "/9j".to_owned(), false),
        ("only the end", "====".to_owned(), false),
        ("an end in the middle", "/w==/9j/".to_owned(), false),
        ("a line break", "/9j\n".to_owned(), false),
        ("letters for addresses", "_9j-".to_owned(), false),
        ("the largest", format!("{}/w==", "AAAA".repeat(groups)), true),
        ("one byte too many", format!("{}/9g=", "AAAA".repeat(groups)), false),
    ];

    for (case, content, expected) in cases {
        // Act
        let result = check_package_message(&icon(content));

        // Assert
        assert_eq!(result.is_ok(), expected, "case: {case}");
    }
}
