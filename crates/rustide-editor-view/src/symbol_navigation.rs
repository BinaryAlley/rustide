//! Go To Definition, Go To Base and Go To Implementation (specs/editor/go-to-definition.md): the commands, the click with a
//! modifier key, their settings, and asking the language service where to go.

use std::rc::Rc;

use gpui::{App, AppContext as _, Context, Entity, Global, Modifiers, Task, WeakEntity};
use rustide_commands::{Command, CommandArguments, CommandError, CommandId, CommandOrigin, CommandParameter, ParameterKind};
use rustide_editor::EditorModel;
use rustide_language::{LanguageServiceError, SymbolLocation, SymbolLocations, SymbolRelation};
use rustide_text::{ByteOffset, TextVersion};
use rustide_user_interface::{
    AgentConnections, BackgroundDrop, CommandDispatcher, Setting, SettingsRegistry, SolutionService, StatusMessage, WorkGuard, main_document_well,
    open_at_name, register_column_commands,
};
use rustide_workspace::SourcePosition;

use crate::{
    EditorView,
    completion_commands::PATH_PARAMETERS,
    editor_commands::{KEY_CONTEXT, target_editor},
    editor_view::report,
    grouped_results::GroupedResults,
    symbol_results::{
        CLEAR_ALL_FILTERS, COPY, GROUP_BY, KEEP_RESULTS, LIST_VIEW, NEXT_LOCATION, OPEN_RESULT, PREVIOUS_LOCATION, SCOPE, SEARCH, SELECT_RESULT, SymbolResults,
        TOGGLE_GROUP, open_result, select_result, show_results, toggle_group,
    },
    symbol_results_columns::{ARRANGED_COLUMNS, COLUMNS_SETTING},
};

/// Go To Definition (GODEF-001).
pub(crate) const GO_TO_DEFINITION: CommandId = CommandId::new("edit.go-to-definition");
/// Go To Base (GODEF-001).
pub(crate) const GO_TO_BASE: CommandId = CommandId::new("edit.go-to-base");
/// Go To Implementation (GODEF-001).
pub(crate) const GO_TO_IMPLEMENTATION: CommandId = CommandId::new("edit.go-to-implementation");

/// The input of `symbol-results.open`.
const OPEN_RESULT_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "row",
    description: "The 0-based position of a place among the locations the state symbol-results.window lists; the place that was selected last when left out.",
    kind: ParameterKind::Text,
    is_required: false,
}];

/// The input of `symbol-results.toggle-group`.
const TOGGLE_GROUP_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "project",
    description: "The name of a group the state symbol-results.window lists.",
    kind: ParameterKind::Text,
    is_required: true,
}];

/// The input of `symbol-results.select`.
const SELECT_RESULT_PARAMETERS: &[CommandParameter] = &[
    CommandParameter {
        name: "row",
        description: "The 0-based position of a place among the locations the state symbol-results.window lists.",
        kind: ParameterKind::Text,
        is_required: false,
    },
    CommandParameter { name: "group", description: "The name of a group, to select its heading.", kind: ParameterKind::Text, is_required: false },
    CommandParameter {
        name: "selection",
        description: "How the row is selected: only, toggle or range. Only when left out.",
        kind: ParameterKind::Text,
        is_required: false,
    },
];

/// Whether a click with a modifier key goes to the definition of a name (GODEF-007).
pub(crate) const ENABLE_GO_TO_DEFINITION_ON_CLICK: Setting<bool> = Setting {
    name: "editor.enable-go-to-definition-on-click",
    default: true,
    description: "Whether holding a modifier key while clicking a name in the text goes to its definition.",
};

/// Which modifier key that click holds (GODEF-007).
pub(crate) const GO_TO_DEFINITION_CLICK_MODIFIER: Setting<GoToDefinitionClickModifier> = Setting {
    name: "editor.go-to-definition-click-modifier",
    default: GoToDefinitionClickModifier::Ctrl,
    description: "Which modifier key a click holds to go to the definition of a name in the text: ctrl, alt, or ctrl-alt.",
};

/// The modifier key a click holds to go to the definition of a name (GODEF-007).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum GoToDefinitionClickModifier {
    /// Alt.
    Alt,
    /// Ctrl.
    #[default]
    Ctrl,
    /// Ctrl and Alt together.
    CtrlAlt,
}

