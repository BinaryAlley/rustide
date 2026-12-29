//! The [`PackageHost`] type.

use std::{collections::VecDeque, sync::Arc, time::Duration};

use async_channel::{Receiver, Sender};
use gpui::{App, AppContext as _, Context, FutureExt as _, Task};
use rustide_commands::CommandOrigin;
use rustide_host_protocol::{
    DescribePackageOutcome, ListPackageSourcesRequest, ListPackageVersionsOutcome, MessageFromHost, MessageToHost, OtherProjectChange, PackageSource,
    ReadPackageTextOutcome, RequestId,
};
use rustide_user_interface::{AgentPermissions, SolutionState};
use rustide_workspace::{LanguageHostClient, PendingAnswers, PendingResponse, RememberedPackageChoices};

use crate::{
    package_answers::read_sources, package_question::PackageQuestion, package_trouble::PackageTrouble, packages_options::PackageHostConnector,
    packages_permission::ASK_PACKAGE_SOURCES, planned_change::PlannedChange,
};

/// How many requests the host works on at the same time (NUGET-046). The others wait here, where they cost nothing to give up.
const MOST_RUNNING: usize = 8;

/// How many of them may be for marks and pictures, so that a slow source never keeps a search waiting.
const MOST_RUNNING_BEHIND: usize = 6;

/// How long the host may say nothing about a request (NUGET-070). It gives every source less time.
pub(crate) const SILENCE_LIMIT: Duration = Duration::from_secs(60);

/// How many answers are kept for when a package is selected again.
const MOST_KEPT: usize = 64;

/// What the host answered, or why there is no answer.
pub(crate) type PackageAnswer = Result<Arc<MessageFromHost>, PackageTrouble>;

/// The host for packages, which all NuGet windows share (NUGET-046). It runs from the first question until [`Self::end`].
///
/// Right before a question goes out that names a source, every agent that waits for its answer needs Ask Package Sources once more (NUGET-043,
/// MCPOPTIONS-041). Two windows that ask the same share one request, which is cancelled when nobody waits for it any more.
pub(crate) struct PackageHost {
    /// What starts a host.
    connect: PackageHostConnector,
    /// The folder of the solution, whose configuration counts. Without a solution nothing is asked.
    folder: Option<String>,
    /// The host, from the first question on until it stops.
    client: Option<LanguageHostClient>,
    /// Whether the running host has answered once. Until then no source is asked, so that no time passes between looking at the permission and sending.
    is_ready: bool,
    /// The sources in the order of the configuration, or why they are not known, once they were asked for.
    sources: Option<Result<Arc<[PackageSource]>, PackageTrouble>>,
    /// The request for the sources, while it is under way.
    listing: Option<Task<()>>,
    /// What was asked and not answered yet, in the order in which it was.
    asked: Vec<AskedQuestion>,
    /// Answers that may be wanted again, the latest last.
    kept: VecDeque<(PackageQuestion, Arc<MessageFromHost>)>,
    /// What was chosen last in the windows of the solution, once it is known (NUGET-007).
    choices: Option<RememberedPackageChoices>,
    /// The task that writes that. A later one waits for it.
    saving: Option<Task<()>>,
    /// The number of the question asked last.
    last_number: u64,
    /// Where whoever does not wait any more says so.
    leaving: Sender<()>,
    /// The task that then cancels what nobody waits for.
    _sweeping: Task<()>,
}

/// A question with those who wait for its answer.
struct AskedQuestion {
    /// Identifies it.
    number: u64,
    /// The question.
    question: PackageQuestion,
    /// Those who wait.
    waiters: Vec<Waiter>,
    /// The request, once it was sent. Dropping it cancels it at the host.
    request: Option<Task<()>>,
}

/// Somebody who waits for an answer.
struct Waiter {
    /// Where the answer goes.
    sender: Sender<PackageAnswer>,
    /// On whose behalf it was asked.
    origin: CommandOrigin,
}

impl Waiter {
    /// Gives the answer.
    fn tell(&self, answer: PackageAnswer) {
        if self.sender.try_send(answer).is_err() {
            tracing::debug!("nobody waits for an answer about packages any more");
        }
    }

    /// Checks that `question` may go out for this waiter now.
    ///
    /// # Errors
    ///
    /// Returns the refusal for an agent without the permission.
    fn check(&self, question: &PackageQuestion, app: &App) -> Result<(), PackageTrouble> {
        if question.source().is_none() {
            return Ok(());
        }
        AgentPermissions::check_going_on_for(app, self.origin, &[&ASK_PACKAGE_SOURCES]).map_err(PackageTrouble::NotAllowed)
    }
}

