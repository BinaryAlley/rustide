//! Integration tests for [`runtime_programs`].

use std::process;

use rustide_platform::runtime_programs;

/// Covers MEMPROF-011.
#[test]
fn runtime_programs_when_this_program_is_not_one_of_dotnet_should_not_list_it() {
    // Act
    let programs = runtime_programs().expect("the system tells who listens");

    // Assert
    assert!(programs.iter().all(|program| program.process_id != process::id()));
    assert!(programs.iter().all(|program| !program.name.is_empty()));
}
