//! The [`SourceSettings`] type.

use std::{mem, path::PathBuf, rc::Rc, sync::Arc, time::Duration};

use async_channel::Receiver;
use gpui::{App, AppContext as _, Entity, FutureExt as _, Global, Task};
use rustide_host_protocol::{ListPackageFilesOutcome, ListPackageFilesRequest, MessageFromHost, MessageToHost};
use rustide_text::EncodingDetection;
use rustide_user_interface::{ExitWork, RegistrationError, SolutionService, StatusMessage, refresh_options_page, register_exit_work};
use rustide_workspace::{LanguageHostClient, NugetChange, NugetFiles};

use crate::{
    nuget_file_writer::NugetFileWriter,
    package_host::{PackageAnswer, PackageHost, SILENCE_LIMIT, answered},
    package_trouble::PackageTrouble,
    packages_options::PackageHostConnector,
    source_draft::SourceDraft,
};

/// How long Rustide waits for the configuration files to be written when it exits.
const EXIT_PATIENCE: Duration = Duration::from_secs(5);

/// What is said when something wants to change the files while they are being written.
const STILL_WRITING: &str = "Another change of the package sources is still being written.";

/// The sources of packages as the NuGet configuration files have them, and the changes to them: those that wait for OK in the options window, and those that
/// are being written. There is one for the application.
pub(crate) struct SourceSettings {
    /// What starts the host that names the files. Each reading has a host of its own, which ends right after it, so that none runs on without a window.
    connect: PackageHostConnector,
    /// The solution, whose folder decides which files count.
    solution: Entity<SolutionService>,
    /// The host of the NuGet windows, which follows a change.
    host: Entity<PackageHost>,
    /// What the pages of the options window show.
    pub(crate) draft: SourceDraft,
    /// The reading for the pages, while it is under way.
    reading: Option<Task<()>>,
    /// The files as they were read or written last.
    known: Option<NugetFiles>,
    /// The change that was begun last by a command.
    last_change: Option<SourceChange>,
    /// Closed once what is being written has ended.
    writing: Option<Receiver<()>>,
}

/// A change of the files that a command has begun.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SourceChange {
    /// Its number.
    pub(crate) operation: u64,
    /// How it has ended, once it has: with nothing, or with the reason why nothing was changed.
    pub(crate) outcome: Option<Result<(), String>>,
}

impl Global for SourceSettings {}

impl SourceSettings {
    /// Adds it to `app`. Rustide waits when it exits until the files are written.
    ///
    /// # Errors
    ///
    /// Returns that this was done already.
    pub(crate) fn register(
        app: &mut App,
        connect: PackageHostConnector,
        solution: Entity<SolutionService>,
        host: Entity<PackageHost>,
    ) -> Result<(), RegistrationError> {
        app.set_global(Self { connect, solution, host, draft: SourceDraft::default(), reading: None, known: None, last_change: None, writing: None });
        let finish = Rc::new(|exiting_app: &mut App| {
            let writing = exiting_app.global_mut::<Self>().writing.take();
            exiting_app.background_spawn(async move {
                if let Some(ended) = writing {
                    // Nothing is ever sent: the channel closes when the files are written.
                    if ended.recv().await.is_ok() {
                        tracing::debug!("something was sent where only the end is told");
                    }
                }
                Ok(())
            })
        });
        register_exit_work(app, ExitWork { name: "NuGet configuration files", limit: EXIT_PATIENCE, finish })
    }

    /// Returns the files as they were read or written last.
    pub(crate) const fn known(&self) -> Option<&NugetFiles> {
        self.known.as_ref()
    }

    /// Returns the change that a command has begun last.
    pub(crate) const fn last_change(&self) -> Option<&SourceChange> {
        self.last_change.as_ref()
    }

    /// Reads the files for the pages of the options window, which show them once they are there.
    pub(crate) fn begin_draft(app: &mut App) {
        app.global_mut::<Self>().draft = SourceDraft::default();
        let (writer, _) = NugetFileWriter::now(app);
        let files = Self::read(writer.detection(), app);
        let reading = app.spawn(async move |task_app| {
            let read = files.await;
            task_app.update(|read_app| {
                let this = read_app.global_mut::<Self>();
                this.known = read.as_ref().ok().cloned().or_else(|| this.known.take());
                this.draft.take(read);
                refresh_options_page(read_app);
            });
        });
        app.global_mut::<Self>().reading = Some(reading);
    }

    /// Forgets what was changed on the pages.
    pub(crate) fn drop_draft(app: &mut App) {
        let this = app.global_mut::<Self>();
        this.reading = None;
        this.draft = SourceDraft::default();
    }