/// An answer that will come. Dropping it gives the question up.
#[derive(Debug)]
pub(crate) struct PendingPackageAnswer {
    /// Where the answer arrives.
    receiver: Receiver<PackageAnswer>,
    /// Where the host is told that nobody waits here any more.
    leaving: Sender<()>,
}

impl PendingPackageAnswer {
    /// Waits for the answer.
    ///
    /// # Errors
    ///
    /// Returns why there is none.
    pub(crate) async fn wait(self) -> PackageAnswer {
        self.receiver.recv().await.unwrap_or(Err(PackageTrouble::Cancelled))
    }
}

impl Drop for PendingPackageAnswer {
    fn drop(&mut self) {
        self.receiver.close();
        if self.leaving.try_send(()).is_err() {
            tracing::debug!("the host for packages is gone, or knows already that somebody left");
        }
    }
}

impl PackageHost {
    /// Creates the service, which gets each host from `connect` and starts none yet.
    pub(crate) fn new(connect: PackageHostConnector, context: &Context<'_, Self>) -> Self {
        // One waiting message is enough, because everything is looked at then.
        let (leaving, left) = async_channel::bounded(1);
        let sweeping = context.spawn(async move |host, task_context| {
            while left.recv().await.is_ok() {
                if host.update(task_context, Self::sweep).is_err() {
                    break;
                }
            }
        });
        Self {
            connect,
            folder: None,
            client: None,
            is_ready: false,
            sources: None,
            listing: None,
            asked: Vec::new(),
            kept: VecDeque::new(),
            choices: None,
            saving: None,
            last_number: 0,
            leaving,
            _sweeping: sweeping,
        }
    }

    /// Begins to work for the solution in `folder`. A host for another one is ended, because its first request has decided which SDK it uses (NUGET-049).
    pub(crate) fn begin(&mut self, folder: String, context: &mut Context<'_, Self>) {
        if self.folder.as_ref() != Some(&folder) {
            self.end(context);
            self.folder = Some(folder);
        }
        self.start(context);
    }

    /// Returns the sources in the order of the configuration, or why they are not known. `None` says that they come soon.
    pub(crate) const fn sources(&self) -> Option<&Result<Arc<[PackageSource]>, PackageTrouble>> {
        self.sources.as_ref()
    }

    /// Returns what was chosen last in the windows of the solution, if it is known.
    pub(crate) const fn choices(&self) -> Option<&RememberedPackageChoices> {
        self.choices.as_ref()
    }

    /// Returns what was chosen last in the windows of the solution. `read` is that from before, unless something was chosen since.
    pub(crate) fn choices_or(&mut self, read: RememberedPackageChoices) -> RememberedPackageChoices {
        self.choices.get_or_insert(read).clone()
    }

    /// Remembers `choices` for the solution. They are written in the background, one after the other.
    pub(crate) fn remember(&mut self, choices: RememberedPackageChoices, context: &mut Context<'_, Self>) {
        let (folder, before) = (SolutionState::folder(context), self.saving.take());
        self.choices = Some(choices.clone());
        self.saving = Some(context.background_spawn(async move {
            if let Some(before) = before {
                before.await;
            }
            if let Some(Err(error)) = folder.map(|folder| choices.write(&folder)) {
                tracing::warn!(%error, "what was chosen in the NuGet window is not remembered");
            }
        }));
    }

    /// Ends the host because Rustide exits, and returns what is ready once the choices are written.
    pub(crate) fn finish(&mut self, context: &mut Context<'_, Self>) -> Task<()> {
        self.end(context);
        self.saving.take().unwrap_or_else(|| Task::ready(()))
    }

    /// Asks `question` on behalf of `origin`. An agent without the permission gets the refusal as its answer, and nothing goes out for it.
    pub(crate) fn ask(&mut self, question: PackageQuestion, origin: CommandOrigin, context: &mut Context<'_, Self>) -> PendingPackageAnswer {
        let (sender, receiver) = async_channel::bounded(1);
        let waiter = Waiter { sender, origin };
        let pending = PendingPackageAnswer { receiver, leaving: self.leaving.clone() };
        if let Err(refusal) = waiter.check(&question, context) {
            waiter.tell(Err(refusal));
        } else if let Some((_, answer)) = self.kept.iter().find(|(kept, _)| *kept == question) {
            waiter.tell(Ok(Arc::clone(answer)));
        } else if let Some(asked) = self.asked.iter_mut().find(|asked| asked.question == question) {
            asked.waiters.push(waiter);
        } else {
            self.last_number = self.last_number.saturating_add(1);
            self.asked.push(AskedQuestion { number: self.last_number, question, waiters: vec![waiter], request: None });
            self.start(context);
            self.send_waiting(context);
        }
        pending
    }

