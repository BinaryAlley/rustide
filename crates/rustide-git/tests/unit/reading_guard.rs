//! Unit tests for [`ReadingGuard`] (GITBASE-103).

use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

use rustide_workspace::{AgentChange, EvaluationGate, RepositoryFinder as _};

use crate::{
    fixtures::TestRepository,
    reading_guard::{LookedUp, ReadingGuard},
};

/// Returns a repository with the folders `tools` in it and `given` beside it, whose filter `words` runs the script `program`.
fn repository_with_filter(program: &str) -> TestRepository {
    let repository = TestRepository::new().expect("the repository can be created");
    for folder in [repository.path("tools"), given_folder(&repository)] {
        fs::create_dir_all(folder).expect("the folder can be made");
    }
    repository.git(["config", "filter.words.clean", program]).expect("git works");
    repository
}

/// Returns the folder beside `repository`.
fn given_folder(repository: &TestRepository) -> PathBuf {
    repository.root().join("given")
}

/// Returns the gate of a Rustide that keeps its notes beside `repository`.
fn gate(repository: &TestRepository) -> EvaluationGate {
    let gate = EvaluationGate::default();
    gate.keep_notes(Some(&repository.root().join("Private")));
    gate
}

/// Returns the guard of the Rustide with `gate` that reads `repository`.
fn guard(repository: &TestRepository, gate: &EvaluationGate) -> Arc<ReadingGuard> {
    ReadingGuard::new(gate.clone(), Arc::new(repository.program()))
}

/// Has an agent of the Rustide with `gate` write the file at `path`.
fn write(gate: &EvaluationGate, path: &Path) {
    let writing = gate.begin_writing(AgentChange::of_files([path.to_path_buf()]));
    writing.note().expect("the private folder is writable");
    writing.end();
}

/// Covers "When", "When it ends" and "While Run Programs is on for agents, nothing waits, and nothing is ended by that".
#[test]
fn look_up_when_an_agent_has_written_should_wait_until_a_person_goes_on() {
    // Arrange
    let repository = repository_with_filter("sh tools/program.sh");
    let gate = gate(&repository);
    let guard = guard(&repository, &gate);
    let inner = repository.path("tools");
    let look_up = || (guard.look_up(&repository.folder()), guard.look_up(&inner));

    // Act
    let at_first = look_up();
    write(&gate, &repository.path("a.txt"));
    let written = look_up();
    guard.set_may_run_programs(true);
    let (allowed, has_to_look) = (look_up(), guard.has_to_look());
    guard.set_may_run_programs(false);
    let taken_back = look_up();
    let count = guard.release_count();
    guard.go_on([inner.clone()]);
    let gone_on = look_up();
    let later = self::guard(&repository, &self::gate(&repository)).look_up(&repository.folder());
    write(&gate, &repository.path("a.txt"));

    // Assert
    let waits = (LookedUp::Waits, LookedUp::Waits);
    assert!(matches!(at_first, (LookedUp::NobodyWrote(_), LookedUp::NobodyWrote(_))), "{at_first:?}");
    assert_eq!((written, allowed, has_to_look, taken_back), (waits, (LookedUp::MayRead, LookedUp::MayRead), false, waits));
    assert!(guard.release_count() > count, "a person has gone on");
    assert!(matches!((gone_on, later), ((LookedUp::NobodyWrote(_), LookedUp::NobodyWrote(_)), LookedUp::NobodyWrote(_))), "{gone_on:?}, {later:?}");
    assert_eq!(look_up(), waits, "the agent has written again");
}

/// Covers "what agents have written up to then no longer counts": what is still being written does.
#[test]
fn go_on_when_an_agent_is_writing_should_go_on_waiting() {
    // Arrange
    let repository = repository_with_filter("sh tools/program.sh");
    let gate = gate(&repository);
    let guard = guard(&repository, &gate);
    let writing = gate.begin_writing(AgentChange::of_files([repository.path("a.txt")]));
    writing.note().expect("the private folder is writable");

    // Act
    guard.go_on([repository.folder()]);
    let during = guard.look_up(&repository.folder());
    writing.end();
    let after = guard.look_up(&repository.folder());
    let later = self::guard(&repository, &self::gate(&repository)).look_up(&repository.folder());

    // Assert
    assert_eq!([during, after, later], [LookedUp::Waits; 3]);
}

