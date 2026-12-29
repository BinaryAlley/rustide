//! What the [`ContainersService`] does to the container engine: the actions of CONTAINERS-061 to CONTAINERS-068, each asked for by a command.

use gpui::{App, AsyncApp, ClipboardItem, Context, WeakEntity};
use rustide_user_interface::{CommandDispatcher, QuestionService, Setting, SettingsRegistry, StatusMessage, copy_to_clipboard};

use crate::{
    containers_questions::{REMOVE_ANSWER, question_before},
    containers_service::ContainersService,
    containers_settings::{CONFIRM_PRUNING_CONTAINERS, CONFIRM_PRUNING_IMAGES, CONFIRM_REMOVING_CONTAINER, CONFIRM_REMOVING_IMAGE},
    engine_action::EngineAction,
    engine_clients::EngineClients,
    list_tab::ListTab,
    running_read::RunningRead,
};

/// What a command says while another action still runs (CONTAINERS-070).
const BUSY_TEXT: &str = "Another action on the container engine is still running.";

impl ContainersService {
    /// Returns whether no action runs, so that another one can start (CONTAINERS-070).
    pub(crate) fn is_idle(&self) -> bool {
        !self.operations.is_running()
    }

    /// Starts the container that `argument` names, or the selected one, and returns the number of the action (CONTAINERS-061).
    ///
    /// # Errors
    ///
    /// Returns why nothing was started: an action runs, there is no such container, or it is in a state that Start does not apply to.
    pub(crate) fn start(&mut self, argument: Option<&str>, context: &mut Context<'_, Self>) -> Result<u64, String> {
        self.check_idle()?;
        let entry = self.container_for(argument)?;
        if !entry.can_start() {
            return Err(format!("{} cannot be started while its state is {}.", entry.shown_name(), entry.state));
        }
        let action = EngineAction::Start { id: entry.passable_id.clone(), name: entry.shown_name().to_owned() };
        self.begin(action, context)
    }

    /// Stops the container that `argument` names, or the selected one, and returns the number of the action (CONTAINERS-062).
    ///
    /// # Errors
    ///
    /// Returns why nothing was stopped: an action runs, there is no such container, or it is in a state that Stop does not apply to.
    pub(crate) fn stop(&mut self, argument: Option<&str>, context: &mut Context<'_, Self>) -> Result<u64, String> {
        self.check_idle()?;
        let entry = self.container_for(argument)?;
        if !entry.can_stop() {
            return Err(format!("{} cannot be stopped while its state is {}.", entry.shown_name(), entry.state));
        }
        let action = EngineAction::Stop { id: entry.passable_id.clone(), name: entry.shown_name().to_owned() };
        self.begin(action, context)
    }

    /// Removes the container that `argument` names, or the selected one, after its question unless that is switched off (CONTAINERS-063). Returns the
    /// number of the action when it started at once, and `None` when the question is open.
    ///
    /// # Errors
    ///
    /// Returns why nothing was removed or asked: an action runs, there is no such container, or the question could not be asked.
    pub(crate) fn remove(&mut self, argument: Option<&str>, context: &mut Context<'_, Self>) -> Result<Option<u64>, String> {
        self.check_idle()?;
        let entry = self.container_for(argument)?;
        let action = EngineAction::Remove { id: entry.passable_id.clone(), name: entry.shown_name().to_owned(), is_running: entry.can_stop() };
        self.ask_or_begin(action, &CONFIRM_REMOVING_CONTAINER, context)
    }

    /// Removes the image that `argument` names, or the selected one, after its question unless that is switched off (CONTAINERS-064).
    ///
    /// # Errors
    ///
    /// Returns why nothing was removed or asked: an action runs, there is no such image, or the question could not be asked.
    pub(crate) fn remove_image(&mut self, argument: Option<&str>, context: &mut Context<'_, Self>) -> Result<Option<u64>, String> {
        self.check_idle()?;
        let entry = self.image_for(argument)?;
        let name = entry.reference.clone().unwrap_or_else(|| entry.shown_name());
        let action = EngineAction::RemoveImage { passable_name: entry.passable_name.clone(), name };
        self.ask_or_begin(action, &CONFIRM_REMOVING_IMAGE, context)
    }

    /// Removes every stopped container, after its question unless that is switched off (CONTAINERS-065).
    ///
    /// # Errors
    ///
    /// Returns why nothing was removed or asked: an action runs, the containers were not listed, or the question could not be asked.
    pub(crate) fn prune_containers(&mut self, context: &mut Context<'_, Self>) -> Result<Option<u64>, String> {
        self.check_idle()?;
        self.check_listed(ListTab::Containers)?;
        self.ask_or_begin(EngineAction::PruneContainers, &CONFIRM_PRUNING_CONTAINERS, context)
    }