    /// Tries `plan` out, while the same change does `others` in other projects (NUGET-053, NUGET-098), after whoever calls this has looked at the permissions.
    /// Its output comes first and its response last, and no time limit holds, because packages are downloaded. Dropping the answers cancels it. Without a
    /// solution there are none.
    pub(crate) fn try_out(&mut self, plan: &PlannedChange, others: Vec<OtherProjectChange>, context: &mut Context<'_, Self>) -> Option<PendingAnswers> {
        self.start(context);
        let (client, folder) = (self.client.as_ref()?, self.folder.clone()?);
        Some(client.request_answers(|request_id| plan.to_message(request_id, folder, others)))
    }

    /// Tells the host that a batch of the output of the request `request_id` was taken, so that it sends more.
    pub(crate) fn take_output(&self, request_id: RequestId) {
        if let Some(client) = &self.client {
            client.take_output(request_id);
        }
    }

    /// Notes that the host has stopped while it tried a change out, because of `trouble`. The next question starts a new one.
    pub(crate) fn has_stopped(&mut self, trouble: &PackageTrouble, context: &mut Context<'_, Self>) {
        self.give_up(trouble);
        context.notify();
    }

    /// Forgets the answers and reads the configuration again, because the user wants everything as it is now (NUGET-068).
    pub(crate) fn refresh(&mut self, context: &mut Context<'_, Self>) {
        self.kept.clear();
        if self.client.is_some() {
            self.list_sources(context);
        } else {
            self.start(context);
        }
    }

    /// Reads the configuration again because Rustide has changed its files (OPTNUGET-021). Answers of sources that are gone or lead elsewhere now are
    /// forgotten. Nothing happens while no window needs the host.
    pub(crate) fn follow_files(&mut self, context: &mut Context<'_, Self>) {
        if self.folder.is_some() {
            self.refresh(context);
        }
    }

    /// Ends the host and gives up everything that was asked, because nobody needs it any more.
    pub(crate) fn end(&mut self, context: &mut Context<'_, Self>) {
        self.asked.clear();
        self.kept.clear();
        self.sources = None;
        self.choices = None;
        self.folder = None;
        self.stop("nobody needs it any more");
        context.notify();
    }

    /// Starts a host if none runs. Its first request lists the sources, for which it reads only the configuration.
    fn start(&mut self, context: &mut Context<'_, Self>) {
        if self.client.is_none() && self.folder.is_some() {
            let connect = Arc::clone(&self.connect);
            self.client = Some(LanguageHostClient::with_connection(move || connect()));
            self.list_sources(context);
        }
    }

    /// Lists the sources. Those that are known stay until the answer comes.
    fn list_sources(&mut self, context: &mut Context<'_, Self>) {
        let (Some(client), Some(folder)) = (&self.client, self.folder.clone()) else { return };
        let response = client.request(|request_id| MessageToHost::ListPackageSourcesRequest(ListPackageSourcesRequest { request_id, folder }));
        self.listing = Some(context.spawn(async move |host, task_context| {
            let waiting = task_context.background_executor().clone();
            let answer = answered(response.with_timeout(SILENCE_LIMIT, &waiting).await);
            let taken = host.update(task_context, |this, host_context| this.take_sources(answer, host_context));
            if taken.is_err() {
                tracing::debug!("the host for packages is gone");
            }
        }));
    }

    /// Takes the sources that the host has listed.
    fn take_sources(&mut self, answer: PackageAnswer, context: &mut Context<'_, Self>) {
        self.listing = None;
        match answer {
            Ok(message) => {
                let read = read_sources(&message).map(Arc::from);
                // The same sources stay the same object, by which the windows know that nothing has changed.
                if self.sources.as_ref() != Some(&read) {
                    self.sources = Some(read);
                }
                self.is_ready = true;
                self.send_waiting(context);
            }
            Err(trouble) => {
                self.sources = Some(Err(trouble.clone()));
                self.give_up(&trouble);
            }
        }
        context.notify();
    }

    /// Sends what waits, as far as the host has room for it and as whoever waits is still allowed to ask.
    fn send_waiting(&mut self, context: &mut Context<'_, Self>) {
        while let Some(place) = self.next_to_send() {
            let Some(asked) = self.asked.get_mut(place) else { break };
            let question = asked.question.clone();
            asked.waiters.retain(|waiter| match waiter.check(&question, context) {
                Ok(()) => true,
                Err(refusal) => {
                    waiter.tell(Err(refusal));
                    false
                }
            });
            if asked.waiters.is_empty() {
                self.asked.remove(place);
                continue;
            }
            let (Some(client), Some(folder)) = (&self.client, self.folder.clone()) else { break };
            let response = client.request(|request_id| question.into_message(request_id, folder));
            asked.request = Some(follow(asked.number, response, context));
        }
    }

