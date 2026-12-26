//! Unit tests for [`EvaluationGate`] (MCPOPTIONS-061, MCPOPTIONS-065 to MCPOPTIONS-067, GITBASE-103).

use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Weak},
};

use rustide_platform::is_same_path;
use tempfile::TempDir;

use crate::{AgentChange, AgentNoteError, EvaluationCause, EvaluationGate, EvaluationRefusal, EvaluationWork, RepositoryFinder, WriteMark};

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

/// A solution on the disk with the project `App/App.csproj`, and the private folder that Rustides share beside it.
struct NotingFolder(TempDir);

impl NotingFolder {
    /// Creates the solution, without a note.
    fn new() -> Self {
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        fs::create_dir_all(folder.path().join("Shop/App")).expect("the folder is writable");
        fs::write(folder.path().join("Shop/Shop.slnx"), "<Solution />").expect("the folder is writable");
        Self(folder)
    }

    /// Returns the path of `name` in the folder of the solution.
    fn path(&self, name: &str) -> PathBuf {
        self.0.path().join("Shop").join(name)
    }

    /// Returns the gate of another Rustide that has the solution open, whose project read `inputs`.
    fn gate(&self, inputs: Option<&[&str]>) -> EvaluationGate {
        let gate = EvaluationGate::default();
        gate.keep_notes(Some(&self.0.path().join("Private")));
        gate.set_solution(Some(&self.path("Shop.slnx")));
        gate.set_projects([self.path("App/App.csproj")]);
        gate.set_inputs(&self.path("App/App.csproj"), inputs.map(|names| names.iter().map(|name| self.path(name)).collect()));
        gate
    }

    /// Returns the change of the file `name`.
    fn change(&self, name: &str) -> AgentChange {
        AgentChange::of_files([self.path(name)])
    }

    /// Returns how many notes there are.
    fn note_count(&self) -> usize {
        fs::read_dir(self.0.path().join("Private/agent-changes")).map_or(0, Iterator::count)
    }

    /// Returns whether a Rustide that knows nothing yet has to wait before it opens the solution by itself.
    fn waits_later(&self) -> bool {
        let gate = EvaluationGate::default();
        gate.keep_notes(Some(&self.0.path().join("Private")));
        let clearance = gate.decide(EvaluationCause::Rustide, EvaluationWork::Load).expect("this gate has seen no write");
        clearance.for_solution(&self.path("Shop.slnx")).still_holds().is_err()
    }
}

/// Covers MCPOPTIONS-067: what counts is noted before it is written and found by another Rustide, for an agent without Open Solutions as for Rustide itself,
/// until a person goes on. Nobody else ends it.
#[test]
fn settle_notes_when_a_person_has_gone_on_should_end_it_for_other_rustides() {
    // Arrange
    let folder = NotingFolder::new();
    let gate = folder.gate(Some(&[]));
    let writing = gate.begin_writing(folder.change("Directory.Build.props"));
    let is_needed = writing.has_to_be_noted();
    let noted = writing.note();
    writing.end();
    let other = folder.gate(Some(&[]));
    let answer = |cause| other.decide(cause, EvaluationWork::Build).expect("this gate has seen no write").still_holds();

    // Act
    let answers = [EvaluationCause::Rustide, RUNNER, TRUSTED, EvaluationCause::Person].map(answer);
    let has_to_look = [EvaluationCause::Rustide, RUNNER, TRUSTED, EvaluationCause::Person]
        .map(|cause| other.decide(cause, EvaluationWork::Build).expect("this gate has seen no write").has_to_look());
    let before = folder.waits_later();
    other.decide(EvaluationCause::Person, EvaluationWork::Load).expect("a person may").accept_changes();
    let is_pending = other.has_notes_to_settle();
    other.settle_notes();

    // Assert
    assert_eq!((is_needed, noted), (true, Ok(())));
    assert_eq!(answers, [Err(EvaluationRefusal::Waits), Err(EvaluationRefusal::NeedsOpenSolutions), Ok(()), Ok(())]);
    assert_eq!(has_to_look, [true, true, true, false]);
    assert_eq!((before, is_pending, other.has_notes_to_settle(), folder.waits_later(), folder.note_count()), (true, true, false, false, 0));
}