impl GoToDefinitionClickModifier {
    /// Returns whether `modifiers` holds this modifier key and no other.
    const fn matches(self, modifiers: Modifiers) -> bool {
        if modifiers.shift || modifiers.platform || modifiers.function {
            return false;
        }
        match self {
            Self::Alt => modifiers.alt && !modifiers.control,
            Self::Ctrl => modifiers.control && !modifiers.alt,
            Self::CtrlAlt => modifiers.control && modifiers.alt,
        }
    }
}

/// The editor that made the last request of Go To Definition, Go To Base or Go To Implementation. The whole window has one such request under way at a time,
/// so the next one cancels the request of this editor (GODEF-005).
struct RequestingEditor(WeakEntity<EditorView>);

impl Global for RequestingEditor {}

/// The results of an answer with several places while their rows are made in the background (GODEF-020).
struct GroupingResults {
    /// What the Find Symbol Results window shows.
    shown_in: Entity<SymbolResults>,
    /// The work, which gives the new results.
    work: Task<BackgroundDrop<GroupedResults>>,
    /// Makes the state say that the work is under way.
    guard: WorkGuard,
}

/// Registers the commands, their shortcuts and the settings of going to a symbol's destinations (GODEF-001, GODEF-007), with those for the columns of the
/// window that shows them (GODEF-021).
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when a command or setting is already registered.
pub(crate) fn register_symbol_navigation(app: &mut App) -> Result<(), CommandError> {
    SettingsRegistry::register(app, &ENABLE_GO_TO_DEFINITION_ON_CLICK).map_err(|name| CommandError::DuplicateId { id: CommandId::new(name) })?;
    SettingsRegistry::register(app, &GO_TO_DEFINITION_CLICK_MODIFIER).map_err(|name| CommandError::DuplicateId { id: CommandId::new(name) })?;
    let commands = [
        (GO_TO_DEFINITION, "Go To Definition", "F12", SymbolRelation::Definition, Some("go-to-definition")),
        (GO_TO_BASE, "Go To Base", "Alt+Home", SymbolRelation::Base, None),
        (GO_TO_IMPLEMENTATION, "Go To Implementation", "Ctrl+F12", SymbolRelation::Implementation, None),
    ];
    for (id, label, shortcut, relation, icon) in commands {
        let mut command = Command::new(id, label).with_shortcut(shortcut).with_shortcut_context(KEY_CONTEXT).with_parameters(PATH_PARAMETERS);
        if let Some(icon) = icon {
            command = command.with_icon(icon);
        }
        CommandDispatcher::set_enablement(
            app,
            id,
            Rc::new(|enabled_app| target_editor(None, enabled_app).is_ok_and(|editor| editor.read(enabled_app).model().is_some())),
        );
        let run = Rc::new(move |arguments: &CommandArguments, run_app: &mut App| {
            let editor = target_editor(arguments.get("path"), run_app)?;
            run_app.update_entity(&editor, |view, context| view.start_symbol_navigation(relation, context))
        });
        CommandDispatcher::register(app, command, Some(run))?;
    }
    SettingsRegistry::register(app, &COLUMNS_SETTING).map_err(|name| CommandError::DuplicateId { id: CommandId::new(name) })?;
    register_column_commands(app, ARRANGED_COLUMNS, |_| {})?;
    let open = Rc::new(|arguments: &CommandArguments, run_app: &mut App| open_result(arguments, run_app));
    CommandDispatcher::register(app, Command::new(OPEN_RESULT, "Open Symbol Result").with_parameters(OPEN_RESULT_PARAMETERS), Some(open))?;
    let toggle = Rc::new(|arguments: &CommandArguments, run_app: &mut App| toggle_group(arguments, run_app));
    CommandDispatcher::register(app, Command::new(TOGGLE_GROUP, "Toggle Symbol Result Group").with_parameters(TOGGLE_GROUP_PARAMETERS), Some(toggle))?;
    let select = Rc::new(|arguments: &CommandArguments, run_app: &mut App| select_result(arguments, run_app));
    CommandDispatcher::register(app, Command::new(SELECT_RESULT, "Select Symbol Result").with_parameters(SELECT_RESULT_PARAMETERS), Some(select))?;
    let placeholders = [
        (SCOPE, "Scope of the Results"),
        (COPY, "Copy"),
        (PREVIOUS_LOCATION, "Previous Location"),
        (NEXT_LOCATION, "Next Location"),
        (CLEAR_ALL_FILTERS, "Clear All Filters"),
        (KEEP_RESULTS, "Keep Results"),
        (LIST_VIEW, "List View"),
        (GROUP_BY, "Group by"),
        (SEARCH, "Search Find All References"),
    ];
    for (id, label) in placeholders {
        CommandDispatcher::register_placeholder(app, Command::new(id, label))?;
    }
    Ok(())
}

