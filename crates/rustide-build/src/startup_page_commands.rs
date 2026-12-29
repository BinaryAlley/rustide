//! The commands and the state of the page "Configure Startup Projects" (REFS-066 to REFS-071).

use std::{path::Path, rc::Rc};

use gpui::{App, Context, Entity};
use rustide_commands::{AgentAccess, AgentPermission, Command, CommandArguments, CommandId, CommandParameter};
use rustide_user_interface::{
    CommandDispatcher, CommandEnablement, CommandHandler, DELETE_FILES, MaybeStartingCommandHandler, ModalDialog, RUN_PROGRAMS, RegistrationError, StatePart,
    StateRegistry,
};
use rustide_workspace::StartupChoice;
use serde_json::{Value, json};

use crate::{
    configuration_service::{ConfigurationService, parse_bool},
    debug_commands::CONFIGURE_STARTUP_PROJECTS,
    launch_profile_commands::{
        ACTIONS, CHOICE_PARAMETERS, CURRENT_SELECTION, MULTIPLE, PROFILE, PROJECT, SHARED, SINGLE, action_in, required, shared_in, text_parameter,
    },
    startup_page::{PageChoice, PageFiles, PageStart, RowDirection, StartupPage},
};

/// Turns one of the three choices of the page on.
pub(crate) const SET_PAGE_CHOICE: CommandId = CommandId::new("debug.set-startup-page-choice");
/// Chooses the single startup project of the page.
pub(crate) const SET_PAGE_PROJECT: CommandId = CommandId::new("debug.set-startup-page-project");
/// Selects a launch profile in the page.
pub(crate) const SELECT_PAGE_PROFILE: CommandId = CommandId::new("debug.select-startup-page-profile");
/// Adds a launch profile in the page.
pub(crate) const NEW_PAGE_PROFILE: CommandId = CommandId::new("debug.new-startup-page-profile");
/// Adds a copy of the selected launch profile in the page.
pub(crate) const COPY_PAGE_PROFILE: CommandId = CommandId::new("debug.copy-startup-page-profile");
/// Deletes the selected launch profile in the page.
pub(crate) const DELETE_PAGE_PROFILE: CommandId = CommandId::new("debug.delete-startup-page-profile");
/// Renames the selected launch profile in the page, or lets its name be typed.
pub(crate) const RENAME_PAGE_PROFILE: CommandId = CommandId::new("debug.rename-startup-page-profile");
/// Says what stands in the box for the name.
pub(crate) const TYPE_PAGE_NAME: CommandId = CommandId::new("debug.type-startup-page-name");
/// Ends the typing of the name.
pub(crate) const END_PAGE_RENAME: CommandId = CommandId::new("debug.end-startup-page-rename");
/// Says whether the selected launch profile is shared.
pub(crate) const SHARE_PAGE_PROFILE: CommandId = CommandId::new("debug.share-startup-page-profile");
/// Selects a row of the table.
pub(crate) const SELECT_PAGE_ROW: CommandId = CommandId::new("debug.select-startup-page-row");
/// Says how the selected launch profile starts a project.
pub(crate) const SET_PAGE_ACTION: CommandId = CommandId::new("debug.set-startup-page-action");
/// Moves the selected row of the table.
pub(crate) const MOVE_PAGE_ROW: CommandId = CommandId::new("debug.move-startup-page-row");
/// Writes the page and closes it.
pub(crate) const CONFIRM_PAGE: CommandId = CommandId::new("debug.confirm-startup-page");
/// Writes the page.
pub(crate) const APPLY_PAGE: CommandId = CommandId::new("debug.apply-startup-page");
/// Closes the page and forgets what was done in it.
pub(crate) const CANCEL_PAGE: CommandId = CommandId::new("debug.cancel-startup-page");

/// The argument that says where a row goes.
pub(crate) const DIRECTION_ARGUMENT: &str = "direction";
/// The word for one place up.
pub(crate) const UP: &str = "up";
/// The word for one place down.
pub(crate) const DOWN: &str = "down";
/// The heading of the column that is not implemented (REFS-068).
pub(crate) const DEBUG_TARGET: &str = "Debug Target";
/// What the message says while the page is closed.
const NOT_OPEN: &str = "The page Configure Startup Projects is not open.";
/// What agents need for OK and Apply (REFS-070).
const WRITE_NEEDS: &str = "It needs Run Programs, and Delete Files as well when a launch profile that is in a file was deleted in the page.";

