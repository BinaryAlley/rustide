//! Unit tests for the way files on Windows are held so that nobody changes them.

use std::{
    ffi::OsStr,
    fs::{self, File, FileTimes},
    io,
    os::windows::{
        ffi::OsStrExt as _,
        io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle},
    },
    path::{Path, PathBuf},
    ptr,
    time::SystemTime,
};

use tempfile::TempDir;
use windows_sys::Win32::{
    Foundation::ERROR_SHARING_VIOLATION,
    Storage::FileSystem::{FILE_ATTRIBUTE_NORMAL, FILE_ATTRIBUTE_OFFLINE, SetFileAttributesW},
    System::{
        Memory::{CreateFileMappingW, FILE_MAP_WRITE, MEMORY_MAPPED_VIEW_ADDRESS, MapViewOfFile, PAGE_READWRITE, UnmapViewOfFile},
        WindowsProgramming::DRIVE_FIXED,
    },
};

use crate::{
    FileBytes, NewFileBytes,
    file_bytes::windows::{FIXED_DRIVE, is_unchanging_place},
};

/// Returns what everybody else may do with the file at `path`, each with whether Windows lets them.
fn attempts(path: &Path) -> Vec<(&'static str, bool)> {
    vec![
        ("reading", File::open(path).is_ok()),
        ("writing", File::options().write(true).open(path).is_ok()),
        ("writing at the end", File::options().append(true).open(path).is_ok()),
        ("shortening", File::options().write(true).truncate(true).open(path).is_ok()),
        ("creating anew", File::create(path).is_ok()),
        ("renaming", fs::rename(path, path.with_extension("other")).is_ok()),
        ("deleting", fs::remove_file(path).is_ok()),
    ]
}

/// Returns the only file in `folder`.
fn only_file_in(folder: &Path) -> PathBuf {
    let mut files = fs::read_dir(folder).expect("the folder can be read").map(|entry| entry.expect("the entry can be read").path());
    files.next().expect("there is a file")
}

/// Returns the number that Windows gives `error`.
fn code_of(error: &io::Error) -> Option<u32> {
    error.raw_os_error().map(i32::cast_unsigned)
}

/// Gives the file at `path` the attributes `attributes`.
#[expect(unsafe_code, reason = "setting the attributes of a file is a call into kernel32, which Rust can only make as unsafe code")]
fn set_attributes(path: &Path, attributes: u32) {
    let name: Vec<u16> = OsStr::new(path).encode_wide().chain([0]).collect();
    // SAFETY: `name` ends with a zero and lives during the call.
    let is_done = unsafe { SetFileAttributesW(name.as_ptr(), attributes) };
    assert!(is_done != 0, "the attributes can be set");
}

/// Makes a [`WritableRemainder`] of the file at a path.
type RemainderMaker = fn(&Path) -> WritableRemainder;

/// The right to write a file whose handles are all closed, as another program can have it: a section that is not mapped yet, or a writable view.
enum WritableRemainder {
    /// A section, which can be mapped later.
    Section(OwnedHandle),
    /// A view, where it is.
    View(MEMORY_MAPPED_VIEW_ADDRESS),
}

impl WritableRemainder {
    /// Makes a section of the file at `path`.
    #[expect(unsafe_code, reason = "making a section is a call into kernel32, which Rust can only make as unsafe code")]
    fn section_of(path: &Path) -> Self {
        let file = File::options().read(true).write(true).open(path).expect("the file can be opened");
        // SAFETY: The file is open during the call, and the other pointers may be null.
        let section = unsafe { CreateFileMappingW(file.as_raw_handle(), ptr::null(), PAGE_READWRITE, 0, 0, ptr::null()) };
        assert!(!section.is_null(), "the file can be mapped");
        // SAFETY: The handle was just created, is not null, belongs to nobody else, and is closed with CloseHandle, as `OwnedHandle` does.
        Self::Section(unsafe { OwnedHandle::from_raw_handle(section) })
    }

    /// Makes a view of the file at `path` and closes the section.
    #[expect(unsafe_code, reason = "mapping a file is a call into kernel32, which Rust can only make as unsafe code")]
    fn view_of(path: &Path) -> Self {
        let made = Self::section_of(path);
        let Self::Section(section) = &made else { return made };
        // SAFETY: The section is open during the call. Nobody reads or writes through the view.
        let address = unsafe { MapViewOfFile(section.as_raw_handle(), FILE_MAP_WRITE, 0, 0, 0) };
        assert!(!address.Value.is_null(), "the view can be made");
        Self::View(address)
    }
}

impl Drop for WritableRemainder {
    #[expect(unsafe_code, reason = "giving a view back is a call into kernel32, which Rust can only make as unsafe code")]
    fn drop(&mut self) {
        let Self::View(address) = self else { return };
        // SAFETY: The view was made by this type and is given back only here.
        let is_done = unsafe { UnmapViewOfFile(*address) };
        assert!(is_done != 0, "the view can be given back");
    }
}

