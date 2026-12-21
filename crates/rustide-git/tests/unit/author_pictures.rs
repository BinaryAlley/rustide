//! Unit tests for [`AuthorPictures`] and the pictures made from downloaded bytes (GITHISTORY-035).

use std::sync::Arc;

use gpui::ImageFormat;

use crate::{
    author_picture_url::PictureAddress,
    author_pictures::{AuthorPictures, picture_from_bytes},
};

/// A small, valid PNG picture: one pixel, transparent.
const PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06,
    0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0xDA, 0x63, 0xFC, 0xCF, 0xC0, 0x50, 0x0F, 0x00, 0x04, 0x85,
    0x01, 0x80, 0x84, 0xA9, 0x8C, 0x21, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];

#[test]
fn request_when_called_twice_for_an_author_should_ask_once() {
    // Arrange
    let mut pictures = AuthorPictures::default();

    // Act
    let first = pictures.request("Ada@Example.org");
    let second = pictures.request("ada@example.org");

    // Assert
    let (key, address) = first.expect("the first request has an address");
    assert_eq!(key, "ada@example.org");
    assert!(matches!(&address, PictureAddress::Gravatar(url) if url.starts_with("https://www.gravatar.com/avatar/")), "address: {address:?}");
    assert_eq!(second, None, "the same author is not asked for again");
}

#[test]
fn request_when_email_is_github_noreply_should_ask_for_the_github_picture_directly() {
    // Arrange
    let mut pictures = AuthorPictures::default();

    // Act
    let first = pictures.request("42+Octo@users.noreply.github.com");
    let second = pictures.request("42+octo@users.noreply.github.com");

    // Assert
    assert_eq!(
        first,
        Some(("42+octo@users.noreply.github.com".to_owned(), PictureAddress::Direct("https://avatars.githubusercontent.com/u/42?s=64".to_owned())))
    );
    assert_eq!(second, None, "the same author is not asked for again");
}

#[test]
fn request_when_email_has_no_address_should_skip_it() {
    // Arrange
    let mut pictures = AuthorPictures::default();

    // Act
    let result = pictures.request("not-an-email");

    // Assert
    assert_eq!(result, None);
    assert!(pictures.picture("not-an-email").is_none());
}

#[test]
fn store_when_picture_arrives_should_show_it_for_the_author_whatever_the_case() {
    // Arrange
    let mut pictures = AuthorPictures::default();
    let (key, _) = pictures.request("Ada@Example.org").expect("the author has an address");
    let image = picture_from_bytes(PNG.to_vec()).expect("a PNG picture is accepted");

    // Act
    pictures.store(&key, Some(image));
    let shown = pictures.picture("ADA@EXAMPLE.ORG");

    // Assert
    let shown = shown.expect("the stored picture is shown");
    assert_eq!(shown.format, ImageFormat::Png);
    assert!(Arc::ptr_eq(&shown, &pictures.picture("ada@example.org").expect("the same picture is shown")));
}

#[test]
fn store_when_no_picture_arrived_should_leave_the_author_without_one() {
    // Arrange
    let mut pictures = AuthorPictures::default();
    let (key, _) = pictures.request("ada@example.org").expect("the author has an address");

    // Act
    pictures.store(&key, None);

    // Assert
    assert!(pictures.picture("ada@example.org").is_none());
    assert_eq!(pictures.request("ada@example.org"), None, "a failed download is not asked for again");
}

#[test]
fn picture_from_bytes_when_bytes_are_an_image_should_name_its_format() {
    // Arrange
    let cases: [(&[u8], ImageFormat); 6] = [
        (PNG, ImageFormat::Png),
        (&[0xFF, 0xD8, 0xFF, 0xE0], ImageFormat::Jpeg),
        (b"GIF87a-rest", ImageFormat::Gif),
        (b"GIF89a-rest", ImageFormat::Gif),
        (b"RIFF\0\0\0\0WEBPmore", ImageFormat::Webp),
        (&[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A], ImageFormat::Png),
    ];

    for (bytes, expected) in cases {
        // Act
        let picture = picture_from_bytes(bytes.to_vec());

        // Assert
        let picture = picture.expect("the bytes start like an image");
        assert_eq!(picture.format, expected, "case: {bytes:?}");
        assert_eq!(picture.bytes, bytes);
    }
}

#[test]
fn picture_from_bytes_when_bytes_are_not_an_image_should_return_none() {
    // Arrange
    let cases: [&[u8]; 5] = [b"", b"<html>not an image</html>", b"<svg xmlns=\"http://www.w3.org/2000/svg\"></svg>", b"RIFF\0\0\0\0WAVE", b"GIF8"];

    for bytes in cases {
        // Act
        let picture = picture_from_bytes(bytes.to_vec());

        // Assert
        assert!(picture.is_none(), "case: {bytes:?}");
    }
}
