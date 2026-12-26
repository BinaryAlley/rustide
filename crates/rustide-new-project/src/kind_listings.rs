//! The [`KindListings`] type.

use std::path::{Path, PathBuf};

use gpui::{App, AsyncApp, Entity};
use rustide_commands::{CommandArguments, CommandOrigin};
use rustide_host_protocol::OfferedProjectKind;
use rustide_user_interface::{AgentPermissions, CommandDispatcher, FileAccess, SolutionService, StatePart, TextByReader};
use serde_json::{Value, json};

use crate::{
    addition_log::AdditionResult,
    error::CreationProblem,
    kind_request::{ListedKinds, request_kinds},
    kind_state::kind_state,
    plain_folder::plain_folder,
    project_creation_options::ProjectCreationOptions,
    stop_signal::{StopReason, StopSignal},
};

/// What an agent reads in the place of a folder that it may not use.
const OUTSIDE_FOLDER: &str = "a folder outside the folders AI agents may use";

/// The listings of the kinds of projects: the last one of the people, the last one of the agents and that of the dialog, which know nothing of each other
/// (NEWPROJ-091, NEWPROJ-092, NEWPROJ-097).
#[derive(Debug)]
pub(crate) struct KindListings {
    /// The open solution, whose folder is meant when none is named.
    solution: Entity<SolutionService>,
    /// How a host is started.
    options: ProjectCreationOptions,
    /// The listings of people.
    of_people: Listings,
    /// The listings of agents.
    of_agents: Listings,
    /// The listings of the dialog, which no command replaces while it waits (NEWPROJ-103).
    of_dialog: Listings,
}

/// Whose listing is meant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ListingReader {
    /// Whoever runs commands and reads states.
    Origin(CommandOrigin),
    /// The dialog.
    Dialog,
}

/// How the last listing of the dialog is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum DialogListing {
    /// It goes on.
    Running,
    /// It has ended with these kinds.
    Listed(ListedKinds),
    /// Nobody knows the kinds, as this says.
    Failed(TextByReader),
}

/// The listings of people, or those of agents.
#[derive(Debug, Default)]
struct Listings {
    /// The last one.
    last: Option<Listing>,
    /// Its number, or 0.
    last_number: u64,
}

/// A listing.
#[derive(Debug)]
struct Listing {
    /// Its number.
    number: u64,
    /// What is listed.
    wanted: WantedKinds,
    /// Ends it.
    stop: StopSignal,
    /// How it ended, or that it runs.
    result: AdditionResult,
    /// What there is to say about it.
    message: TextByReader,
    /// The kinds, once they are known.
    listed: Option<ListedKinds>,
}

/// Which kinds somebody wants listed.
#[derive(Debug, Clone, PartialEq, Eq)]
struct WantedKinds {
    /// The folder that chooses the SDK.
    folder: PathBuf,
    /// A short name of the only kind that is listed, if one was given.
    kind: Option<String>,
    /// The only language that is listed, if one was given.
    language: Option<String>,
}

impl KindListings {
    /// Creates what lists kinds with hosts that `options` start, for the folder of what is open in `solution` when none is named.
    pub(crate) fn new(solution: &Entity<SolutionService>, options: ProjectCreationOptions) -> Self {
        Self { solution: solution.clone(), options, of_people: Listings::default(), of_agents: Listings::default(), of_dialog: Listings::default() }
    }

    /// Begins the listing that `arguments` name, in the place of the last one of the same reader, and returns its number.
    ///
    /// # Errors
    ///
    /// Returns that no folder is named or known, or that an agent may not use it, going by its name.
    pub(crate) fn list(listings: &Entity<Self>, arguments: &CommandArguments, app: &mut App) -> Result<u64, String> {
        let known = listings.read(app);
        let wanted = WantedKinds::of(arguments, known.solution.read(app))?;
        FileAccess::now(app).check(&wanted.folder, None)?;
        Ok(Self::start(listings, ListingReader::Origin(CommandDispatcher::origin(app)), wanted, app))
    }

    /// Begins the listing of all kinds for `folder` that the dialog shows, in the place of its last one.
    pub(crate) fn list_for_dialog(listings: &Entity<Self>, folder: PathBuf, app: &mut App) {
        Self::start(listings, ListingReader::Dialog, WantedKinds { folder, kind: None, language: None }, app);
    }

