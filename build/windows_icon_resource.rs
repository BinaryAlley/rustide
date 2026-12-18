//! Embeds the program icon (MAINWIN-037) in Rustide's Windows executables, for the build scripts of the desktop app and
//! the command-line app, which both include this file.
//!
//! `build/export-icons.ps1` packs the icon into `assets/icons/exported/application/rustide.ico`. On Windows this turns
//! that file into a compiled resource file and passes it to the linker, so the executable carries the icon as icon
//! group 1, the one gpui loads for its windows and the one Explorer and the taskbar show. Writing the resource file here
//! avoids needing the Windows SDK's resource compiler.

use std::{
    env, fs,
    io::{self, Write},
    iter,
    path::{Path, PathBuf},
};

use anyhow::{Context, bail};

/// The resource type of one image of an icon.
const ICON_RESOURCE_TYPE: u16 = 3;

/// The resource type of an icon group, which lists the images of one icon.
const ICON_GROUP_RESOURCE_TYPE: u16 = 14;

/// The resource identifier of the program icon's group: the first icon, which gpui and the shell load.
const ICON_GROUP_ID: u16 = 1;

/// The memory flags of an icon image: movable and discardable.
const ICON_MEMORY_FLAGS: u16 = 0x1010;

/// The memory flags of an icon group: movable, pure and discardable.
const ICON_GROUP_MEMORY_FLAGS: u16 = 0x1030;

/// The size of a resource header whose type and name are both numbers.
const RESOURCE_HEADER_SIZE: u32 = 32;

/// The size of an icon file's header.
const ICON_FILE_HEADER_SIZE: usize = 6;

/// The size of one image entry in an icon file's directory.
const ICON_FILE_ENTRY_SIZE: usize = 16;

/// One image of an icon file: its directory entry, less the file offset, and its data.
struct IconImage<'icon> {
    /// The first eight bytes of the image's directory entry: width, height, colors, reserved, planes and bits per pixel.
    entry_start: &'icon [u8],
    /// The image's data, a PNG or bitmap as the icon file holds it.
    data: &'icon [u8],
}

/// Embeds the program icon in the executables of the package being built, when building for Windows with the Microsoft
/// linker; elsewhere, and while the icon is not exported yet, embeds nothing and says why.
///
/// # Errors
///
/// Returns an error when cargo's build environment is incomplete, or the exported icon cannot be read, is not a valid
/// icon file, or its resource file cannot be written.
pub(crate) fn embed_program_icon() -> anyhow::Result<()> {
    let manifest_folder = PathBuf::from(env::var("CARGO_MANIFEST_DIR").context("cargo did not say where the manifest is")?);
    let icon_path = manifest_folder.join("../../assets/icons/exported/application/rustide.ico");
    let mut output = io::stdout().lock();
    writeln!(output, "cargo:rerun-if-changed={}", icon_path.display())?;
    let is_windows = env::var("CARGO_CFG_TARGET_OS").is_ok_and(|target| target == "windows");
    let is_microsoft_linker = env::var("CARGO_CFG_TARGET_ENV").is_ok_and(|environment| environment == "msvc");
    if !is_windows {
        return Ok(());
    }
    if !is_microsoft_linker {
        writeln!(output, "cargo:warning=the program icon is embedded only with the msvc toolchain")?;
        return Ok(());
    }
    if !icon_path.exists() {
        writeln!(output, "cargo:warning=the program icon is not exported yet, so the executable has none: run build/export-icons.ps1")?;
        return Ok(());
    }
    let icon_file = fs::read(&icon_path).with_context(|| format!("cannot read {}", icon_path.display()))?;
    let resources = resource_file(&icon_file).with_context(|| format!("{} is not a valid icon file", icon_path.display()))?;
    let output_folder = PathBuf::from(env::var("OUT_DIR").context("cargo did not give an output folder")?);
    let resource_path = output_folder.join("rustide-icon.res");
    fs::write(&resource_path, resources).with_context(|| format!("cannot write {}", resource_path.display()))?;
    writeln!(output, "cargo:rustc-link-arg-bins={}", path_text(&resource_path)?)?;
    Ok(())
}

