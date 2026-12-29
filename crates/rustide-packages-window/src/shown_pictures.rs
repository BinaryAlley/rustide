//! The [`ShownPictures`] type: the pictures of packages, made ready to be drawn.

use std::{collections::HashMap, sync::Arc};

use gpui::{
    AnyElement, App, Image, ImageFormat, InteractiveElement as _, IntoElement as _, ParentElement as _, Styled as _, StyledImage as _, Window, div, img,
};
use rustide_host_protocol::PackageIconFormat;
use rustide_user_interface::{ActiveTheme, icon_asset_path, icon_of_size, to_pixels};

use crate::{packages_commands::PACKAGES_ICON, packages_window::PackagesWindow};

/// How wide and how tall a picture can be, in pixels: a small file can unpack to a very large picture (NUGET-082).
const LARGEST_SIDE: u32 = 1_024;

/// How many pictures are kept before all are given up. Those in view are made again then.
const MOST_KEPT: usize = 400;

/// The pictures that were drawn, by the names and versions of their packages.
#[derive(Default)]
pub(crate) struct ShownPictures(HashMap<(String, String), Arc<Image>>);

impl ShownPictures {
    /// Returns the picture of the package `name` in `version`, or the common one while there is none that can be drawn (NUGET-010).
    pub(crate) fn render(&mut self, shown: &PackagesWindow, (name, version): (&str, &str), window: &Window, app: &mut App) -> AnyElement {
        let size = ActiveTheme::of(app).metrics.packages_icon_size;
        let Some(image) = self.image(shown, name, version, app) else {
            return div()
                .flex_none()
                .debug_selector(|| "packages-common-picture".to_owned())
                .child(icon_of_size(PACKAGES_ICON, size, window))
                .into_any_element();
        };
        let (side, scale) = (to_pixels(size), window.scale_factor());
        let common = move || img(icon_asset_path(PACKAGES_ICON, scale)).size(side).into_any_element();
        img(image).flex_none().size(side).with_fallback(common).into_any_element()
    }

    /// Returns the picture of the package `name` in `version`, if there is one that can be drawn.
    fn image(&mut self, shown: &PackagesWindow, name: &str, version: &str, app: &mut App) -> Option<Arc<Image>> {
        let key = (name.to_owned(), version.to_owned());
        if let Some(image) = self.0.get(&key) {
            return Some(Arc::clone(image));
        }
        let picture = shown.pictures().get(name, version)?;
        let (width, height) = picture_size(picture.format, &picture.bytes)?;
        if width.max(height) > LARGEST_SIDE {
            return None;
        }
        if self.0.len() >= MOST_KEPT {
            for (_, image) in self.0.drain() {
                image.remove_asset(app);
            }
        }
        let format = match picture.format {
            PackageIconFormat::Png => ImageFormat::Png,
            PackageIconFormat::Jpeg => ImageFormat::Jpeg,
        };
        let image = Arc::new(Image::from_bytes(format, picture.bytes.to_vec()));
        self.0.insert(key, Arc::clone(&image));
        Some(image)
    }
}

/// Returns how wide and tall the picture in `bytes` says it is, in pixels, or `None` when it does not say.
fn picture_size(format: PackageIconFormat, bytes: &[u8]) -> Option<(u32, u32)> {
    match format {
        PackageIconFormat::Png => {
            let is_header = bytes.starts_with(b"\x89PNG\r\n\x1a\n") && bytes.get(12..16) == Some(b"IHDR".as_slice());
            let number = |place: usize| Some(u32::from_be_bytes(*bytes.get(place..)?.first_chunk()?));
            is_header.then(|| Some((number(16)?, number(20)?))).flatten()
        }
        PackageIconFormat::Jpeg => jpeg_size(bytes),
    }
}

/// Returns the size that the frame header of a JPEG picture names. Each part before it says how long it is.
fn jpeg_size(bytes: &[u8]) -> Option<(u32, u32)> {
    let mut rest = bytes.strip_prefix(&[0xFF, 0xD8])?;
    loop {
        let [0xFF, kind, after @ ..] = rest else { return None };
        // Any number of filling bytes can stand before the kind of a part.
        if *kind == 0xFF {
            rest = rest.get(1..)?;
            continue;
        }
        let is_frame = matches!(kind, 0xC0..=0xCF) && !matches!(kind, 0xC4 | 0xC8 | 0xCC);
        if is_frame {
            let [_, _, _, height_high, height_low, width_high, width_low, ..] = after else { return None };
            return Some((u32::from(u16::from_be_bytes([*width_high, *width_low])), u32::from(u16::from_be_bytes([*height_high, *height_low]))));
        }
        let length = usize::from(u16::from_be_bytes(*after.first_chunk()?));
        // The length counts its own two bytes; less makes no sense, and would never come to an end.
        rest = if length >= 2 { after.get(length..)? } else { return None };
    }
}

#[cfg(test)]
#[path = "../tests/unit/shown_pictures.rs"]
mod tests;