    /// Returns the place of the question that is sent next, or `None` when all have to wait: what somebody looks at an empty place for goes first.
    fn next_to_send(&self) -> Option<usize> {
        self.client.as_ref()?;
        let running = || self.asked.iter().filter(|asked| asked.request.is_some());
        let has_room = running().count() < MOST_RUNNING;
        let has_room_behind = running().filter(|asked| !asked.question.is_urgent()).count() < MOST_RUNNING_BEHIND;
        let can_go = |asked: &AskedQuestion| {
            asked.request.is_none() && (self.is_ready || asked.question.source().is_none()) && (has_room_behind || asked.question.is_urgent())
        };
        let waiting = self.asked.iter().enumerate().filter(|(_, asked)| has_room && can_go(asked));
        waiting.min_by_key(|(_, asked)| (!asked.question.is_urgent(), asked.number)).map(|(place, _)| place)
    }

    /// Takes the answer to the question `number`.
    fn take(&mut self, number: u64, answer: &PackageAnswer, context: &mut Context<'_, Self>) {
        let Some(place) = self.asked.iter().position(|asked| asked.number == number) else { return };
        if let Err(trouble) = answer {
            self.give_up(trouble);
            context.notify();
            return;
        }
        let asked = self.asked.remove(place);
        if let Ok(message) = answer
            && asked.question.is_kept()
            && is_success(message)
        {
            self.kept.push_back((asked.question, Arc::clone(message)));
            if self.kept.len() > MOST_KEPT {
                self.kept.pop_front();
            }
        }
        for waiter in &asked.waiters {
            waiter.tell(answer.clone());
        }
        self.send_waiting(context);
    }

    /// Tells everybody that the host does not run any more, because of `trouble`. The next question starts a new one (NUGET-046).
    fn give_up(&mut self, trouble: &PackageTrouble) {
        self.stop(&trouble.to_string());
        for asked in self.asked.drain(..) {
            for waiter in &asked.waiters {
                waiter.tell(Err(trouble.clone()));
            }
        }
    }

    /// Ends the host at once, whatever it does.
    fn stop(&mut self, reason: &str) {
        self.is_ready = false;
        self.listing = None;
        if let Some(client) = self.client.take() {
            client.stop_host(reason);
        }
    }

    /// Cancels what nobody waits for any more, which makes room for others.
    fn sweep(&mut self, context: &mut Context<'_, Self>) {
        self.asked.retain_mut(|asked| {
            asked.waiters.retain(|waiter| !waiter.sender.is_closed());
            !asked.waiters.is_empty()
        });
        self.send_waiting(context);
    }
}

/// Returns the task that waits for `response` and hands it to the question `number`.
fn follow(number: u64, response: PendingResponse, context: &Context<'_, PackageHost>) -> Task<()> {
    context.spawn(async move |host, task_context| {
        let waiting = task_context.background_executor().clone();
        let answer = answered(response.with_timeout(SILENCE_LIMIT, &waiting).await);
        if host.update(task_context, |this, host_context| this.take(number, &answer, host_context)).is_err() {
            tracing::debug!("the host for packages is gone");
        }
    })
}

/// Returns the answer in what came of waiting for a response: an error stands for a host that does not run or says nothing.
pub(crate) fn answered<Failure: ToString, Timeout>(waited: Result<Result<MessageFromHost, Failure>, Timeout>) -> PackageAnswer {
    match waited {
        Ok(Ok(message)) => Ok(Arc::new(message)),
        Ok(Err(failure)) => Err(PackageTrouble::HostStopped(failure.to_string())),
        Err(_) => Err(PackageTrouble::HostStopped("it has said nothing for a minute, so Rustide has ended it".to_owned())),
    }
}

/// Returns whether `message` tells something that stays true: the versions, the details or a text of a package.
const fn is_success(message: &MessageFromHost) -> bool {
    matches!(message, MessageFromHost::ListPackageVersionsResponse(response) if matches!(response.outcome, ListPackageVersionsOutcome::Listed { .. }))
        || matches!(message, MessageFromHost::DescribePackageResponse(response) if matches!(response.outcome, DescribePackageOutcome::Described { .. }))
        || matches!(message, MessageFromHost::ReadPackageTextResponse(response)
            if matches!(response.outcome, ReadPackageTextOutcome::Read { .. } | ReadPackageTextOutcome::Missing))
}
