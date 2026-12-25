//! Unit tests for the list of running .NET programs on Windows.

use std::{
    env, io,
    process::{self, Command, Stdio},
    time::{Duration, SystemTime},
};

use crate::{
    RuntimeProgram,
    fixtures::LocalServer,
    runtime_programs::windows::{programs, time_of},
};

/// The number of the process that is the system itself. It runs always and belongs to no user.
const SYSTEM_PROCESS: u32 = 4;

/// The first of many numbers that no process has, because all that Windows gives are multiples of 4.
const FIRST_MISSING_PROCESS: u32 = 4_000_000_001;

/// Listens where the runtime of the process with the number `process_id` would.
fn listen_for(process_id: u32) -> io::Result<LocalServer> {
    LocalServer::start_called(&format!("dotnet-diagnostic-{process_id}"))
}

/// Returns the program with the number `process_id` in the list.
fn listed(process_id: u32) -> Option<RuntimeProgram> {
    programs().expect("the pipes can be listed").into_iter().find(|program| program.process_id == process_id)
}

/// Covers MEMPROF-011 and MEMPROF-145.
#[test]
fn programs_when_a_program_of_the_user_listens_should_tell_its_name_and_start() {
    // Arrange
    let process_id = process::id();
    let before = listed(process_id);
    let server = listen_for(process_id).expect("the pipe can be created");

    // Act
    let while_listening = listed(process_id);

    // Assert
    drop(server);
    let file = env::current_exe().expect("the program knows its file");
    let program = while_listening.expect("the program is listed");
    assert_eq!(before, None);
    assert_eq!(Some(program.name.as_str()), file.file_name().and_then(|name| name.to_str()));
    assert!(program.start <= SystemTime::now());
    assert!(program.start > SystemTime::UNIX_EPOCH);
    assert_eq!(listed(process_id), None);
}

/// Covers MEMPROF-012.
#[test]
fn programs_when_the_program_belongs_to_somebody_else_should_leave_it_out() {
    // Arrange
    let _server = listen_for(SYSTEM_PROCESS).expect("the pipe can be created");

    // Act
    let system = listed(SYSTEM_PROCESS);

    // Assert
    assert_eq!(system, None);
}

#[test]
fn programs_when_the_program_has_ended_should_leave_it_out() {
    // Arrange
    let mut program = Command::new("findstr").arg("nothing").stdin(Stdio::piped()).stdout(Stdio::null()).spawn().expect("the program starts");
    let _server = listen_for(program.id()).expect("the pipe can be created");
    let while_running = listed(program.id());
    drop(program.stdin.take());
    program.wait().expect("the program ends with its input");

    // Act
    let after_the_end = listed(program.id());

    // Assert
    assert!(while_running.is_some());
    assert_eq!(after_the_end, None);
}

#[test]
fn programs_when_there_are_thousands_of_false_names_should_list_only_the_true_one() {
    // Arrange
    let numbers = (FIRST_MISSING_PROCESS..).step_by(4).take(2_000);
    let false_ones: Vec<LocalServer> = numbers.map(|number| listen_for(number).expect("the pipe can be created")).collect();
    let _true_one = listen_for(process::id()).expect("the pipe can be created");

    // Act
    let found = programs().expect("the pipes can be listed");

    // Assert
    drop(false_ones);
    assert!(found.iter().any(|program| program.process_id == process::id()));
    assert!(found.iter().all(|program| program.process_id < FIRST_MISSING_PROCESS));
    assert!(found.windows(2).all(|pair| pair[0].process_id < pair[1].process_id));
}

#[test]
fn time_of_when_called_should_count_from_1601() {
    // Arrange
    let from_1601_to_1970 = Duration::from_hours(134_774 * 24);
    let cases = [("1970", from_1601_to_1970, Some(SystemTime::UNIX_EPOCH)), ("1601", Duration::ZERO, None)];

    for (case, since_1601, expected) in cases {
        // Act
        let time = time_of(since_1601);

        // Assert
        assert_eq!(time, expected, "case: {case}");
    }
}
