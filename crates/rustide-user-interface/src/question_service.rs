//! The [`QuestionService`] type: the extension point through which every feature asks the user (specs/shell/question-dialog.md).

use std::{fmt, rc::Rc};

use gpui::{App, Global};
use rustide_commands::{AgentPermission, CommandArguments, CommandOrigin, ReadingNeeds};
use serde_json::{Value, json};

use crate::{
    AgentConnections, AgentPermissions, CommandDispatcher, ExitProgress, FileAccess, PreparedQuestion, Question, QuestionAnswer, QuestionError, QuestionId,
    QuestionKind, StatePart, TextByReader,
    asked_question::AskedQuestion,
    exiting::{exit_progress, watch_system_exit},
    open_comparison::{ComparedLines, OpenComparison},
    options_window::OptionsWindow,
    quiet_moment::QuietMoment,
};

/// What a feature does with the answer to its question: it gets the answer's identifier.
pub(crate) type Answered = Box<dyn FnOnce(&'static str, &mut App)>;

/// What a feature says about an answer before its question closes: it gets the answer's identifier, and returns why the answer cannot be carried out.
pub(crate) type AnswerCheck = Rc<dyn Fn(&'static str, &mut App) -> Result<(), String>>;

/// What a feature asks when its question may open; `None` when there is nothing left to ask.
type Prepare = Box<dyn FnOnce(&mut App) -> Option<PreparedQuestion>>;

/// Asks the user before Rustide loses something, deletes something or does anything else that cannot be taken back. Every feature asks through it, and none
/// draws a question of its own (QUESTION-001).
///
/// A feature registers each kind of question that it has with [`QuestionService::register`], in its registration function, and asks one with
/// [`QuestionService::ask`], or with [`QuestionService::ask_with_check`] when it may have to refuse an answer. The shell shows the dialog, shows the question
/// to agents as the state `shell.question`, takes the answer through the command [`crate::ANSWER_QUESTION`], and checks what an agent needs for it. The feature
/// keeps no dialog and no state for it (QUESTION-052).
///
/// # What a feature gives
///
/// - For each kind, its answers: which is the default, which the way out, and what each one needs from an agent. Everything that follows from an answer counts:
///   one that deletes a file with unsaved changes needs Delete Files and Discard Unsaved Work.
/// - For each question, its texts, everything that is affected, and the labels of the buttons.
/// - What it does with the answer, as a function that gets the answer's identifier.
/// - With [`QuestionService::ask_with_check`], also a check: a function that says, before the question closes, why an answer cannot be carried out
///   (QUESTION-070).
///
/// # What a feature may rely on
///
/// - Asking returns at once. Every question that [`QuestionService::ask`] accepted gets exactly one answer, later: never before `ask` has returned, so a
///   feature can ask while it changes its own entity. A question that `ask` refused gets none.
/// - The answer is one that the question has. It is the way out when the user gives up, when the feature takes the question back with
///   [`QuestionService::withdraw`], when the agent that caused it goes away, and when Rustide exits.
/// - When the answer arrives, the question is closed. The feature can ask the next one from there, and what it does counts as done by whoever caused the
///   question: [`CommandDispatcher::origin`] returns the question's origin, whoever answered. There is one exception: when an agent answered a question that no
///   agent caused, it counts as done by that agent, so that an answer never lends an agent the user's rights (GITBASE-098).
/// - A check runs each time somebody gives an answer that the question has and that the permissions allow, while the question is still open, and on behalf of
///   the one for whom things would go on after it: [`CommandDispatcher::origin`] returns the same then as when the answer arrives. It never runs for the way
///   out, which cannot be refused. When it returns `Ok`, the answer arrives at once, with nothing in between. When it returns a reason, whoever answered gets
///   exactly that text, a person in the status bar, and the question stays open under its number for the next try.
/// - When the check takes its own question back, the answer fails, whatever the check returns, and the feature gets the way out as after every
///   [`QuestionService::withdraw`].
/// - A command whose handler asked and returned `Ok` ends as [`rustide_commands::CommandOutcome::Asked`]; the feature does nothing for that.
/// - Characters that disguise a text are replaced, so names can be given as they are (QUESTION-068).
///
/// # What a feature must do
///
/// - Find out everything it has to ask about before it starts, and ask once (QUESTION-037). A command that would ask while another question is open does
///   nothing and returns that error; [`QuestionService::check_can_ask`] says so before any work.
/// - Read [`CommandDispatcher::origin`] when its command starts, and keep it for the question if it first looks something up in the background.
/// - Check, when the answer arrives, that what the question said is still true, and if not, do nothing and ask again with the new facts (QUESTION-022). Other
///   windows, agents and programs go on while a question is open.
/// - Choose between a check and asking again by what is wrong. When the question is still right but the one who answers may not have this answer, such as an
///   agent whose answer would change a file outside its folders, a check refuses it, so that somebody else can still give it. When what the question says is no
///   longer true, no answer to it is right: do nothing and ask again.
/// - Only look in a check: change nothing, give no answer, and return at once, since it runs on the user interface's thread. Its reason is a whole sentence for
///   whoever answered, and says nothing that an agent may not know.
/// - Do nothing at all when the answer is the way out.
/// - Ask with [`QuestionService::ask_when_quiet`] when the question does not answer something that was just done.
/// - Not expect a window: headless, the question exists as state and is answered through the command.
///
/// # Examples
///
/// ```
/// use std::rc::Rc;
///
/// use gpui::App;
/// use rustide_commands::{Command, CommandId};
/// use rustide_user_interface::{
///     CommandDispatcher, DISCARD_UNSAVED_WORK, Question, QuestionAnswer, QuestionKind,
///     QuestionService, RegistrationError, StatusMessage,
/// };
///
/// /// Whether the notes are cleared.
/// const CLEAR_NOTES: QuestionKind = QuestionKind {
///     id: "notes.clear",
///     description: "Whether all notes are thrown away.",
///     answers: &[
///         QuestionAnswer {
///             id: "clear",
///             permissions: &[&DISCARD_UNSAVED_WORK],
///             is_default: false,
///             is_way_out: false,
///         },
///         QuestionAnswer { id: "cancel", permissions: &[], is_default: true, is_way_out: true },
///     ],
///     user_only: None,
/// };
///
/// /// Registers the notes feature.
/// pub fn register_notes(app: &mut App) -> Result<(), RegistrationError> {
///     QuestionService::register(app, CLEAR_NOTES)?;
///     let clear = Rc::new(|_: &_, handler_app: &mut App| {
///         let question = Question {
///             kind: CLEAR_NOTES.id,
///             origin: CommandDispatcher::origin(handler_app),
///             title: "Clear Notes".into(),
///             text: "All notes will be deleted for good.".into(),
///             items: Vec::new(),
///             note: None,
///             labels: vec![("clear", "Clear".into()), ("cancel", "Cancel".into())],
///         };
///         QuestionService::ask(handler_app, question, |answer, answer_app| {
///             if answer == "clear" {
///                 StatusMessage::set(answer_app, "Notes cleared");
///             }
///         })
///         .map(drop)
///         .map_err(|error| error.to_string())
///     });
///     let command = Command::new(CommandId::new("notes.clear"), "Clear Notes...");
///     CommandDispatcher::register(app, command, Some(clear))?;
///     Ok(())
/// }
///
/// let context = gpui::TestAppContext::single();
/// assert_eq!(context.update(register_notes), Ok(()));
/// assert_eq!(context.read(QuestionService::kinds), [CLEAR_NOTES]);
/// ```
#[derive(Default)]
pub struct QuestionService {
    /// The registered kinds, in the order they were registered.
    kinds: Vec<QuestionKind>,
    /// The open question, with what its feature does with the answer.
    open: Option<OpenQuestion>,
    /// Whether the window of the open question waits for a quiet moment, because an agent caused it (QUESTION-069).
    is_window_waiting: bool,
    /// The kinds of questions that wait for a quiet moment, the first one first, with what asks for each.
    waiting: Vec<(&'static str, Prepare)>,
    /// The number of the last question.
    last_number: u64,
}

/// The open question.
struct OpenQuestion {
    /// What was asked.
    asked: Rc<AskedQuestion>,
    /// What its feature does with the answer.
    answered: Answered,
    /// What its feature says about an answer before the question closes, if it checks answers.
    check: Option<AnswerCheck>,
    /// The two versions of a file that it is about.
    comparison: Option<OpenComparison>,
    /// What an agent needs to read its text.
    text_needs: ReadingNeeds,
    /// Its text as each reader is told it, when that is not the same for everybody.
    text_by_reader: Option<TextByReader>,
}

impl fmt::Debug for QuestionService {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("QuestionService")
            .field("kinds", &self.kinds)
            .field("open", &self.open.as_ref().map(|open| &open.asked))
            .field("is_window_waiting", &self.is_window_waiting)
            .field("waiting", &self.waiting.iter().map(|(kind, _)| kind).collect::<Vec<_>>())
            .field("last_number", &self.last_number)
            .finish()
    }
}

impl Global for QuestionService {}

impl QuestionService {
    /// Registers a kind of question. A feature does this once, at start-up, in its registration function.
    ///
    /// # Errors
    ///
    /// Returns [`QuestionError::DuplicateKind`] when a kind with the same identifier is registered, and otherwise what makes the answers unsafe: there are
    /// fewer than two, an identifier is used twice, there is not exactly one default or not exactly one way out, the way out is not the last answer, the
    /// default needs Discard Unsaved Work or Delete Files, or the way out needs a permission.
    pub fn register(app: &mut App, kind: QuestionKind) -> Result<(), QuestionError> {
        let service = app.default_global::<Self>();
        if service.kinds.iter().any(|registered| registered.id == kind.id) {
            return Err(QuestionError::DuplicateKind { kind: kind.id });
        }
        kind.check_answers()?;
        service.kinds.push(kind);
        Ok(())
    }

    /// Returns every registered kind, in the order they were registered.
    pub fn kinds(app: &App) -> Vec<QuestionKind> {
        app.try_global::<Self>().map_or_default(|service| service.kinds.clone())
    }

    /// Asks `question` and returns its number; `answered` gets the identifier of the answer, exactly once and after this function has returned.
    ///
    /// The dialog of a question that an agent caused opens at the next quiet moment, as those of [`QuestionService::ask_when_quiet`], so that it does not come
    /// under the user's typing (QUESTION-069). The agent can read and answer the question at once.
    ///
    /// When the question was caused by an agent whose connection has ended, nobody waits for it any more: no question opens and `answered` gets the way out.
    ///
    /// # Errors
    ///
    /// Returns why the question is not asked, and `answered` is never called: it does not fit its kind, Rustide is exiting, another question is open, or an
    /// agent caused it while the options window is open (OPTIONS-005).
    pub fn ask(app: &mut App, question: Question, answered: impl FnOnce(&'static str, &mut App) + 'static) -> Result<QuestionId, QuestionError> {
        Self::ask_prepared(app, PreparedQuestion::new(question, answered))
    }

    /// Asks `question` as [`QuestionService::ask`] does, and lets the feature refuse an answer before the question closes (QUESTION-070).
    ///
    /// `check` gets the identifier of each answer that somebody gives, except the way out. When it returns a reason, [`crate::ANSWER_QUESTION`] fails with
    /// exactly that text, `answered` is not called, and the question stays open under its number. The contract of [`QuestionService`] says what a check may
    /// rely on and what it must not do.
    ///
    /// # Errors
    ///
    /// Returns what [`QuestionService::ask`] returns, and then neither function is ever called.
    pub fn ask_with_check(
        app: &mut App,
        question: Question,
        check: impl Fn(&'static str, &mut App) -> Result<(), String> + 'static,
        answered: impl FnOnce(&'static str, &mut App) + 'static,
    ) -> Result<QuestionId, QuestionError> {
        Self::ask_prepared(app, PreparedQuestion::new(question, answered).with_check(check))
    }

    /// Asks `prepared` at once, as [`Self::ask`] does, for a question with a text that is kept from some agents
    /// ([`PreparedQuestion::with_text_needs`]) or with a look of its own ([`PreparedQuestion::with_look`]).
    ///
    /// # Errors
    ///
    /// Returns what [`Self::ask`] returns.
    pub fn ask_prepared(app: &mut App, prepared: PreparedQuestion) -> Result<QuestionId, QuestionError> {
        let PreparedQuestion { question, answered, check, comparison, text_needs, text_by_reader, look } = prepared;
        let is_abandoned = AgentConnections::has_ended(app, question.origin);
        // Without this, the feature would get no answer when the operating system ends Rustide.
        watch_system_exit(app);
        let is_exiting = exit_progress(app) != ExitProgress::Running;
        let may_open = OptionsWindow::check_may_open_dialog(question.origin, app);
        let service = app.default_global::<Self>();
        let kind = *service.kinds.iter().find(|kind| kind.id == question.kind).ok_or(QuestionError::UnknownKind { kind: question.kind })?;
        let id = QuestionId::new(service.last_number.saturating_add(1));
        let asked = AskedQuestion { look, ..AskedQuestion::new(id, kind, question)? };
        if is_exiting {
            return Err(QuestionError::Exiting);
        }
        if !is_abandoned && let Some(open) = &service.open {
            let error = already_open(&open.asked);
            Self::show_window_to_user(app);
            return Err(error);
        }
        if !is_abandoned && may_open.is_err() {
            return Err(QuestionError::OptionsWindowOpen);
        }
        service.last_number = id.get();
        if is_abandoned {
            Self::give_way_out_later(app, asked.into(), answered);
        } else {
            let is_window_waiting = matches!(asked.origin, CommandOrigin::Agent(_));
            let comparison = comparison.map(|versions| OpenComparison::new(versions, app));
            let opening = app.default_global::<Self>();
            opening.is_window_waiting = is_window_waiting;
            opening.open = Some(OpenQuestion { asked: Rc::new(asked), answered, check, comparison, text_needs, text_by_reader });
            if is_window_waiting {
                QuietMoment::want(app);
            }
        }
        Ok(id)
    }

    /// Asks a question of the registered kind `kind` that answers nothing the user just did, such as one about a file that another program changed, as soon as
    /// the user can notice it: the main window is active, no other question, dialog or menu is open, nothing is dragged or held, and for one second no key or
    /// mouse button was pressed (QUESTION-040). Without a window that moment never comes, so the feature's state has to say what is undecided (QUESTION-043).
    ///
    /// `prepare` is called then, once, on behalf of Rustide, and returns the question with everything that is undecided by then, or `None` when nothing is any
    /// more (QUESTION-041). A question that does not fit its kind is not asked.
    ///
    /// One question of a kind waits at a time: while one does, this only replaces its `prepare`, and it keeps its turn. So a feature calls this each time
    /// something becomes undecided, also while its question is open, or from the answer when each thing has a question of its own (QUESTION-042).
    ///
    /// # Errors
    ///
    /// Returns [`QuestionError::UnknownKind`] when no such kind is registered.
    pub fn ask_when_quiet(
        app: &mut App,
        kind: &'static str,
        prepare: impl FnOnce(&mut App) -> Option<PreparedQuestion> + 'static,
    ) -> Result<(), QuestionError> {
        let service = app.default_global::<Self>();
        if !service.kinds.iter().any(|registered| registered.id == kind) {
            return Err(QuestionError::UnknownKind { kind });
        }
        match service.waiting.iter_mut().find(|(waiting, _)| *waiting == kind) {
            Some((_, earlier)) => *earlier = Box::new(prepare),
            None => service.waiting.push((kind, Box::new(prepare))),
        }
        QuietMoment::want(app);
        Ok(())
    }

    /// Returns whether a question, or the window of one, waits for a quiet moment.
    pub(crate) fn is_any_waiting(app: &App) -> bool {
        app.try_global::<Self>().is_some_and(|service| service.is_window_waiting || !service.waiting.is_empty())
    }

    /// Shows the window of the open question if it waits, and otherwise asks the first question that waits and still has something to ask. The shell calls this
    /// at a quiet moment.
    pub(crate) fn show_waiting(app: &mut App) {
        if Self::open(app).is_some() {
            app.default_global::<Self>().is_window_waiting = false;
            return;
        }
        while !app.default_global::<Self>().waiting.is_empty() {
            let (kind, prepare) = app.default_global::<Self>().waiting.remove(0);
            let Some(prepared) = CommandDispatcher::run_for(app, CommandOrigin::Rustide, prepare) else { continue };
            match Self::ask_prepared(app, prepared) {
                Ok(_) => return,
                Err(error) => tracing::warn!(%error, kind, "a question that has waited cannot be asked"),
            }
        }
    }

    /// Takes the question `id` back because it has become pointless, such as when the solution it is about is closed. Its feature gets the way out, after
    /// this function has returned. When that question is not open any more, nothing happens.
    pub fn withdraw(app: &mut App, id: QuestionId) {
        if Self::open(app).is_some_and(|question| question.id == id)
            && let Some(closed) = Self::close_open(app)
        {
            Self::give_way_out_later(app, closed.asked, closed.answered);
        }
    }

    /// Takes the open question back, if there is one, because Rustide is exiting. No other one is asked then.
    pub(crate) fn withdraw_open(app: &mut App) {
        if let Some(question) = Self::open(app) {
            Self::withdraw(app, question.id);
        }
    }

    /// Checks that the command that runs now could ask a question, for a command that may have to ask and must not begin when it could not. When the question
    /// in the way is an agent's that nobody can see yet, its window opens for the user, who would not know otherwise what is open (QUESTION-069).
    ///
    /// # Errors
    ///
    /// Returns what [`QuestionService::check_none_open`] does.
    pub fn check_can_ask(app: &mut App) -> Result<(), QuestionError> {
        let checked = Self::check_none_open(app);
        if matches!(checked, Err(QuestionError::AlreadyOpen { .. })) {
            Self::show_window_to_user(app);
        }
        checked
    }

    /// Returns whether a command that runs now could ask a question, without showing anything. A command uses [`QuestionService::check_can_ask`].
    ///
    /// # Errors
    ///
    /// Returns [`QuestionError::AlreadyOpen`] with the question that is open, and [`QuestionError::OptionsWindowOpen`] for an agent's command while the options
    /// window is open.
    pub fn check_none_open(app: &App) -> Result<(), QuestionError> {
        if let Some(question) = Self::open(app) {
            return Err(already_open(&question));
        }
        OptionsWindow::check_may_open_dialog(CommandDispatcher::origin(app), app).map_err(|_| QuestionError::OptionsWindowOpen)
    }

    /// Returns the open question.
    pub(crate) fn open(app: &App) -> Option<Rc<AskedQuestion>> {
        app.try_global::<Self>().and_then(|service| service.open.as_ref()).map(|open| Rc::clone(&open.asked))
    }

    /// Returns the two versions that the open question is about, if it is such a question.
    pub(crate) fn comparison(app: &App) -> Option<&OpenComparison> {
        app.try_global::<Self>()?.open.as_ref()?.comparison.as_ref()
    }

    /// Takes what was found out about the versions that the open question shows.
    pub(crate) fn set_compared(app: &mut App, compared: ComparedLines) {
        if let Some(comparison) = app.default_global::<Self>().open.as_mut().and_then(|open| open.comparison.as_mut()) {
            comparison.set_compared(compared);
        }
    }

    /// Shows the next difference between these versions, or the previous one unless `is_forward`.
    ///
    /// # Errors
    ///
    /// Returns why it stays where it is: there is none, or no question with two versions is open.
    pub(crate) fn show_neighbor_difference(app: &mut App, is_forward: bool) -> Result<(), String> {
        let comparison = app.default_global::<Self>().open.as_mut().and_then(|open| open.comparison.as_mut());
        let comparison = comparison.ok_or_else(|| "No two versions are being compared.".to_owned())?;
        let wanted = comparison.neighbor(is_forward);
        comparison.current = Some(wanted.ok_or_else(|| "There is no further difference in this direction.".to_owned())?);
        Ok(())
    }

    /// Returns the open question, unless its window still waits for a quiet moment.
    pub(crate) fn open_to_show(app: &App) -> Option<Rc<AskedQuestion>> {
        let is_waiting = app.try_global::<Self>().is_some_and(|service| service.is_window_waiting);
        Self::open(app).filter(|_| !is_waiting)
    }

    /// Closes the open question and returns it. The questions that wait do so for a whole quiet moment from now on (QUESTION-042).
    fn close_open(app: &mut App) -> Option<OpenQuestion> {
        let service = app.default_global::<Self>();
        service.is_window_waiting = false;
        let closed = service.open.take();
        QuietMoment::begin_anew(app);
        closed
    }

    /// Opens the window of the open question at once if it waits, unless an agent's command runs now.
    fn show_window_to_user(app: &mut App) {
        if !matches!(CommandDispatcher::origin(app), CommandOrigin::Agent(_)) {
            app.default_global::<Self>().is_window_waiting = false;
        }
    }

    /// Returns the number of the last question, or 0 before the first one.
    pub(crate) fn last_number(app: &App) -> u64 {
        app.try_global::<Self>().map_or(0, |service| service.last_number)
    }

    /// Gives `answer` to the question whose number `question` is, written in digits: closes it and lets its feature go on, unless the feature refuses the
    /// answer.
    ///
    /// # Errors
    ///
    /// Returns why the answer was not given: no question is open, another one is, it does not have this answer, its feature refuses the answer, or the feature
    /// took the question back when it was asked about it (QUESTION-070).
    pub(crate) fn answer(app: &mut App, question: &str, answer: &str) -> Result<(), QuestionError> {
        let answer = Self::find_answer(app, question, answer)?;
        let asked = Self::open(app).ok_or(QuestionError::NotOpen)?;
        let check = app.default_global::<Self>().open.as_ref().and_then(|open| open.check.as_ref()).filter(|_| !answer.is_way_out).map(Rc::clone);
        let origin = responsible_origin(asked.origin, CommandDispatcher::origin(app));
        if let Some(check) = check {
            let checked = CommandDispatcher::run_for(app, origin, |check_app| check(answer.id, check_app));
            // The check may have taken its question back, and even asked another one, which must not get this answer.
            if Self::open(app).is_none_or(|open| open.id != asked.id) {
                return Err(QuestionError::NoLongerOpen { question: asked.id });
            }
            checked.map_err(|reason| QuestionError::AnswerRefused { reason })?;
        }
        if let Some(closed) = Self::close_open(app) {
            CommandDispatcher::run_for(app, origin, |answer_app| (closed.answered)(answer.id, answer_app));
        }
        Ok(())
    }

    /// Returns what an agent needs to run the command that answers a question with `arguments` now: the permissions of the answer (QUESTION-062). What does
    /// not fit the open question needs nothing, since the command refuses it.
    ///
    /// # Errors
    ///
    /// Returns why only the user may answer the open question (QUESTION-066).
    pub(crate) fn agent_needs(arguments: &CommandArguments, app: &App) -> Result<Vec<&'static AgentPermission>, &'static str> {
        let (question, answer) = (arguments.get("question").unwrap_or_default(), arguments.get("answer").unwrap_or_default());
        match Self::open(app).and_then(|open| open.kind.user_only) {
            Some(reason) => Err(reason),
            None => Ok(Self::find_answer(app, question, answer).map_or_default(|found| found.permissions.to_vec())),
        }
    }

    /// Returns the value of the state `shell.question`, with the part `part` of the question's items; every field is null or empty while none is open
    /// (QUESTION-060). `is_on` says whether a permission is on. In the place of a text that is kept from the agent that reads are the words that say so.
    pub(crate) fn state(app: &App, part: StatePart, is_on: &dyn Fn(&AgentPermission) -> bool) -> Value {
        Self::open(app).map_or_else(
            || {
                json!({
                    "id": null, "kind": null, "title": null, "question": null, "note": null, "answers": [], "isUserOnly": null, "causedBy": null,
                    "items": [], "itemCount": 0, "firstItem": 0, "comparison": null,
                })
            },
            |question| {
                let comparison = Self::comparison(app).map_or(Value::Null, |open| open.to_json(part, app));
                let mut told = question.to_json(part, &comparison, is_on, app);
                let Some(fields) = told.as_object_mut() else { return told };
                if let Err(withheld) = Self::check_text(app) {
                    fields.insert("question".to_owned(), withheld.into());
                } else if let Some(by_reader) = Self::text_by_reader(app) {
                    let text = by_reader.for_reader(&FileAccess::now(app));
                    if text != by_reader.text() {
                        fields.insert("note".to_owned(), Value::Null);
                    }
                    fields.insert("question".to_owned(), text.into());
                }
                told
            },
        )
    }

    /// Returns the text of the open question for each reader, when that is not the same for everybody.
    fn text_by_reader(app: &App) -> Option<&TextByReader> {
        app.try_global::<Self>()?.open.as_ref()?.text_by_reader.as_ref()
    }

    /// Checks whether whoever reads right now may have the text of the open question.
    ///
    /// # Errors
    ///
    /// Returns what stands in its place.
    fn check_text(app: &App) -> Result<(), String> {
        let open = app.try_global::<Self>().and_then(|service| service.open.as_ref());
        open.map_or(Ok(()), |question| AgentPermissions::check_needs(app, &question.text_needs))
    }

    /// Returns the answer `answer` of the open question if its number is `question`.
    fn find_answer(app: &App, question: &str, answer: &str) -> Result<QuestionAnswer, QuestionError> {
        let open = Self::open(app).ok_or(QuestionError::NotOpen)?;
        // Compared as text, so that only the digits the state shows are the number: no sign, space or fraction.
        if open.id.to_string() != question {
            return Err(QuestionError::OtherOpen { question: question.to_owned(), open: open.id });
        }
        open.answer(answer).ok_or_else(|| QuestionError::UnknownAnswer { kind: open.kind.id, answer: answer.to_owned() })
    }

    /// Gives the closed question `question` the way out once what happens now is over.
    fn give_way_out_later(app: &mut App, question: Rc<AskedQuestion>, answered: Answered) {
        app.defer(move |answer_app| {
            if let Some((way_out, _)) = question.answers.iter().find(|(answer, _)| answer.is_way_out) {
                CommandDispatcher::run_for(answer_app, question.origin, |origin_app| answered(way_out.id, origin_app));
            }
        });
    }
}

/// Returns on whose behalf things go on after a question that `asking` caused and `answering` answered: the agent's, if one of them is an agent.
const fn responsible_origin(asking: CommandOrigin, answering: CommandOrigin) -> CommandOrigin {
    match (asking, answering) {
        (CommandOrigin::User | CommandOrigin::Rustide, CommandOrigin::Agent(_)) => answering,
        (CommandOrigin::Agent(_), _) | (_, CommandOrigin::User | CommandOrigin::Rustide) => asking,
    }
}

/// Returns the error that says that `question` is open.
fn already_open(question: &AskedQuestion) -> QuestionError {
    QuestionError::AlreadyOpen { question: question.id, title: question.title.to_string() }
}

#[cfg(test)]
#[path = "../tests/unit/question_service.rs"]
mod tests;
