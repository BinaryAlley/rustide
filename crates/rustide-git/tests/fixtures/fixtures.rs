//! Fixtures for this crate's types, for this crate's tests and, through the `fixtures` feature, other crates' tests.

mod fake_author_image_downloader;
mod fake_operation_runner;
mod fake_program_starter;
mod fake_repository_reader;
mod repository_snapshot;
mod test_repository;

pub use fake_author_image_downloader::FakeAuthorImageDownloader;
pub use fake_operation_runner::{FakeOperation, FakeOperationRunner};
pub use fake_program_starter::{FakeProgramStarter, StartedProgram};
pub use fake_repository_reader::{FakeAnnotationRead, FakeBranchRead, FakeRead, FakeRepositoryReader};
pub use repository_snapshot::{RepositorySnapshotFixture, RepositorySnapshotOverrides};
pub use test_repository::TestRepository;
