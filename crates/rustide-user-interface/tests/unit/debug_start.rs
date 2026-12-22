//! Unit tests for [`DebugStart`].

use std::{collections::BTreeMap, path::PathBuf};

use rustide_debug_adapter::{DebugAdapterError, LaunchRequest};

use crate::DebugStart;

/// A start is written with what it starts and for which start, so that a log tells them; how its debugger is started is no text and is left out.
#[test]
fn fmt_when_a_start_is_written_should_tell_the_number_the_project_and_the_program() {
    // Arrange
    let launch = LaunchRequest {
        program: "Zeta.exe".to_owned(),
        arguments: vec!["--fast".to_owned()],
        working_directory: "bin".to_owned(),
        environment: BTreeMap::new(),
        should_stop_at_entry: false,
        is_limited_to_user_code: true,
        should_step_over_properties: true,
    };
    let start = DebugStart {
        number: 7,
        project: PathBuf::from("Zeta.csproj"),
        name: "Zeta".to_owned(),
        launch,
        connect: Box::new(|| Err(DebugAdapterError::StartFailed { reason: "this debugger is never started".to_owned() })),
    };

    // Act
    let written = format!("{start:?}");

    // Assert
    for part in ["DebugStart", "number: 7", "Zeta.csproj", "name: \"Zeta\"", "Zeta.exe", "--fast"] {
        assert!(written.contains(part), "{part} is missing: {written}");
    }
    assert!(written.ends_with(".. }"), "what is left out is marked: {written}");
}