/// Changes the draft as the arguments of a command say, or says as a sentence why not.
type PageWork = fn(&mut StartupPage, &CommandArguments) -> Result<(), String>;
/// Says whether the controls of a command can be used now.
type PageCheck = fn(&StartupPage) -> bool;

/// The commands that change the draft, each with its label, its parameters, what it does, and when its controls can be used.
const DRAFT_COMMANDS: [(CommandId, &str, &[CommandParameter], PageWork, PageCheck); 13] = [
    (SET_PAGE_CHOICE, "Set Startup Page Choice", CHOICE_PARAMETERS, |page, arguments| page.choose(choice_in(arguments)?), |_| true),
    (
        SET_PAGE_PROJECT,
        "Set Startup Page Project",
        &[PROJECT],
        |page, arguments| page.choose_single(Path::new(required(arguments, "project")?)),
        |page| page.choice() == PageChoice::Single,
    ),
    (
        SELECT_PAGE_PROFILE,
        "Select Startup Page Profile",
        &[PROFILE, SHARED],
        |page, arguments| page.select_profile(required(arguments, PROFILE.name)?, shared_in(arguments)?),
        is_multiple,
    ),
    (NEW_PAGE_PROFILE, "New Launch Profile", &[], |page, _| page.add_new(), StartupPage::can_add),
    (COPY_PAGE_PROFILE, "Copy Launch Profile", &[], |page, _| page.copy_selected(), StartupPage::can_change_selected),
    (DELETE_PAGE_PROFILE, "Delete Launch Profile", &[], |page, _| page.delete_selected(), StartupPage::can_change_selected),
    (
        RENAME_PAGE_PROFILE,
        "Rename Launch Profile",
        &[text_parameter("newName", "The new name; left out to type it in the list.", false)],
        |page, arguments| match arguments.get("newName") {
            Some(name) => page.rename_selected(name).map(|()| page.give_renaming_up()),
            None => page.begin_renaming(),
        },
        StartupPage::can_change_selected,
    ),
    (
        TYPE_PAGE_NAME,
        "Type Launch Profile Name",
        &[text_parameter("text", "What stands in the box for the name.", true)],
        |page, arguments| page.type_name(required(arguments, "text")?),
        is_renaming,
    ),
    (
        END_PAGE_RENAME,
        "End Renaming Launch Profile",
        &[text_parameter("keep", "true to take the typed name, false to give the renaming up.", true)],
        |page, arguments| {
            if parse_bool(required(arguments, "keep")?)? {
                return page.take_typed_name();
            }
            page.give_renaming_up();
            Ok(())
        },
        is_renaming,
    ),
    (
        SHARE_PAGE_PROFILE,
        "Share Launch Profile",
        &[text_parameter("isShared", "true to put it into the file that is shared with others, false for the user's own.", true)],
        |page, arguments| page.share_selected(parse_bool(required(arguments, "isShared")?)?),
        StartupPage::can_change_selected,
    ),
    (SELECT_PAGE_ROW, "Select Startup Page Row", &[PROJECT], |page, arguments| page.select_row(Path::new(required(arguments, "project")?)), is_multiple),
    (
        SET_PAGE_ACTION,
        "Set Startup Page Action",
        &[
            CommandParameter { is_required: false, description: "The absolute path of the project file; left out for the selected row.", ..PROJECT },
            text_parameter("action", "none, start (with the debugger) or start-without-debugging.", true),
        ],
        |page, arguments| page.set_action(arguments.get("project").map(Path::new), action_in(arguments)?),
        StartupPage::can_change_selected,
    ),
    (
        MOVE_PAGE_ROW,
        "Move Startup Page Row",
        &[text_parameter(DIRECTION_ARGUMENT, "up or down.", true)],
        |page, arguments| match required(arguments, DIRECTION_ARGUMENT)? {
            UP => page.move_row(RowDirection::Up),
            DOWN => page.move_row(RowDirection::Down),
            other => Err(format!("\"{other}\" is no direction; write {UP} or {DOWN}.")),
        },
        |page| page.can_move(RowDirection::Up) || page.can_move(RowDirection::Down),
    ),
];

/// Returns whether the parts of "Multiple startup projects" are enabled.
fn is_multiple(page: &StartupPage) -> bool {
    page.choice() == PageChoice::Multiple
}

/// Returns whether a name is being typed.
fn is_renaming(page: &StartupPage) -> bool {
    page.renaming().is_some()
}