/// Covers MCPOPTIONS-067: what is still being written when a person goes on stays noted, and is noted again when another Rustide has taken the note away.
#[test]
fn end_when_a_person_went_on_during_the_write_should_leave_a_note() {
    for is_other in [false, true] {
        // Arrange
        let folder = NotingFolder::new();
        let gate = folder.gate(Some(&[]));
        let writing = gate.begin_writing(folder.change("Directory.Build.props"));
        writing.note().expect("the folder is writable");
        let person = if is_other { folder.gate(Some(&[])) } else { gate };

        // Act
        person.decide(EvaluationCause::Person, EvaluationWork::Load).expect("a person may").accept_changes();
        person.settle_notes();
        let during = folder.waits_later();
        writing.end();

        // Assert
        assert_eq!((during, folder.waits_later()), (!is_other, true), "another Rustide: {is_other}");
    }
}

/// Covers MCPOPTIONS-067: a file that counts only because nobody knows what the projects read is noted until that is known.
#[test]
fn settle_notes_when_the_inputs_become_known_should_go_by_them() {
    for (name, inputs, expected) in [("read", &["shared.xml"][..], true), ("not read", &["other.xml"][..], false)] {
        // Arrange
        let folder = NotingFolder::new();
        let gate = folder.gate(None);
        let writing = gate.begin_writing(folder.change("shared.xml"));
        writing.note().expect("the folder is writable");
        writing.end();
        let before = folder.waits_later();

        // Act
        gate.set_inputs(&folder.path("App/App.csproj"), Some(inputs.iter().map(|input| folder.path(input)).collect()));
        let is_pending = gate.has_notes_to_settle();
        gate.settle_notes();

        // Assert
        assert_eq!((before, is_pending, folder.waits_later()), (true, !expected, expected), "case: {name}");
    }
}

/// Covers MCPOPTIONS-067: a file that no project reads is not noted, and what counts must not be written when it cannot be noted.
#[test]
fn note_when_there_is_no_place_for_notes_should_fail_only_for_what_counts() {
    // Arrange
    let folder = NotingFolder::new();
    fs::write(folder.0.path().join("Private"), "a file where the folder should be").expect("the folder is writable");
    let gate = folder.gate(Some(&["shared.xml"]));
    let changes = [folder.change("App/Customer.cs"), folder.change("shared.xml"), AgentChange::of_unknown_files_in(&folder.path(""))];

    // Act
    let results = changes.map(|change| {
        let writing = gate.begin_writing(change);
        (writing.has_to_be_noted(), writing.note())
    });

    // Assert
    assert_eq!(results, [(false, Ok(())), (true, Err(AgentNoteError::Projects)), (true, Err(AgentNoteError::Projects))]);
}

/// A finder that has every write noted for the same repositories.
#[derive(Debug)]
struct FixedFinder(Vec<PathBuf>);

impl RepositoryFinder for FixedFinder {
    fn repositories_to_note(&self, _paths: &[PathBuf]) -> Vec<PathBuf> {
        self.0.clone()
    }
}

/// Has `gate` note writes for `repositories`, as long as the returned finder is kept.
fn find(gate: &EvaluationGate, repositories: Vec<PathBuf>) -> Arc<FixedFinder> {
    let finder = Arc::new(FixedFinder(repositories));
    let weak: Weak<FixedFinder> = Arc::downgrade(&finder);
    gate.set_repository_finder(weak);
    finder
}

/// Covers GITBASE-103, "Later sessions": a write is noted for the repositories that the finder names, with the folders that agents could use, although no
/// project reads the file. A person who goes on ends that, but not what is written after it.
#[test]
fn forget_repository_when_a_person_goes_on_should_end_what_was_written_before() {
    // Arrange
    let folder = NotingFolder::new();
    let gate = folder.gate(Some(&[]));
    let _finder = find(&gate, vec![folder.path("")]);
    let given = folder.0.path().join("given");
    gate.add_agent_folders([given.clone()]);
    let write = |name: &str| {
        let writing = gate.begin_writing(folder.change(name));
        let noted = (writing.has_to_be_noted(), writing.note());
        writing.end();
        noted
    };
    let is_noted = |name: &str| folder.gate(Some(&[])).repository_note(&folder.path(name)).is_some();

    // Act
    let first = write("App/Customer.cs");
    let found = folder.gate(Some(&[])).repository_note(&folder.path("")).expect("it was noted");
    let (elsewhere, for_the_solution) = (is_noted("App"), folder.waits_later());
    let mark = gate.mark();
    let second = write("App/Customer.cs");
    gate.forget_repository(&folder.path(""), mark);
    let after_the_old_mark = is_noted("");
    gate.forget_repository(&folder.path(""), gate.mark());

    // Assert
    assert_eq!((first, second), ((true, Ok(())), (true, Ok(()))));
    assert!(!found.is_unreadable && found.folders.iter().any(|known| known.ends_with("given")) && found.folders.len() == 2, "{found:?}");
    assert_eq!((elsewhere, for_the_solution), (false, false), "it counts for that repository alone");
    assert_eq!((after_the_old_mark, is_noted("")), (true, false), "what was written after the mark stays");
    assert_eq!(gate.agent_folders().len(), 2, "the solution's and {}", given.display());
}