impl EditorView {
    /// Asks the language service where the symbol at the caret leads for `relation`.
    ///
    /// # Errors
    ///
    /// Returns why no request could start: the file is not open, or its language has no service.
    pub(crate) fn start_symbol_navigation(&mut self, relation: SymbolRelation, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.model_mut()?;
        let position = self.model().map_or_default(|model| model.selection().head);
        self.start_symbol_navigation_at(relation, position, context)
    }

    /// Asks the language service where the symbol at `position` leads for `relation`, replacing the request under way: the one of this kind that any
    /// editor of the window has, and the one of Peek Definition that this editor has (GODEF-005, PEEK-003).
    ///
    /// The answer comes after the command has returned, and what it leads to is done for whoever asks now: an agent is not taken into a file that it may not
    /// use (MCPOPTIONS-055, MCPOPTIONS-059).
    ///
    /// # Errors
    ///
    /// Returns why no request could start: the file is not open, or its language has no service. The request under way stays then.
    pub(crate) fn start_symbol_navigation_at(&mut self, relation: SymbolRelation, position: ByteOffset, context: &mut Context<'_, Self>) -> Result<(), String> {
        let snapshot = self.model().map(EditorModel::snapshot).ok_or_else(|| format!("{} is still loading.", self.file_path().display()))?;
        let version = snapshot.version();
        let request = match self.language_document() {
            Some(document) => document.find_symbol_locations(&snapshot, position, relation),
            None => return Err(format!("No language service finds symbols in {}.", self.file_path().display())),
        };
        Self::take_over_symbol_navigation(context);
        self.peek_definition_task = None;
        let origin = CommandDispatcher::origin(context);
        let task = context.spawn(async move |view, task_context| {
            let answer = request.await;
            let resolved = view.update(task_context, |this, update_context| {
                let grouping = this.finish_symbol_navigation(relation, version, answer, origin, update_context);
                if grouping.is_none() {
                    this.symbol_navigation_task = None;
                }
                grouping
            });
            // Without work left, and in an editor that has closed, this ends here.
            let Ok(Some(GroupingResults { shown_in, work, guard })) = resolved else { return };
            let found = work.await;
            drop(guard);
            let shown = view.update(task_context, |this, update_context| {
                this.symbol_navigation_task = None;
                this.finish_grouping(&shown_in, version, found, origin, update_context);
            });
            if let Err(error) = shown {
                tracing::debug!(%error, "an editor closed before its symbol destinations were grouped");
            }
        });
        self.symbol_navigation_task = Some(task);
        Ok(())
    }

    /// Cancels the request for the places of a symbol that another editor has under way, and notes that the one of the window is this editor's from now
    /// on (GODEF-005). The answer to a cancelled request never arrives, so it moves nothing.
    fn take_over_symbol_navigation(context: &mut Context<'_, Self>) {
        let asking = context.weak_entity();
        let earlier = context.try_global::<RequestingEditor>().map(|requesting| requesting.0.clone());
        if let Some(other) = earlier.filter(|other| *other != asking).and_then(|other| other.upgrade()) {
            other.update(context, |view, _| view.symbol_navigation_task = None);
        }
        context.set_global(RequestingEditor(asking));
    }

    /// Takes `answer` about the text at `version`: an answer for another text is dropped, and so is one for an AI agent whose connection has ended
    /// (GODEF-005); Go To Definition and Go To Base go to the first place, and Go To Implementation goes to a single one, or the status bar says why nothing
    /// was found. What the answer leads to is done on behalf of `origin`, who ran the command. For several implementations it returns the work that makes
    /// the results of the Find Symbol Results window, which [`Self::finish_grouping`] shows.
    fn finish_symbol_navigation(
        &mut self,
        relation: SymbolRelation,
        version: TextVersion,
        answer: Result<SymbolLocations, LanguageServiceError>,
        origin: CommandOrigin,
        context: &mut Context<'_, Self>,
    ) -> Option<GroupingResults> {
        if !self.follows_symbol_answer(version, origin, context) {
            return None;
        }
        match answer {
            Ok(found) if relation == SymbolRelation::Implementation && found.locations.len() > 1 => return Self::group_symbol_locations(found, context),
            Ok(SymbolLocations { locations, .. }) => match locations.into_iter().next() {
                Some(location) => Self::go_to_symbol_location(location, origin, context),
                None => report(context, no_destination_message(relation).to_owned()),
            },
            Err(LanguageServiceError::Outdated) => {}
            Err(error) => report(context, format!("{} failed: {error}", command_label(relation))),
        }
        None
    }