/// Returns the choice that `arguments` name.
///
/// # Errors
///
/// Returns, as a sentence, that they name none.
fn choice_in(arguments: &CommandArguments) -> Result<PageChoice, String> {
    match required(arguments, "choice")? {
        CURRENT_SELECTION => Ok(PageChoice::CurrentSelection),
        SINGLE => Ok(PageChoice::Single),
        MULTIPLE => Ok(PageChoice::Multiple),
        other => Err(format!("\"{other}\" is no startup choice; write {CURRENT_SELECTION}, {SINGLE} or {MULTIPLE}.")),
    }
}

/// Returns the word that stands for `choice` in commands and in the state.
pub(crate) const fn choice_word(choice: PageChoice) -> &'static str {
    match choice {
        PageChoice::CurrentSelection => CURRENT_SELECTION,
        PageChoice::Single => SINGLE,
        PageChoice::Multiple => MULTIPLE,
    }
}

impl ConfigurationService {
    /// Opens the page with what is started and what the files hold now (REFS-040).
    ///
    /// # Errors
    ///
    /// Returns, as a sentence, why it cannot open.
    fn open_startup_page(&mut self, context: &Context<'_, Self>) -> Result<(), String> {
        if self.model.is_none() {
            return Err("There is no open solution.".to_owned());
        }
        if self.startup_page.is_some() {
            return Ok(());
        }
        ModalDialog::check_can_open(context).map_err(|error| error.to_string())?;
        self.open_list = None;
        self.startup_page = Some(StartupPage::new(self.page_start(context), self.page_files(context), &self.startup_candidates));
        Ok(())
    }

    /// Returns what is started now, as the page shows it.
    fn page_start(&self, app: &App) -> PageStart {
        let choice = match &self.startup.choice {
            StartupChoice::CurrentSelection => PageChoice::CurrentSelection,
            // A chosen profile that is gone does not count (REFS-058).
            StartupChoice::Profile(_) if self.chosen_profile(app).is_some() => PageChoice::Multiple,
            StartupChoice::Profile(_) | StartupChoice::Single => PageChoice::Single,
        };
        PageStart { choice, project: self.single_startup_project().map(|project| project.path.clone()), profile: self.startup.last_profile.clone() }
    }

    /// Returns what the files of the launch profiles hold.
    fn page_files(&self, app: &App) -> PageFiles {
        let profiles = self.profiles.read(app);
        PageFiles {
            is_read: profiles.is_read(),
            profiles: profiles.all().cloned().collect(),
            is_shared_broken: profiles.is_broken(true),
            is_own_broken: profiles.is_broken(false),
        }
    }

    /// Shows in the page, if it is open, what the files hold now, unless something was changed in it (REFS-066).
    pub(crate) fn follow_files_in_page(&mut self, context: &Context<'_, Self>) {
        if self.startup_page.is_none() {
            return;
        }
        let (start, files) = (self.page_start(context), self.page_files(context));
        if let Some(page) = &mut self.startup_page {
            page.take_files(start, files);
        }
    }

    /// Returns why the page cannot be written now, as a sentence, if so (REFS-069).
    pub(crate) fn page_problem(&self, app: &App) -> Option<String> {
        let page = self.startup_page.as_ref()?;
        page.problem().or_else(|| self.check_may_change_startup(app).err())
    }

    /// Returns whether OK can be pressed, or Apply unless the page `closes`.
    pub(crate) fn can_write_page(&self, closes: bool, app: &App) -> bool {
        self.startup_page.as_ref().is_some_and(|page| closes || page.has_changes()) && self.page_problem(app).is_none()
    }