/// Covers MEMPROF-120.
#[test]
fn open_when_the_file_is_mapped_should_let_others_only_read_it() {
    // Arrange
    let folder = TempDir::new().expect("a temporary folder can be created");
    let path = folder.path().join("held");
    fs::write(&path, "unchanging").expect("the file can be written");

    // Act
    let opened = FileBytes::open(&path).expect("the file can be opened");

    // Assert
    let allowed: Vec<&str> = attempts(&path).into_iter().filter_map(|(attempt, is_allowed)| is_allowed.then_some(attempt)).collect();
    assert!(opened.is_mapped());
    assert_eq!(allowed, ["reading"]);
    assert_eq!(opened.bytes(), b"unchanging");
}

/// Covers MEMPROF-120.
#[test]
fn finish_when_the_file_is_mapped_should_not_let_others_change_it() {
    // Arrange
    let folder = TempDir::new().expect("a temporary folder can be created");
    let mut file = NewFileBytes::create_in(folder.path(), 10).expect("the file can be created");
    let path = only_file_in(folder.path());
    let allowed_before: Vec<(&str, bool)> = attempts(&path).into_iter().filter(|(attempt, is_allowed)| *is_allowed && *attempt != "reading").collect();
    file.write(b"unchanging").expect("the bytes fit");

    // Act
    let bytes = file.finish().expect("the file is whole");

    // Assert
    let allowed_after: Vec<(&str, bool)> = attempts(&path).into_iter().filter(|(attempt, is_allowed)| *is_allowed && *attempt != "reading").collect();
    assert!(bytes.is_mapped());
    assert_eq!((allowed_before, allowed_after), (Vec::new(), Vec::new()));
    assert_eq!(bytes.bytes(), b"unchanging");
}

#[test]
fn open_when_somebody_can_still_write_the_file_should_return_a_sharing_violation() {
    // Arrange
    let folder = TempDir::new().expect("a temporary folder can be created");
    let path = folder.path().join("written");
    fs::write(&path, "changing").expect("the file can be written");
    let writer = File::options().write(true).open(&path).expect("the file can be opened");

    // Act
    let result = FileBytes::open(&path);

    // Assert
    assert_eq!(result.map(drop).map_err(|error| code_of(&error)), Err(Some(ERROR_SHARING_VIOLATION)));
    writer.set_times(FileTimes::new().set_modified(SystemTime::now())).expect("the writer still has the file");
}

#[test]
fn open_when_somebody_can_write_without_a_handle_should_return_a_sharing_violation() {
    // Arrange
    let folder = TempDir::new().expect("a temporary folder can be created");
    let path = folder.path().join("viewed");
    fs::write(&path, "changing").expect("the file can be written");
    let cases: [(&str, RemainderMaker); 2] = [("a section", WritableRemainder::section_of), ("a view", WritableRemainder::view_of)];

    for (case, make) in cases {
        let remainder = make(&path);

        // Act
        let result = FileBytes::open(&path);

        // Assert
        assert_eq!(result.map(drop).map_err(|error| code_of(&error)), Err(Some(ERROR_SHARING_VIOLATION)), "case: {case}");
        drop(remainder);
        assert_eq!(FileBytes::open(&path).expect("nobody can write it any more").bytes(), b"changing", "case: {case}");
    }
}
#[test]
fn open_when_the_content_may_be_elsewhere_should_read_the_file_and_not_map_it() {
    // Arrange
    let folder = TempDir::new().expect("a temporary folder can be created");
    let path = folder.path().join("offline");
    fs::write(&path, "somewhere else").expect("the file can be written");
    set_attributes(&path, FILE_ATTRIBUTE_OFFLINE);

    // Act
    let opened = FileBytes::open(&path).expect("the file can be read");

    // Assert
    assert!(!opened.is_mapped());
    assert_eq!(opened.bytes(), b"somewhere else");
    drop(opened);
    set_attributes(&path, FILE_ATTRIBUTE_NORMAL);
}

#[test]
fn is_unchanging_place_when_called_should_take_only_fixed_drives_with_a_known_file_system() {
    // Arrange
    let cases = [
        ("a fixed drive with NTFS", FIXED_DRIVE, "NTFS", true),
        ("a fixed drive with ReFS", FIXED_DRIVE, "ReFS", true),
        ("a removable drive", FIXED_DRIVE - 1, "NTFS", false),
        ("a network drive", FIXED_DRIVE + 1, "NTFS", false),
        ("another file system", FIXED_DRIVE, "exFAT", false),
        ("no file system", FIXED_DRIVE, "", false),
    ];
    assert_eq!(FIXED_DRIVE, DRIVE_FIXED);

    for (case, drive, file_system, expected) in cases {
        // Act
        let is_unchanging = is_unchanging_place(drive, file_system);

        // Assert
        assert_eq!(is_unchanging, expected, "case: {case}");
    }
}