/// Covers a program in a folder that an agent was given beside the work tree, also in a later session that knows of it by the note alone, and a folder that
/// nobody was given.
#[test]
fn look_up_when_the_program_lies_beside_the_work_tree_should_go_by_the_folders_of_agents() {
    for is_given in [true, false] {
        // Arrange
        let repository = repository_with_filter("sh ../given/program.sh");
        let gate = gate(&repository);
        let guard = guard(&repository, &gate);
        gate.add_agent_folders(is_given.then(|| given_folder(&repository)));

        // Act
        write(&gate, &repository.path("a.txt"));
        let now = guard.look_up(&repository.folder());
        let later = self::guard(&repository, &self::gate(&repository)).look_up(&repository.folder());

        // Assert
        assert_eq!(now, if is_given { LookedUp::Waits } else { LookedUp::MayRead }, "given: {is_given}");
        assert_eq!(later == LookedUp::Waits, is_given, "given: {is_given}");
    }
}

/// Covers "'something was written' when it cannot be read": then nobody knows which folders the agent had, so every program that is named by a path counts.
#[test]
fn look_up_when_a_note_is_damaged_should_count_every_named_program() {
    // Arrange
    let repository = repository_with_filter("sh ../given/program.sh");
    let notes = repository.root().join("Private").join("agent-changes");
    fs::create_dir_all(&notes).expect("the folder can be made");
    fs::write(notes.join("repository-0.json"), "").expect("the folder is writable");

    // Act
    let looked_up = guard(&repository, &gate(&repository)).look_up(&repository.folder());

    // Assert
    assert_eq!(looked_up, LookedUp::Waits);
}

/// Covers a folder in no repository, for which Git runs nothing.
#[test]
fn look_up_when_there_is_no_repository_should_let_rustide_read() {
    // Arrange
    let repository = repository_with_filter("sh tools/program.sh");
    let gate = gate(&repository);
    let guard = guard(&repository, &gate);
    write(&gate, &repository.path("a.txt"));

    // Act
    let looked_up = guard.look_up(&given_folder(&repository));

    // Assert
    assert_eq!(looked_up, LookedUp::MayRead);
}

/// Covers "A note is made only when such a program is configured at that moment": for the repository of the file, wherever that is going to be, and for the one
/// that is shown.
#[test]
fn repositories_to_note_when_paths_are_in_different_places_should_name_the_repositories_with_a_program() {
    for (program, has_program) in [("sh tools/program.sh", true), ("cat", false)] {
        // Arrange
        let repository = repository_with_filter(program);
        let guard = guard(&repository, &gate(&repository));
        let expected = usize::from(has_program);

        // Act
        let outside = guard.repositories_to_note(&[given_folder(&repository).join("a.txt")]).len();
        let inside = guard.repositories_to_note(&[repository.path("tools/new/folder/a.txt"), repository.path("a.txt")]).len();
        guard.show(Some(&repository.path("tools")));
        let shown = guard.repositories_to_note(&[given_folder(&repository).join("a.txt")]).len();
        guard.show(None);
        let hidden = guard.repositories_to_note(&[]).len();

        // Assert
        assert_eq!([outside, inside, shown, hidden], [0, expected, expected, 0], "case: {program}");
    }
}

/// Covers GITBASE-103, "Without Git": when Git cannot be started, it runs no program either. So Rustide does not wait for a person, but reads, which says that
/// Git is missing.
#[test]
fn look_up_when_git_cannot_be_started_should_let_rustide_read() {
    // Arrange
    let repository = repository_with_filter("sh tools/program.sh");
    let gate = gate(&repository);
    let missing = repository.program_at(repository.root().join("no-git-here"));
    let guard = ReadingGuard::new(gate.clone(), Arc::new(missing));
    write(&gate, &repository.path("a.txt"));

    // Act
    let looked_up = guard.look_up(&repository.folder());

    // Assert
    assert_eq!(looked_up, LookedUp::MayRead);
}

/// Covers GITBASE-103, "When it ends", with MCPOPTIONS-067, "Notes that cannot be deleted": here a folder has the name of a note. A person who has gone on is
/// not asked again in the same session, until an agent writes again. A later session does not know of it.
#[test]
fn go_on_when_a_note_cannot_be_deleted_should_end_the_waiting_for_this_session() {
    // Arrange
    let repository = repository_with_filter("sh tools/program.sh");
    fs::create_dir_all(repository.root().join("Private/agent-changes/repository-0.json")).expect("the folder can be made");
    let gate = gate(&repository);
    let guard = guard(&repository, &gate);
    let at_first = guard.look_up(&repository.folder());

    // Act
    guard.go_on([repository.folder()]);
    let gone_on = [(); 2].map(|()| guard.look_up(&repository.folder()));

    // Assert
    let later = self::guard(&repository, &self::gate(&repository)).look_up(&repository.folder());
    write(&gate, &repository.path("a.txt"));
    assert_eq!([at_first, later, guard.look_up(&repository.folder())], [LookedUp::Waits; 3], "at first, in a later session, and after an agent wrote");
    assert!(gone_on.iter().all(|answer| *answer != LookedUp::Waits), "a person has gone on, and Rustide waits again: {gone_on:?}");
}
