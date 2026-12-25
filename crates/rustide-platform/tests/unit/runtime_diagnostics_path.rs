//! Unit tests for [`runtime_diagnostics_path`].

#[cfg(target_os = "linux")]
use std::process;
#[cfg(unix)]
use std::{
    fs,
    os::unix::{fs::symlink, net::UnixListener},
    path::Path,
};

#[cfg(unix)]
use rustix::process::geteuid;
#[cfg(unix)]
use tempfile::TempDir;

use crate::runtime_diagnostics_path;
#[cfg(unix)]
use crate::runtime_diagnostics_path::socket_in;
#[cfg(target_os = "linux")]
use crate::{fixtures::LocalServer, process_meter::process_files::parse_stat};

#[cfg(windows)]
#[test]
fn runtime_diagnostics_path_when_called_should_name_the_documented_pipe() {
    // Act
    let path = runtime_diagnostics_path(42);

    // Assert
    assert_eq!(path, Some(r"\\.\pipe\dotnet-diagnostic-42".into()));
}

#[cfg(unix)]
#[test]
fn runtime_diagnostics_path_when_no_runtime_has_this_number_should_return_none() {
    // Act
    let path = runtime_diagnostics_path(u32::MAX);

    // Assert
    assert_eq!(path, None);
}

/// Covers DIAGTOOLS-114 and MEMPROF-124: everybody can write to the usual folder, so only a real socket of the user, called after this very process, counts.
#[cfg(unix)]
#[test]
fn socket_in_when_others_pretend_should_return_only_the_socket_of_the_process() {
    // Arrange
    let folder = TempDir::new().expect("a temporary folder can be created");
    let place = |name: &str| folder.path().join(name);
    let own = place("dotnet-diagnostic-42-7-socket");
    let _listener = UnixListener::bind(&own).expect("the socket can be created");
    symlink(&own, place("dotnet-diagnostic-44-7-socket")).expect("the link can be created");
    fs::write(place("dotnet-diagnostic-45-7-socket"), "").expect("the file can be written");
    let user = geteuid().as_raw();
    let cases = [
        ("its own", folder.path(), (42, 7), user, Some(own)),
        ("one of another user", folder.path(), (42, 7), user.wrapping_add(1), None),
        ("one of an earlier process with the number", folder.path(), (42, 8), user, None),
        ("a link to a socket", folder.path(), (44, 7), user, None),
        ("a file", folder.path(), (45, 7), user, None),
        ("none", folder.path(), (46, 7), user, None),
        ("no folder", Path::new("/missing/folder"), (42, 7), user, None),
    ];

    for (case, searched, process, wanted_user, expected) in cases {
        // Act
        let found = socket_in(searched, process, wanted_user);

        // Assert
        assert_eq!(found, expected, "case: {case}");
    }
}

/// Covers DIAGTOOLS-114 and MEMPROF-124: the start of the process is what the system says about it.
#[cfg(target_os = "linux")]
#[test]
fn runtime_diagnostics_path_when_an_earlier_process_had_the_number_should_return_only_that_of_the_one_that_runs() {
    // Arrange
    let stat = fs::read("/proc/self/stat").expect("the system tells about this process");
    let ticks = parse_stat(&stat).expect("the file is as the manual describes").start_ticks;
    let listen = |start: u64| LocalServer::start_called(&format!("dotnet-diagnostic-{}-{start}-socket", process::id()));
    let own = listen(ticks).expect("the socket can be created");
    // It is newer, as one is that another program has made to be taken for the runtime.
    let _other = listen(ticks + 1).expect("the socket can be created");

    // Act
    let found = runtime_diagnostics_path(process::id());

    // Assert
    let expected = own.path().to_path_buf();
    drop(own);
    assert_eq!((found, runtime_diagnostics_path(process::id())), (Some(expected), None));
}