    /// Returns the permissions that writing the page needs (REFS-070).
    fn page_needs(&self) -> &'static [&'static AgentPermission] {
        if self.startup_page.as_ref().is_some_and(StartupPage::deletes_saved) { &[&RUN_PROGRAMS, &DELETE_FILES] } else { &[&RUN_PROGRAMS] }
    }

    /// Writes what was done in the page, which closes afterwards if `closes` says so, and returns the number of the change when a file is written (REFS-067).
    ///
    /// # Errors
    ///
    /// Returns, as a sentence, why it is not written. The page stays as it is.
    fn write_page(&mut self, closes: bool, context: &mut Context<'_, Self>) -> Result<Option<u64>, String> {
        if let Some(problem) = self.page_problem(context) {
            return Err(problem);
        }
        let needs = self.page_needs();
        let page = self.startup_page.as_mut().ok_or_else(|| NOT_OPEN.to_owned())?;
        page.take_typed_name()?;
        page.set_message(None);
        if page.changes().is_empty() {
            self.end_page(closes, context);
            return Ok(None);
        }
        let changes = page.changes().to_vec();
        let number = self.profiles.update(context, |service, service_context| service.request_all(changes, needs, service_context))?;
        if let Some(written) = &mut self.startup_page {
            written.begin_writing(number, closes);
        }
        Ok(Some(number))
    }

    /// Goes on after the change `number` has ended, if it was that of the page: what the page says is started then, or the page says the `reason` why it was
    /// not written and stays open (REFS-067).
    pub(crate) fn follow_written_page(&mut self, number: u64, reason: Option<&str>, context: &mut Context<'_, Self>) {
        let Some(page) = &mut self.startup_page else { return };
        let Some(closes) = page.end_writing(number) else { return };
        if let Some(reason) = reason {
            page.set_message(Some(reason.to_owned()));
        } else {
            self.end_page(closes, context);
        }
        let service = context.entity();
        self.sync_dialogs(&service, context);
    }

    /// Starts from now on what the page says, once its files are written, and closes the page if `closes` says so. Otherwise it goes on with what the files
    /// hold.
    fn end_page(&mut self, closes: bool, context: &mut Context<'_, Self>) {
        let Some(page) = self.startup_page.take() else { return };
        let PageStart { choice, project, profile } = page.start();
        if let Some(project) = project.filter(|_| page.is_single_changed()) {
            self.keep_startup_project(project);
        }
        if page.is_start_changed() {
            let startup_choice = match (choice, profile) {
                (PageChoice::CurrentSelection, _) => Some(StartupChoice::CurrentSelection),
                (PageChoice::Single, _) => Some(StartupChoice::Single),
                (PageChoice::Multiple, profile) => profile.map(StartupChoice::Profile),
            };
            if let Some(startup_choice) = startup_choice {
                self.choose(startup_choice);
            }
        }
        if !closes {
            let mut start = page.start();
            start.project = self.single_startup_project().map(|single| single.path.clone());
            self.startup_page = Some(page.written(start, self.page_files(context)));
        }
        Self::show_startup_change(context);
    }

    /// Returns the state `debug.startup-page` with the part `part` of the rows (REFS-071).
    fn startup_page_state(&self, part: StatePart, app: &App) -> Value {
        let Some(page) = &self.startup_page else { return Value::Null };
        let selected_row = page.selected_row();
        let rows = page.rows().iter().enumerate().skip(part.start()).filter_map(|(place, row)| {
            let project = page.project_of(*row)?;
            Some(json!({
                "path": project.path.to_string_lossy(),
                "name": project.name,
                "label": project.label,
                "action": ACTIONS.into_iter().find(|(_, action)| *action == row.action).map(|(word, _)| word),
                "isSelected": selected_row == Some(place),
            }))
        });
        let profiles = page.profiles().iter().enumerate().map(|(place, profile)| {
            json!({
                "name": profile.key.name,
                "isShared": profile.key.is_shared,
                "isDuplicate": profile.is_duplicate,
                "isSelected": page.selected_place() == Some(place),
                "canBeChanged": page.can_change(profile),
            })
        });
        json!({
            "choice": choice_word(page.choice()),
            "singleProject": page.single_project().map(|project| json!({ "path": project.path.to_string_lossy(), "name": project.name })),
            "profiles": profiles.collect::<Vec<Value>>(),
            "renaming": page.renaming().map(|text| json!({ "text": text, "problem": page.renaming_problem() })),
            "rowCount": page.rows().len(),
            "firstRow": part.start(),
            "rows": part.read_items(rows),
            "fileProblems": self.profiles.read(app).problems(),
            "message": page.message().map(str::to_owned).or_else(|| self.page_problem(app)),
            "hasChanges": page.has_changes(),
            "isWriting": page.is_writing(),
            "canConfirm": self.can_write_page(true, app),
            "canApply": self.can_write_page(false, app),
            "notImplemented": [DEBUG_TARGET],
        })
    }
}