    /// Returns how the last listing of the dialog is, with the folder that it is for.
    pub(crate) fn for_dialog(&self) -> Option<(&Path, DialogListing)> {
        let last = self.of_dialog.last.as_ref()?;
        let listing = match (&last.result, &last.listed) {
            (AdditionResult::Running, _) => DialogListing::Running,
            (AdditionResult::Succeeded, Some(listed)) => DialogListing::Listed(listed.clone()),
            (AdditionResult::Succeeded | AdditionResult::Cancelled | AdditionResult::Failed, _) => DialogListing::Failed(last.message.clone()),
        };
        Some((&last.wanted.folder, listing))
    }

    /// Ends the listing of the dialog, which has closed.
    pub(crate) fn stop_for_dialog(&self) {
        if let Some(listing) = &self.of_dialog.last {
            listing.stop.stop(StopReason::Cancelled);
        }
    }

    /// Begins the listing of `wanted` for `reader`, in the place of its last one, and returns its number.
    fn start(listings: &Entity<Self>, reader: ListingReader, wanted: WantedKinds, app: &mut App) -> u64 {
        let origin = CommandDispatcher::origin(app);
        let (access, options, stop) = (FileAccess::now(app), listings.read(app).options.clone(), StopSignal::new());
        let number = listings.update(app, |this, context| {
            context.notify();
            this.of_mut(reader).start(wanted.clone(), stop.clone())
        });
        let listings = listings.clone();
        app.spawn(async move |task_app: &mut AsyncApp| {
            let ended = listed(&options, &wanted, (access, origin), &stop, task_app).await;
            task_app.update(|end_app| {
                listings.update(end_app, |this, context| {
                    this.of_mut(reader).finish(number, ended);
                    context.notify();
                });
            });
        })
        .detach();
        number
    }

    /// Cancels the listing that goes on for whoever is behind what runs now.
    ///
    /// # Errors
    ///
    /// Returns that there is none.
    pub(crate) fn cancel(&self, origin: CommandOrigin) -> Result<(), String> {
        let running = self.of(origin).last.as_ref().filter(|listing| listing.result == AdditionResult::Running);
        let listing = running.ok_or_else(|| "No kinds of projects are being listed.".to_owned())?;
        listing.stop.stop(StopReason::Cancelled);
        Ok(())
    }

    /// Returns the part `part` of the last listing as state, for `origin`, which has `access`.
    pub(crate) fn state_for(&self, origin: CommandOrigin, access: &FileAccess, part: StatePart) -> Value {
        let last = self.of(origin).last.as_ref();
        let kinds: Vec<&OfferedProjectKind> = last.map_or_else(Vec::new, Listing::kinds);
        let has_editions = last.is_some_and(|listing| listing.wanted.kind.is_some());
        let folder = last.map(|listing| match access.check(&listing.wanted.folder, None) {
            Ok(()) => listing.wanted.folder.to_string_lossy().into_owned(),
            Err(_) => OUTSIDE_FOLDER.to_owned(),
        });
        let listed = last.and_then(|listing| listing.listed.as_ref());
        json!({
            "number": last.map(|listing| listing.number),
            "folder": folder,
            "result": last.map_or("none", |listing| listing.result.word()),
            "message": last.map_or("No kinds of projects were listed yet.", |listing| listing.message.for_reader(access)),
            "sdkVersion": listed.map(|known| known.sdk_version.as_str()),
            "leftOutKindCount": listed.map_or(0, |known| known.left_out_kind_count),
            "kindCount": kinds.len(),
            "firstKind": part.start(),
            "kinds": part.read_items(kinds.iter().skip(part.start()).map(|kind| kind_state(kind, has_editions))),
        })
    }

    /// Returns the listings that `origin` has begun and reads.
    const fn of(&self, origin: CommandOrigin) -> &Listings {
        match origin {
            CommandOrigin::Agent(_) => &self.of_agents,
            CommandOrigin::User | CommandOrigin::Rustide => &self.of_people,
        }
    }

    /// Returns the listings that `reader` begins and reads.
    const fn of_mut(&mut self, reader: ListingReader) -> &mut Listings {
        match reader {
            ListingReader::Origin(CommandOrigin::Agent(_)) => &mut self.of_agents,
            ListingReader::Origin(CommandOrigin::User | CommandOrigin::Rustide) => &mut self.of_people,
            ListingReader::Dialog => &mut self.of_dialog,
        }
    }
}

impl Listings {
    /// Ends the last listing if it goes on, and records that one of `wanted` begins, which `stop` ends. Returns its number.
    fn start(&mut self, wanted: WantedKinds, stop: StopSignal) -> u64 {
        if let Some(before) = &self.last {
            before.stop.stop(StopReason::Cancelled);
        }
        self.last_number = self.last_number.saturating_add(1);
        let message = TextByReader::new("Listing the kinds of projects...");
        self.last = Some(Listing { number: self.last_number, wanted, stop, result: AdditionResult::Running, message, listed: None });
        self.last_number
    }

