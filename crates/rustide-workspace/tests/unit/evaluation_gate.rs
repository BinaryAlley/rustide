//! Unit tests for [`EvaluationGate`] (MCPOPTIONS-061, MCPOPTIONS-065, MCPOPTIONS-066).

use std::path::{Path, PathBuf};

use rustide_platform::is_same_path;

use crate::{AgentChange, EvaluationCause, EvaluationGate, EvaluationRefusal, EvaluationWork};

/// The project that the tests ask about.
const PROJECT: &str = "Shop/App/App.csproj";

/// An agent for whom Run Programs alone is on.
const RUNNER: EvaluationCause = EvaluationCause::Agent { may_open_solutions: false, may_run_programs: true };

/// An agent without a permission.
const LIMITED: EvaluationCause = EvaluationCause::Agent { may_open_solutions: false, may_run_programs: false };

/// An agent for whom both permissions are on.
const TRUSTED: EvaluationCause = EvaluationCause::Agent { may_open_solutions: true, may_run_programs: true };

/// Returns each kind of work.
fn every_work() -> [EvaluationWork; 4] {
    [EvaluationWork::Load, EvaluationWork::Project(PathBuf::from(PROJECT)), EvaluationWork::Build, EvaluationWork::Run]
}

/// Returns the gate of a solution with [`PROJECT`], whose last evaluation read `inputs`.
fn gate_with(inputs: Option<&[&str]>) -> EvaluationGate {
    let gate = EvaluationGate::default();
    gate.set_projects([PathBuf::from(PROJECT)]);
    gate.set_inputs(Path::new(PROJECT), inputs.map(|paths| paths.iter().map(PathBuf::from).collect()));
    gate
}

/// Notes that an agent has written the file at `path`.
fn write(gate: &EvaluationGate, path: &str) {
    drop(gate.begin_writing(AgentChange::of_files([PathBuf::from(path)])));
}

/// Returns what `gate` answers `cause` for each kind of work.
fn answers(gate: &EvaluationGate, cause: EvaluationCause) -> [Result<(), EvaluationRefusal>; 4] {
    every_work().map(|work| gate.decide(cause, work).map(drop))
}

/// Covers MCPOPTIONS-065 and MCPOPTIONS-066: while no agent has written anything, people and Rustide do everything, and agents what their permissions say.
#[test]
fn decide_when_nothing_was_written_should_go_by_the_permissions() {
    // Arrange
    let gate = gate_with(None);
    let (open, run) = (Err(EvaluationRefusal::NeedsOpenSolutions), Err(EvaluationRefusal::NeedsRunPrograms));

    // Act
    let seen = [EvaluationCause::Person, EvaluationCause::Rustide, TRUSTED, RUNNER, LIMITED].map(|cause| answers(&gate, cause));

    // Assert
    let all = [Ok(()); 4];
    assert_eq!(seen, [all, all, all, [open, Ok(()), Ok(()), Ok(())], [open, Ok(()), run, run]]);
}

/// Covers MCPOPTIONS-061 and MCPOPTIONS-065: a file that the build takes by its name stands in the way of everything but what a person or an agent with Open
/// Solutions starts.
#[test]
fn decide_when_an_agent_has_written_a_build_file_should_refuse_all_who_may_not_open_solutions() {
    // Arrange
    let gate = gate_with(Some(&[]));
    write(&gate, "Shop/Directory.Build.props");
    let open = Err(EvaluationRefusal::NeedsOpenSolutions);

    // Act
    let seen = [EvaluationCause::Person, TRUSTED, EvaluationCause::Rustide, RUNNER].map(|cause| answers(&gate, cause));

    // Assert
    assert_eq!(seen, [[Ok(()); 4], [Ok(()); 4], [Err(EvaluationRefusal::Waits); 4], [open; 4]]);
}

/// Covers MCPOPTIONS-061: another file counts when the last evaluation read it, or when nobody knows what that read.
#[test]
fn decide_when_an_agent_has_written_another_file_should_go_by_what_the_project_was_made_from() {
    // Arrange
    let cases = [
        ("a file that was read", Some(&["Shop/shared.xml"][..]), "Shop/shared.xml", true),
        ("a file that was not read", Some(&["Shop/shared.xml"][..]), "Shop/App/Customer.cs", false),
        ("a file of a project nobody knows", None, "Shop/App/Customer.cs", true),
    ];
    for (name, inputs, written, is_refused) in cases {
        let gate = gate_with(inputs);

        // Act
        write(&gate, written);

        // Assert
        let refusals = [EvaluationWork::Project(PathBuf::from(PROJECT)), EvaluationWork::Build].map(|work| gate.decide(RUNNER, work).is_err());
        assert_eq!(refusals, [is_refused; 2], "case: {name}");
    }
}

/// Covers MCPOPTIONS-061: a file that an agent writes twice, under two spellings, is noted once where both name the same file, and counts under every spelling
/// of it that a project was made from.
#[test]
fn begin_writing_when_a_file_is_written_twice_under_two_spellings_should_note_it_once() {
    // Arrange
    let (first, second) = ("Shop/App/Shared.xml", "SHOP/app/shared.XML");
    let is_same = is_same_path(Path::new(first), Path::new(second));
    let gates = [first, second].map(|input| gate_with(Some(&[input])));

    // Act
    for gate in &gates {
        write(gate, first);
        write(gate, first);
    }
    let after_one_spelling = gates.each_ref().map(|gate| gate.decide(RUNNER, EvaluationWork::Build).is_err());
    for gate in &gates {
        write(gate, second);
    }

    // Assert
    let after_both = gates.each_ref().map(|gate| gate.decide(RUNNER, EvaluationWork::Build).is_err());
    assert_eq!((after_one_spelling, after_both), ([true, is_same], [true, true]));
    let noted = gates.each_ref().map(|gate| gate.0.lock().written.files.len());
    assert_eq!(noted, [if is_same { 1 } else { 2 }; 2]);
}