/// Returns a handler that changes the draft of `service` with `work`.
fn draft_handler(service: &Entity<ConfigurationService>, work: PageWork) -> CommandHandler {
    let changing = service.clone();
    Rc::new(move |arguments, app| {
        ConfigurationService::update_command(&changing, app, |this, _| {
            let page = this.startup_page.as_mut().ok_or_else(|| NOT_OPEN.to_owned())?;
            if page.is_writing() {
                return Err("The launch profiles are being written.".to_owned());
            }
            work(page, arguments)?;
            page.set_message(None);
            Ok(())
        })
    })
}

/// Returns a handler that writes the page of `service`, and closes it afterwards if `closes` says so.
fn writing_handler(service: &Entity<ConfigurationService>, closes: bool) -> MaybeStartingCommandHandler {
    let writing = service.clone();
    Rc::new(move |_, app| {
        let mut number = None;
        ConfigurationService::update_command(&writing, app, |this, context| {
            number = this.write_page(closes, context)?;
            Ok(())
        })?;
        Ok(number)
    })
}

/// Returns an enablement that asks `check` about `service`.
fn enabled_when(service: &Entity<ConfigurationService>, check: impl Fn(&ConfigurationService, &App) -> bool + 'static) -> CommandEnablement {
    let asked = service.clone();
    Rc::new(move |app| check(asked.read(app), app))
}

/// Adds the commands and the state of the page to `app`, for what `service` starts.
///
/// # Errors
///
/// Returns a [`RegistrationError`] when one of them is registered already.
pub(crate) fn register_startup_page(app: &mut App, service: &Entity<ConfigurationService>) -> Result<(), RegistrationError> {
    let opening = service.clone();
    CommandDispatcher::register(
        app,
        Command::new(CONFIGURE_STARTUP_PROJECTS, "Configure Startup Projects...").with_icon("gear"),
        Some(Rc::new(move |_, handler_app| ConfigurationService::update_command(&opening, handler_app, |this, context| this.open_startup_page(context)))),
    )?;
    CommandDispatcher::set_enablement(app, CONFIGURE_STARTUP_PROJECTS, enabled_when(service, |this, _| this.model.is_some()));
    for (id, label, parameters, work, check) in DRAFT_COMMANDS {
        CommandDispatcher::register(app, Command::new(id, label).with_parameters(parameters), Some(draft_handler(service, work)))?;
        let enablement = enabled_when(service, move |this, _| this.startup_page.as_ref().is_some_and(|page| !page.is_writing() && check(page)));
        CommandDispatcher::set_enablement(app, id, enablement);
    }
    for (id, label, closes) in [(CONFIRM_PAGE, "Confirm Startup Page", true), (APPLY_PAGE, "Apply Startup Page", false)] {
        let command = Command::new(id, label).with_agent_access(AgentAccess::DependsOnState { explanation: WRITE_NEEDS });
        CommandDispatcher::register_maybe_starting(app, command, writing_handler(service, closes))?;
        CommandDispatcher::set_enablement(app, id, enabled_when(service, move |this, enabled_app| this.can_write_page(closes, enabled_app)));
        let needing = service.clone();
        CommandDispatcher::set_agent_needs(app, id, Rc::new(move |_, needs_app| Ok(needing.read(needs_app).page_needs().to_vec())));
    }
    let cancelling = service.clone();
    CommandDispatcher::register(
        app,
        Command::new(CANCEL_PAGE, "Cancel Startup Page"),
        Some(Rc::new(move |_, handler_app| {
            ConfigurationService::update_command(&cancelling, handler_app, |this, _| this.startup_page.take().map(drop).ok_or_else(|| NOT_OPEN.to_owned()))
        })),
    )?;
    CommandDispatcher::set_enablement(app, CANCEL_PAGE, enabled_when(service, |this, _| this.startup_page.is_some()));
    let told = service.clone();
    StateRegistry::register_long(
        app,
        "debug.startup-page",
        "The page Configure Startup Projects, or null while it is closed. It is a draft: nothing in it is written before it is confirmed or applied. It has the choice (current-selection, single or multiple); the single startup project; the launch profiles, each with its name, whether it is shared, a duplicate or selected, and whether it can be changed; the name that is being typed and why it cannot be used; the projects of the solution as the selected profile starts them (those from firstRow on out of rowCount), each with path, name, label, action (none, start or start-without-debugging) and whether its row is selected; a sentence for each file that cannot be read; the message; whether something was changed, whether it is being written, and whether OK and Apply can be pressed; and the parts that are not implemented.",
        Rc::new(move |reader_app, part| told.read(reader_app).startup_page_state(part, reader_app)),
    )
    .map_err(|id| RegistrationError::DuplicateState { id })
}