/// Returns a compiled resource file holding `icon_file`'s images and the icon group that lists them.
fn resource_file(icon_file: &[u8]) -> anyhow::Result<Vec<u8>> {
    let images = icon_images(icon_file)?;
    let mut resources = Vec::new();
    // A resource file starts with an empty resource that marks it as a 32-bit one.
    push_resource(&mut resources, 0, 0, 0, &[])?;
    let mut group = Vec::new();
    push_u16(&mut group, 0);
    push_u16(&mut group, 1);
    push_u16(&mut group, u16::try_from(images.len()).context("the icon has too many images")?);
    for (index, image) in images.iter().enumerate() {
        let image_id = u16::try_from(index).ok().and_then(|index| index.checked_add(1)).context("the icon has too many images")?;
        push_resource(&mut resources, ICON_RESOURCE_TYPE, image_id, ICON_MEMORY_FLAGS, image.data)?;
        group.extend_from_slice(image.entry_start);
        push_u32(&mut group, u32::try_from(image.data.len()).context("an icon image is too large")?);
        push_u16(&mut group, image_id);
    }
    push_resource(&mut resources, ICON_GROUP_RESOURCE_TYPE, ICON_GROUP_ID, ICON_GROUP_MEMORY_FLAGS, &group)?;
    Ok(resources)
}

/// Returns the images `icon_file` holds, as its directory lists them.
fn icon_images(icon_file: &[u8]) -> anyhow::Result<Vec<IconImage<'_>>> {
    let header = icon_file.get(..ICON_FILE_HEADER_SIZE).context("the file is shorter than an icon file's header")?;
    if read_u16(header, 0)? != 0 || read_u16(header, 2)? != 1 {
        bail!("the header does not mark an icon file");
    }
    let image_count = usize::from(read_u16(header, 4)?);
    if image_count == 0 {
        bail!("the icon holds no images");
    }
    (0..image_count)
        .map(|index| {
            let entry_start = ICON_FILE_HEADER_SIZE.saturating_add(index.saturating_mul(ICON_FILE_ENTRY_SIZE));
            let entry = icon_file.get(entry_start..entry_start.saturating_add(ICON_FILE_ENTRY_SIZE)).context("the image directory is cut short")?;
            let length = usize::try_from(read_u32(entry, 8)?).context("an image is too large")?;
            let offset = usize::try_from(read_u32(entry, 12)?).context("an image offset is too large")?;
            let data = icon_file.get(offset..offset.saturating_add(length)).context("an image reaches past the end of the file")?;
            Ok(IconImage { entry_start: entry.get(..8).context("the image directory is cut short")?, data })
        })
        .collect()
}

/// Appends to `resources` one resource of `resource_type` named `name`, holding `data`, padded to a four-byte boundary.
fn push_resource(resources: &mut Vec<u8>, resource_type: u16, name: u16, memory_flags: u16, data: &[u8]) -> anyhow::Result<()> {
    push_u32(resources, u32::try_from(data.len()).context("a resource is too large")?);
    push_u32(resources, RESOURCE_HEADER_SIZE);
    // A type and a name given by number are each written as 0xFFFF followed by the number.
    push_u16(resources, 0xFFFF);
    push_u16(resources, resource_type);
    push_u16(resources, 0xFFFF);
    push_u16(resources, name);
    push_u32(resources, 0);
    push_u16(resources, memory_flags);
    // The language is left neutral, so the icon is found whatever the user's language.
    push_u16(resources, 0);
    push_u32(resources, 0);
    push_u32(resources, 0);
    resources.extend_from_slice(data);
    let padding = (4 - resources.len() % 4) % 4;
    resources.extend(iter::repeat_n(0, padding));
    Ok(())
}

/// Appends `value` to `bytes` in little-endian order.
fn push_u16(bytes: &mut Vec<u8>, value: u16) {
    bytes.extend_from_slice(&value.to_le_bytes());
}

/// Appends `value` to `bytes` in little-endian order.
fn push_u32(bytes: &mut Vec<u8>, value: u32) {
    bytes.extend_from_slice(&value.to_le_bytes());
}

/// Returns the little-endian number at `offset` in `bytes`.
fn read_u16(bytes: &[u8], offset: usize) -> anyhow::Result<u16> {
    let pair = bytes.get(offset..offset.saturating_add(2)).and_then(|pair| <[u8; 2]>::try_from(pair).ok()).context("a number is cut short")?;
    Ok(u16::from_le_bytes(pair))
}

/// Returns the little-endian number at `offset` in `bytes`.
fn read_u32(bytes: &[u8], offset: usize) -> anyhow::Result<u32> {
    let quad = bytes.get(offset..offset.saturating_add(4)).and_then(|quad| <[u8; 4]>::try_from(quad).ok()).context("a number is cut short")?;
    Ok(u32::from_le_bytes(quad))
}

/// Returns `path` as text for the linker.
fn path_text(path: &Path) -> anyhow::Result<&str> {
    path.to_str().with_context(|| format!("the path {} is not valid Unicode", path.display()))
}