/// Covers MCPOPTIONS-061: a build file among many others that no project reads counts, whichever of them came first and in whichever write it was.
#[test]
fn decide_when_a_build_file_is_among_many_others_should_refuse_wherever_it_is() {
    let others = || (0..100).map(|index| PathBuf::from(format!("Shop/App/Folder{index}/Same.cs")));
    let build_file = || [PathBuf::from("Shop/Directory.Build.targets")];
    let cases = [
        ("no build file", vec![others().collect::<Vec<_>>()], false),
        ("first", vec![build_file().into_iter().chain(others()).collect()], true),
        ("last", vec![others().chain(build_file()).collect()], true),
        ("in an earlier write", vec![build_file().to_vec(), others().collect()], true),
        ("in a later write", vec![others().collect(), build_file().to_vec()], true),
    ];
    for (name, writes, is_refused) in cases {
        // Arrange
        let gate = gate_with(Some(&["Shop/App/App.csproj"]));

        // Act
        for paths in writes {
            drop(gate.begin_writing(AgentChange::of_files(paths)));
        }

        // Assert
        let refusals = every_work().map(|work| gate.decide(EvaluationCause::Rustide, work).is_err());
        assert_eq!(refusals, [is_refused; 4], "case: {name}");
    }
}

/// Covers MCPOPTIONS-061: a project that the gate has never heard of counts as unknown, so nothing slips through by another spelling.
#[test]
fn decide_when_the_project_is_not_of_the_solution_should_count_every_file() {
    // Arrange
    let gate = gate_with(Some(&[]));
    write(&gate, "Shop/App/Customer.cs");

    // Act
    let result = gate.decide(EvaluationCause::Rustide, EvaluationWork::Project(PathBuf::from("Shop/Other/Other.csproj"))).map(drop);

    // Assert
    assert_eq!(result, Err(EvaluationRefusal::Waits));
}

/// Covers MCPOPTIONS-061: after an operation of Git nobody knows which files changed, so every file counts.
#[test]
fn decide_when_an_agent_has_changed_unknown_files_should_refuse() {
    // Arrange
    let gate = gate_with(Some(&[]));

    // Act
    drop(gate.begin_writing(AgentChange::of_unknown_files()));

    // Assert
    assert_eq!(answers(&gate, EvaluationCause::Rustide), [Err(EvaluationRefusal::Waits); 4]);
}

/// Covers MCPOPTIONS-061: it ends when a person has the whole solution evaluated, but not for what is still being written then.
#[test]
fn accept_changes_when_one_file_is_still_being_written_should_forget_the_others_only() {
    // Arrange
    let gate = gate_with(Some(&[]));
    write(&gate, "Shop/Shared.props");
    let writing = gate.begin_writing(AgentChange::of_files([PathBuf::from("Shop/Shared.targets")]));
    let is_free = || gate.decide(EvaluationCause::Rustide, EvaluationWork::Build).is_ok();
    let accept = |cause, work| gate.decide(cause, work).expect("both may").accept_changes();

    // Act
    accept(EvaluationCause::Person, EvaluationWork::Load);
    let during = is_free();
    drop(writing);
    let after = is_free();
    accept(EvaluationCause::Person, EvaluationWork::Load);

    // Assert
    assert_eq!((during, after, is_free()), (false, false, true));
}

/// Covers MCPOPTIONS-066: a clearance does not keep. What a person asked for goes on, and what an agent or nobody asked for does not once an agent has
/// written a file.
#[test]
fn still_holds_when_an_agent_writes_a_file_meanwhile_should_be_asked_anew() {
    // Arrange
    let gate = gate_with(Some(&[]));
    let clearances =
        [EvaluationCause::Person, RUNNER, EvaluationCause::Rustide].map(|cause| gate.decide(cause, EvaluationWork::Build).expect("nothing is written"));

    // Act
    write(&gate, "Shop/App/App.csproj");

    // Assert
    let held = clearances.each_ref().map(|clearance| clearance.still_holds().is_ok());
    let repeated = clearances.map(|clearance| clearance.for_repeating().is_ok());
    assert_eq!((held, repeated), ([true, false, false], [false; 3]));
}

/// Covers MCPOPTIONS-061: what an agent has done, or a person with one project alone, does not end it.
#[test]
fn accept_changes_when_no_person_has_the_whole_solution_evaluated_should_forget_nothing() {
    // Arrange
    let gate = gate_with(Some(&[]));
    write(&gate, "Shop/Shared.props");
    let cases = [(TRUSTED, EvaluationWork::Load), (TRUSTED, EvaluationWork::Build), (EvaluationCause::Person, EvaluationWork::Project(PROJECT.into()))];
    for (cause, work) in cases {
        // Act
        gate.decide(cause, work.clone()).expect("both may").accept_changes();

        // Assert
        assert!(gate.decide(EvaluationCause::Rustide, EvaluationWork::Build).is_err(), "case: {cause:?}, {work:?}");
    }
}