/// Covers GITBASE-103, "'something was written' when it cannot be read" and "When it cannot be made", and that nothing is noted for no repository.
#[test]
fn note_when_the_repository_cannot_be_noted_should_say_so_only_when_there_is_one() {
    // Arrange
    let folder = NotingFolder::new();
    let notes = folder.0.path().join("Private");
    let gate = folder.gate(Some(&[]));
    let note = |repositories: Vec<PathBuf>| {
        let _finder = find(&gate, repositories);
        gate.begin_writing(folder.change("App/Customer.cs")).note()
    };

    // Act
    let without = (note(Vec::new()), gate.repository_note(&folder.path("")));
    fs::create_dir_all(notes.join("agent-changes")).expect("the folder is writable");
    fs::write(notes.join("agent-changes/repository-0.json"), "").expect("the folder is writable");
    let damaged = gate.repository_note(&folder.path("")).map(|found| found.is_unreadable);
    fs::remove_dir_all(&notes).expect("the folder can be removed");
    fs::write(&notes, "a file where the folder should be").expect("the folder is writable");
    let refused = note(vec![folder.path("")]);

    // Assert
    assert_eq!(without, (Ok(()), None));
    assert_eq!((damaged, refused), (Some(true), Err(AgentNoteError::Repository)));
    let no_notes = EvaluationGate::default();
    assert_eq!((gate.keeps_notes(), no_notes.keeps_notes(), no_notes.repository_note(&folder.path(""))), (true, false, None));
}

/// Covers GITBASE-103: what an agent has written since a moment, and what it is still writing then.
#[test]
fn has_written_since_when_an_agent_writes_should_count_from_its_beginning_to_its_end() {
    // Arrange
    let gate = gate_with(Some(&[]));
    let first = gate.mark();

    // Act
    let before = gate.has_written_since(WriteMark::default());
    let writing = gate.begin_writing(AgentChange::of_files([PathBuf::from("Shop/a.txt")]));
    let during = gate.mark();
    let while_writing = [first, during].map(|mark| gate.has_written_since(mark));
    writing.end();
    let ended = gate.mark();

    // Assert
    assert!(!before);
    assert_eq!(while_writing, [true, true]);
    assert_eq!([first, during, ended].map(|mark| gate.has_written_since(mark)), [true, true, false]);
}

/// Covers MCPOPTIONS-067, "Notes that cannot be deleted": here a folder has the name of a note. A person who has gone on is not asked again in the same
/// session, until an agent writes again. A later session does not know of it.
#[test]
fn settle_notes_when_a_note_cannot_be_deleted_should_end_the_waiting_for_this_session() {
    // Arrange
    let folder = NotingFolder::new();
    fs::create_dir_all(folder.0.path().join("Private/agent-changes/projects-0.json")).expect("the folder is writable");
    let gate = folder.gate(Some(&[]));
    let waits = || gate.decide(EvaluationCause::Rustide, EvaluationWork::Build).and_then(|clearance| clearance.still_holds()).is_err();
    let at_first = waits();

    // Act
    gate.decide(EvaluationCause::Person, EvaluationWork::Load).expect("a person may").accept_changes();
    gate.settle_notes();
    let gone_on = waits();

    // Assert
    let is_later = folder.waits_later();
    let writing = gate.begin_writing(folder.change("Directory.Build.props"));
    writing.note().expect("the folder is writable");
    writing.end();
    assert_eq!((at_first, is_later, waits()), (true, true, true), "at first, in a later session, and after an agent wrote");
    assert!(!gone_on, "a person has gone on, and Rustide waits again");
}