    /// Records how the listing `number` ended, unless another one has taken its place.
    fn finish(&mut self, number: u64, ended: Result<ListedKinds, CreationProblem>) {
        let Some(listing) = self.last.as_mut().filter(|listing| listing.number == number) else { return };
        match ended {
            Ok(listed) => {
                listing.result = AdditionResult::Succeeded;
                listing.message = TextByReader::new(format!("The .NET SDK {} has listed its kinds of projects.", listed.sdk_version));
                listing.listed = Some(listed);
            }
            Err(CreationProblem::Cancelled) => {
                listing.result = AdditionResult::Cancelled;
                listing.message = TextByReader::new("The listing was cancelled.");
            }
            Err(CreationProblem::Failed(message)) => {
                listing.result = AdditionResult::Failed;
                listing.message = message;
            }
        }
    }
}

impl Listing {
    /// Returns the kinds that were wanted, as far as the SDK has them.
    fn kinds(&self) -> Vec<&OfferedProjectKind> {
        let WantedKinds { kind, language, .. } = &self.wanted;
        let is_wanted = |offered: &&OfferedProjectKind| {
            kind.as_ref().is_none_or(|name| is_called(offered, name)) && language.as_ref().is_none_or(|name| is_for_language(offered, name))
        };
        self.listed.iter().flat_map(|listed| &listed.kinds).filter(is_wanted).collect()
    }
}

impl WantedKinds {
    /// Returns what `arguments` name, for the folder of what is open in `solution` when they name none.
    ///
    /// # Errors
    ///
    /// Returns that no folder is named or known.
    fn of(arguments: &CommandArguments, solution: &SolutionService) -> Result<Self, String> {
        let given = |name: &str| arguments.get(name).map(str::trim).filter(|text| !text.is_empty()).map(str::to_owned);
        let open_folder = solution.session().map(|session| session.solution().folder().to_path_buf());
        let folder = match given("folder") {
            Some(text) => plain_folder(&text, open_folder.as_deref()).ok_or("The folder has to be a full path when no solution is open.")?,
            None => open_folder.ok_or("No solution is open, so the folder whose .NET SDK is asked has to be given as folder.")?,
        };
        Ok(Self { folder, kind: given("kind"), language: given("language") })
    }
}

/// Returns whether `name` is one of the short names of `kind`, in any letter case.
pub(crate) fn is_called(kind: &OfferedProjectKind, name: &str) -> bool {
    kind.short_names.iter().any(|known| is_same_word(known, name))
}

/// Returns whether `group` is what the .NET SDK names `kind` by, in any letter case (NEWPROJ-117).
pub(crate) fn is_of_group(kind: &OfferedProjectKind, group: &str) -> bool {
    is_same_word(&kind.group, group)
}

/// Returns whether `kind` is for `language`, in any letter case.
pub(crate) fn is_for_language(kind: &OfferedProjectKind, language: &str) -> bool {
    kind.language.as_ref().is_some_and(|known| is_same_word(known, language))
}

/// Returns whether two words are the same but for their letter case.
pub(crate) fn is_same_word(first: &str, second: &str) -> bool {
    first.to_lowercase() == second.to_lowercase()
}

/// Asks a host for the kinds of `wanted` on behalf of the one with `reader`, its access and its origin.
///
/// # Errors
///
/// Returns why nobody knows them: among others that an agent may not use the place where the folder leads, or that `stop` ended it.
async fn listed(
    options: &ProjectCreationOptions,
    wanted: &WantedKinds,
    reader: (FileAccess, CommandOrigin),
    stop: &StopSignal,
    app: &mut AsyncApp,
) -> Result<ListedKinds, CreationProblem> {
    let ((access, origin), folder) = (reader, wanted.folder.clone());
    let is_for_agent = !access.is_unrestricted();
    if is_for_agent {
        let checked = app.background_executor().spawn(async move { access.check_on_disk(&folder) });
        stop.or_stopped(checked).await?.map_err(CreationProblem::failed)?;
        // It has waited since the agent asked for it (MCPOPTIONS-041).
        let check = |origin_app: &mut App| AgentPermissions::check_going_on(origin_app, &[]);
        app.update(|check_app| CommandDispatcher::run_for(check_app, origin, check)).map_err(CreationProblem::failed)?;
    }
    request_kinds(options, &wanted.folder, is_for_agent, stop, app).await
}
