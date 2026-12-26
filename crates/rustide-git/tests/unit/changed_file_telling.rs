//! Unit tests for [`ChangedFileTelling`].

use std::{fs, path::PathBuf, slice, sync::Arc};

use gpui::TestAppContext;
use rustide_workspace::{AgentChange, EvaluationGate, fixtures::FakeLanguageHost};

use crate::{
    RepositoryReader, RepositoryReading, RepositorySnapshot,
    changed_file_telling::{ChangedFileTelling, ToldFiles},
    fixtures::{RepositorySnapshotFixture, TestRepository},
    reading_guard::ReadingGuard,
    repository_state::RepositoryState,
    untold_operations::UntoldOperations,
    work_tree_before::WorkTreeBefore,
};

/// Reads `repository`.
fn read(repository: &TestRepository) -> Option<RepositoryReading> {
    let running = repository.program().start_read(&repository.folder());
    running.result.recv_blocking().ok()
}

/// Returns a repository in which the operation 1 has written `a.cs`, with that operation, after which the language host was told of `told_since`.
fn ended_operation(told_since: &[PathBuf]) -> (TestRepository, UntoldOperations) {
    let repository = TestRepository::new().expect("git works");
    repository.commit_file("a.cs", "class A;\n").expect("git works");
    let state = RepositoryState::Reading.after_read(read(&repository)).expect("a first read is always new");
    let mut operations = UntoldOperations::default();
    operations.start(1, WorkTreeBefore::look(Arc::new(state)));
    operations.take_told(&[], &Arc::from(told_since));
    repository.write("a.cs", "class Written;\n").expect("the folder is writable");
    operations.end(1);
    (repository, operations)
}

/// Tells of `operations` in `repository` after a read that found `after`.
fn tell(repository: &TestRepository, operations: &UntoldOperations, after: Option<&RepositorySnapshot>) -> ToldFiles {
    let context = TestAppContext::single();
    context.executor().allow_parking();
    let reader: Arc<dyn RepositoryReader> = Arc::new(repository.program());
    let telling = ChangedFileTelling::start(FakeLanguageHost::default().client(), &reader, operations.ended(), &context.executor());
    context.foreground_executor().block_test(telling.finish(after))
}

/// Covers DIAG-016: the files of the operation are told of, and those that the language host heard of meanwhile once more.
#[test]
fn finish_when_the_repository_was_read_should_tell_of_the_files() {
    // Arrange
    let earlier = PathBuf::from("earlier.cs");
    let (repository, operations) = ended_operation(slice::from_ref(&earlier));
    let after = read(&repository);

    // Act
    let told = tell(&repository, &operations, after.as_ref().and_then(RepositoryReading::snapshot));

    // Assert
    assert_eq!(told.numbers, [1]);
    assert!(told.paths.len() == 2 && told.paths.contains(&earlier) && told.paths.contains(&repository.path("a.cs")), "{told:?}");
}

/// Covers DIAG-016: when another repository is shown by now, the one of the operation is read for its files.
#[test]
fn finish_when_another_repository_was_read_should_read_the_one_of_the_operation() {
    // Arrange
    let (repository, operations) = ended_operation(&[]);
    let other = RepositorySnapshotFixture::default().create();

    // Act
    let told = tell(&repository, &operations, Some(&other));

    // Assert
    assert_eq!((told.numbers, told.paths.to_vec()), (vec![1], vec![repository.path("a.cs")]));
}

/// Covers DIAG-016: an operation whose repository cannot be read is left for the next read, and nothing is told.
#[test]
fn finish_when_the_repository_cannot_be_read_should_leave_the_operation() {
    // Arrange
    let (repository, operations) = ended_operation(&[]);
    fs::rename(repository.path(".git"), repository.root().join("away")).expect("the folder can be renamed");

    // Act
    let told = tell(&repository, &operations, None);

    // Assert
    assert_eq!((told.numbers.len(), told.paths.len()), (0, 0));
}

/// Covers GITBASE-103 and DIAG-016: Git would run a program for reading the other repository that an agent could have changed, so the files of the operation
/// there wait until a person has gone on in it.
#[test]
fn finish_when_the_other_repository_may_not_be_read_should_leave_the_operation_until_a_person_goes_on() {
    // Arrange
    let (repository, operations) = ended_operation(&[]);
    repository.git(["config", "filter.words.clean", "sh tools/program.sh"]).expect("git works");
    let gate = EvaluationGate::default();
    let guard = ReadingGuard::new(gate.clone(), Arc::new(repository.program()));
    gate.begin_writing(AgentChange::of_files([repository.path("a.txt")])).end();
    let other = RepositorySnapshotFixture::default().create();
    let context = TestAppContext::single();
    context.executor().allow_parking();
    let tell_guarded = || {
        let reader: Arc<dyn RepositoryReader> = Arc::new(repository.program());
        let telling = ChangedFileTelling::start(FakeLanguageHost::default().client(), &reader, operations.ended(), &context.executor());
        context.foreground_executor().block_test(telling.guarded_by(Arc::clone(&guard)).finish(Some(&other)))
    };

    // Act
    let waiting = tell_guarded();
    guard.go_on([repository.folder()]);
    let gone_on = tell_guarded();

    // Assert
    assert_eq!((waiting.numbers.len(), waiting.paths.len()), (0, 0));
    assert_eq!((gone_on.numbers, gone_on.paths.to_vec()), (vec![1], vec![repository.path("a.cs")]));
}