    /// Removes every image without a name that no container uses, after its question unless that is switched off (CONTAINERS-066).
    ///
    /// # Errors
    ///
    /// Returns why nothing was removed or asked: an action runs, the images were not listed, or the question could not be asked.
    pub(crate) fn prune_images(&mut self, context: &mut Context<'_, Self>) -> Result<Option<u64>, String> {
        self.check_idle()?;
        self.check_listed(ListTab::Images)?;
        self.ask_or_begin(EngineAction::PruneImages, &CONFIRM_PRUNING_IMAGES, context)
    }

    /// Puts the whole name of the image that `argument` names, or of the selected one, on the clipboard (CONTAINERS-068).
    ///
    /// # Errors
    ///
    /// Returns a sentence when there is no such image.
    pub(crate) fn copy_full_tag(&self, argument: Option<&str>, context: &mut Context<'_, Self>) -> Result<(), String> {
        let full_tag = self.image_for(argument)?.full_tag().to_owned();
        copy_to_clipboard(ClipboardItem::new_string(full_tag), context);
        Ok(())
    }

    /// Asks the question of `action` while `confirmation` is on, and starts `action` at once otherwise. Returns the number of the action that started.
    /// An action that names something in a way that Rustide does not hand to the client fails before its question: nobody is asked about what cannot
    /// be done (CONTAINERS-105).
    fn ask_or_begin(&mut self, action: EngineAction, confirmation: &Setting<bool>, context: &mut Context<'_, Self>) -> Result<Option<u64>, String> {
        action.arguments().map_err(|error| error.to_string())?;
        let stopped = if action == EngineAction::PruneContainers { self.stopped_containers(context) } else { Vec::new() };
        let question = question_before(&action, &stopped, CommandDispatcher::origin(context)).filter(|_| SettingsRegistry::get(context, confirmation));
        let Some(question) = question else { return self.begin(action, context).map(Some) };
        let service = context.weak_entity();
        let checking = service.clone();
        // Another action can have started while the question was open. The answer then fails and can be given again (QUESTION-070).
        let check = move |answer: &'static str, check_app: &mut App| {
            if answer != REMOVE_ANSWER.id {
                return Ok(());
            }
            checking.read_with(check_app, |this, _| this.check_idle()).unwrap_or(Ok(()))
        };
        // The action names what the list said when it was asked for, so the answer acts on that, whatever was read since.
        let answered = move |answer: &'static str, answer_app: &mut App| {
            if answer != REMOVE_ANSWER.id {
                return;
            }
            match service.update(answer_app, |this, update_context| this.begin(action, update_context)) {
                Ok(Ok(_)) => {}
                Ok(Err(message)) => StatusMessage::set(answer_app, message),
                Err(_) => tracing::debug!("a question was answered after the Containers window was gone"),
            }
        };
        QuestionService::ask_with_check(context, question, check, answered).map_err(|error| error.to_string())?;
        Ok(None)
    }

    /// Starts `action` in the background and returns its number (CONTAINERS-070).
    fn begin(&mut self, action: EngineAction, context: &mut Context<'_, Self>) -> Result<u64, String> {
        self.check_idle()?;
        // What the list said is checked again before the program that gets it, and nothing is started for what does not pass (CONTAINERS-119).
        let arguments = action.arguments().map_err(|error| error.to_string())?;
        let clients = EngineClients::of(context);
        let run = clients.act(arguments, action.time_limit(&clients.limits));
        let number = self.operations.begin(action.command(), action.target());
        StatusMessage::set(context, action.running_text());
        // The client of an action is never ended by Rustide before its time is over: the engine may be half way (CONTAINERS-118).
        let running = RunningRead::start("container action", run, false, |_| Ok(()));
        self.action_task = Some(context.spawn(async move |service: WeakEntity<Self>, task_context: &mut AsyncApp| {
            let answer = running.answer().await;
            let failure = answer.err().map(|error| error.client_error().map_or_else(|| error.to_string(), str::to_owned));
            if service.update(task_context, |this, update_context| this.end(number, &action, failure, update_context)).is_err() {
                tracing::debug!("an action on the container engine ended after the window was gone");
            }
        }));
        context.notify();
        Ok(number)
    }

    /// Notes how the action `number` ended, says so in the status bar, and reads the list that it changed again, whether it went well or not
    /// (CONTAINERS-012, CONTAINERS-071).
    fn end(&mut self, number: u64, action: &EngineAction, failure: Option<String>, context: &mut Context<'_, Self>) {
        StatusMessage::set(context, if failure.is_some() { action.failed_text() } else { action.done_text() });
        self.operations.end(number, failure);
        self.expect_changed_details(action.list());
        self.read_list(action.list(), context);
        context.notify();
    }

    /// Checks that no action runs.
    fn check_idle(&self) -> Result<(), String> {
        if self.is_idle() { Ok(()) } else { Err(BUSY_TEXT.to_owned()) }
    }

    /// Checks that the list `tab` was read, so that a question can say what it is about.
    fn check_listed(&self, tab: ListTab) -> Result<(), String> {
        if self.has_list(tab) { Ok(()) } else { Err(format!("The {} were not read from the container engine yet.", tab.name())) }
    }
}