    /// Writes what was changed on the pages. The status bar says why when that fails.
    pub(crate) fn accept_draft(app: &mut App) {
        let this = app.global_mut::<Self>();
        this.reading = None;
        let Some((before, after)) = mem::take(&mut this.draft).changed() else { return };
        if this.is_writing() {
            Self::tell_failure(app, STILL_WRITING);
            return;
        }
        if let Err(reason) = NugetFileWriter::check_saved(&before, &after, app) {
            Self::tell_failure(app, &reason);
            return;
        }
        let (writer, following) = NugetFileWriter::now(app);
        let written = app.background_spawn(async move { writer.write(&before, &after).map(|()| after) });
        let (writing, ended) = async_channel::bounded::<()>(1);
        app.global_mut::<Self>().writing = Some(ended);
        app.spawn(async move |task_app| {
            let outcome = written.await;
            drop((following, writing));
            task_app.update(|written_app| {
                if let Err(reason) = Self::take_written(written_app, outcome) {
                    Self::tell_failure(written_app, &reason);
                }
            });
        })
        .detach();
    }

    /// Begins `change` on behalf of whoever is behind what runs right now, and returns its number (OPTNUGET-040). The files are read before, so that it is
    /// made in what they say now. Without a change they are only read.
    ///
    /// # Errors
    ///
    /// Returns that another change is still being written.
    pub(crate) fn begin_change(app: &mut App, change: Option<NugetChange>) -> Result<u64, String> {
        let this = app.global_mut::<Self>();
        if this.is_writing() {
            return Err(STILL_WRITING.to_owned());
        }
        let operation = this.last_change.as_ref().map_or(1, |last| last.operation.saturating_add(1));
        this.last_change = Some(SourceChange { operation, outcome: None });
        let (writing, ended) = async_channel::bounded::<()>(1);
        this.writing = Some(ended);
        let (writer, following) = NugetFileWriter::now(app);
        let reading = Self::read(writer.detection(), app);
        app.spawn(async move |task_app| {
            let changed = reading.await.and_then(|before| {
                let after = change.map_or_else(|| Ok(before.clone()), |wanted| before.with_change(&wanted)).map_err(|error| error.to_string())?;
                Ok((before, after))
            });
            let saved = changed.and_then(|(before, after)| {
                task_app.update(|checking_app| NugetFileWriter::check_saved(&before, &after, checking_app))?;
                Ok((before, after))
            });
            let outcome = match saved {
                Ok((before, after)) => task_app.background_spawn(async move { writer.write(&before, &after).map(|()| after) }).await,
                Err(reason) => Err(reason),
            };
            drop((following, writing));
            task_app.update(|written_app| {
                let taken = Self::take_written(written_app, outcome);
                written_app.global_mut::<Self>().last_change = Some(SourceChange { operation, outcome: Some(taken) });
            });
        })
        .detach();
        Ok(operation)
    }

    /// Returns whether files are being written.
    fn is_writing(&self) -> bool {
        self.writing.as_ref().is_some_and(|ended| !ended.is_closed())
    }

    /// Takes what came of writing. The open NuGet windows read the sources again (OPTNUGET-021).
    fn take_written(app: &mut App, outcome: Result<NugetFiles, String>) -> Result<(), String> {
        let this = app.global_mut::<Self>();
        let files = outcome?;
        if this.known.as_ref() != Some(&files) {
            this.known = Some(files);
            let host = this.host.clone();
            host.update(app, PackageHost::follow_files);
        }
        Ok(())
    }

    /// Says in the status bar that the changes of the pages were not saved, because of `reason`.
    fn tell_failure(app: &mut App, reason: &str) {
        StatusMessage::set(app, format!("The changes of the package sources were not saved. {reason}"));
    }

    /// Reads the files that count now: the host names them, and this process reads them, because what they say does not go through the protocol.
    fn read(detection: EncodingDetection, app: &App) -> Task<Result<NugetFiles, String>> {
        let this = app.global::<Self>();
        let session = this.solution.read(app).session();
        let folder = session.map(|session| session.solution().folder().to_string_lossy().into_owned());
        let connect = Arc::clone(&this.connect);
        let client = LanguageHostClient::with_connection(move || connect());
        let response = client.request(|request_id| MessageToHost::ListPackageFilesRequest(ListPackageFilesRequest { request_id, folder }));
        app.spawn(async move |task_app| {
            let background = task_app.background_executor().clone();
            let answer = answered(response.with_timeout(SILENCE_LIMIT, &background).await);
            client.stop_host("it has named the configuration files");
            let places = places_in(answer).map_err(|trouble| trouble.to_string())?;
            background.spawn(async move { NugetFiles::read(places, detection).map_err(|error| error.to_string()) }).await
        })
    }
}

/// Returns the files that the host has named in `answer`, each with whether it is one for the whole computer.
fn places_in(answer: PackageAnswer) -> Result<Vec<(PathBuf, bool)>, PackageTrouble> {
    let MessageFromHost::ListPackageFilesResponse(response) = &*answer? else { return Err(PackageTrouble::Misunderstood) };
    match &response.outcome {
        ListPackageFilesOutcome::Listed { files } => Ok(files.iter().map(|file| (PathBuf::from(&file.path), file.is_machine_wide)).collect()),
        ListPackageFilesOutcome::Cancelled => Err(PackageTrouble::Cancelled),
        ListPackageFilesOutcome::Failed { failure } => Err(PackageTrouble::Failed(failure.clone())),
    }
}
