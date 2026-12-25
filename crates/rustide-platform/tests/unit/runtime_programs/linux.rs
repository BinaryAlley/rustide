//! Unit tests for the list of running .NET programs on Linux.

use std::{env, ffi::OsStr, fs, os::unix::net::UnixListener, path::Path, process, time::SystemTime};

use tempfile::TempDir;

use crate::{
    process_meter::process_files::parse_stat,
    runtime_programs::linux::{name_of, programs_in},
};

/// Covers MEMPROF-011 and MEMPROF-145.
#[test]
fn programs_in_when_an_earlier_process_had_the_number_should_list_only_the_one_that_runs() {
    // Arrange
    let folder = TempDir::new().expect("a temporary folder can be created");
    let stat = fs::read("/proc/self/stat").expect("the system tells about this process");
    let ticks = parse_stat(&stat).expect("the file is as the manual describes").start_ticks;
    let listen = |start: u64| UnixListener::bind(folder.path().join(format!("dotnet-diagnostic-{}-{start}-socket", process::id())));
    let _earlier = listen(ticks - 1).expect("the socket can be created");

    // Act
    let before = programs_in(folder.path()).expect("the folder can be read");
    let _own = listen(ticks).expect("the socket can be created");
    let found = programs_in(folder.path()).expect("the folder can be read");

    // Assert
    let file = env::current_exe().expect("the program knows its file");
    assert_eq!(before, []);
    assert_eq!(found.iter().map(|program| program.process_id).collect::<Vec<u32>>(), [process::id()]);
    assert_eq!(found.first().map(|program| program.name.as_str()), file.file_name().and_then(|name| name.to_str()));
    assert!(found.iter().all(|program| program.start > SystemTime::UNIX_EPOCH));
}

#[test]
fn name_of_when_the_file_is_gone_should_leave_out_what_the_system_adds() {
    // Arrange
    let cases = [("there", "/opt/app/App", Some("App")), ("gone", "/opt/app/App (deleted)", Some("App")), ("no file", "/", None)];

    for (case, path, expected) in cases {
        // Act
        let name = name_of(Path::new(path));

        // Assert
        assert_eq!(name, expected.map(OsStr::new), "case: {case}");
    }
}