    /// Starts making the results that show the places of `found` in the background, by the projects of the solution as it is now (GODEF-020), or says in the
    /// status bar that there is no window for them.
    fn group_symbol_locations(found: SymbolLocations, context: &mut Context<'_, Self>) -> Option<GroupingResults> {
        let Some(shown_in) = SymbolResults::global(context) else {
            report(context, "The Find Symbol Results window is not available.".to_owned());
            return None;
        };
        let guard = shown_in.read(context).begin_grouping();
        let tree = SolutionService::main(context).and_then(|solution| solution.read(context).tree());
        let executor = context.background_executor().clone();
        let work = context.background_spawn(async move { BackgroundDrop::new(GroupedResults::new(&found, tree.as_deref()), executor) });
        Some(GroupingResults { shown_in, work, guard })
    }

    /// Shows `found` in the Find Symbol Results window, whose results are `shown_in`, on behalf of `origin`, unless what it answers is not followed any more
    /// (GODEF-020).
    fn finish_grouping(
        &self,
        shown_in: &Entity<SymbolResults>,
        version: TextVersion,
        mut found: BackgroundDrop<GroupedResults>,
        origin: CommandOrigin,
        context: &mut Context<'_, Self>,
    ) {
        if !self.follows_symbol_answer(version, origin, context) {
            return;
        }
        let Some(results) = found.take() else { return };
        let shown_in = shown_in.clone();
        context.defer(move |app| CommandDispatcher::run_for(app, origin, |origin_app| show_results(origin_app, &shown_in, results)));
    }

    /// Returns whether an answer about the text at `version`, which was asked for on behalf of `origin`, is still followed. It is not when the text is
    /// another one by now, and not when `origin` is an AI agent whose connection has ended: the window is the person's, and nobody is left to be taken
    /// anywhere, also where every agent may go (GODEF-005).
    fn follows_symbol_answer(&self, version: TextVersion, origin: CommandOrigin, app: &App) -> bool {
        self.model().is_some_and(|model| model.version() == version) && !AgentConnections::has_ended(app, origin)
    }

    /// Goes to `location` on behalf of `origin`: brings its document to the front with the caret before the name there (GODEF-002 to GODEF-004). The document
    /// well refuses an agent a file that it may not use, and the status bar says why, since the outcome of the command was given long before.
    fn go_to_symbol_location(location: SymbolLocation, origin: CommandOrigin, context: &mut Context<'_, Self>) {
        let name = SourcePosition { line: location.start_line, column: Some(location.start_column) }..SourcePosition {
            line: location.end_line,
            column: Some(location.end_column),
        };
        let path = location.path;
        context.defer(move |app| {
            let opened = CommandDispatcher::run_for(app, origin, |origin_app| {
                let documents = main_document_well(origin_app).ok_or_else(|| "No document well is open.".to_owned())?;
                open_at_name(&documents, &path, name, origin_app)
            });
            if let Err(message) = opened {
                StatusMessage::set(app, message);
            }
        });
    }

    /// Returns whether a click with `modifiers` goes to the definition, as the settings say (GODEF-007).
    pub(crate) fn is_go_to_definition_click(modifiers: Modifiers, app: &App) -> bool {
        SettingsRegistry::get(app, &ENABLE_GO_TO_DEFINITION_ON_CLICK) && SettingsRegistry::get(app, &GO_TO_DEFINITION_CLICK_MODIFIER).matches(modifiers)
    }
}

/// Returns the command's label for the relation.
const fn command_label(relation: SymbolRelation) -> &'static str {
    match relation {
        SymbolRelation::Definition => "Go To Definition",
        SymbolRelation::Base => "Go To Base",
        SymbolRelation::Implementation => "Go To Implementation",
    }
}

/// Returns what the status bar says when the relation found no place in source.
const fn no_destination_message(relation: SymbolRelation) -> &'static str {
    match relation {
        SymbolRelation::Definition => "No definition found in source.",
        SymbolRelation::Base => "No base symbol found in source.",
        SymbolRelation::Implementation => "No implementation found in source.",
    }
}
