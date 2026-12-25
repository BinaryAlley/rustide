//! Unit tests of where Rustide looks for the programs that its build puts beside it.

use std::{env, fs, path::Path};

use rustide_workspace::HostLaunchOptions;

use super::{CONSOLE_HOOK, console_window_files};

/// Covers DEBUGRUN-145: Rustide looks for the console host and the startup hook where the scripts in `build/` put them: the host under the name of the program
/// that they copy beside this one, and the hook beside the language host, with which it is built and published.
#[test]
fn console_window_files_when_asked_should_be_where_the_build_puts_them() {
    // Arrange
    let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let read = |path: &str| fs::read_to_string(repository.join(path)).expect("the file is in the repository");

    // Act
    let (host, hook) = console_window_files().expect("the system tells where this program is");

    // Assert
    let program = host.file_stem().expect("the host has a name").to_string_lossy().into_owned();
    assert_eq!(host.parent(), env::current_exe().expect("this program is a file").parent());
    for script in ["build/build-rustide.ps1", "build/linux/build-in-container.sh"] {
        assert!(!program.is_empty() && read(script).contains(&program), "{script} does not copy {program}");
    }
    assert_eq!(hook.parent(), HostLaunchOptions::from_environment().host_assembly_path().parent());
    let project = CONSOLE_HOOK.trim_end_matches(".dll");
    assert!(read("host/Rustide.Host/Rustide.Host.csproj").contains(&format!("../{project}/{project}.csproj")), "the hook is not built with the host");
    assert!(repository.join("host").join(project).join(format!("{project}.csproj")).is_file());
}
