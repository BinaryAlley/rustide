//! The pages Configuration Files, Package Sources and Package Source Mapping of the options window (specs/options/pages/nuget-package-manager.md), and the
//! commands of their controls. What they change waits for OK in the draft of [`SourceSettings`].

use std::rc::Rc;

use gpui::{App, SharedString};
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandError, CommandId, CommandOutcome, CommandParameter, ParameterKind};
use rustide_user_interface::{
    CommandDispatcher, GroupPlace, OPEN_FILE, OptionsDraft, OptionsEntry, OptionsItem, OptionsList, OptionsListRow, OptionsListTool, OptionsPage, OptionsText,
    OptionsTextBox, PathDialog, RegistrationError, refresh_options_page, register_options_draft, register_options_page,
};
use rustide_workspace::{ConfiguredSource, MoveDirection, NugetFile, NugetFiles, told_address};

use crate::{
    source_draft::{SourceDraft, told_name},
    source_settings::SourceSettings,
};

/// The section of the pages.
const SECTION: Option<&str> = Some("nuget-package-manager");

/// The page Configuration Files.
const FILES_PAGE: OptionsEntry = OptionsEntry {
    id: "nuget-package-manager.configuration-files",
    name: "Configuration Files",
    parent: SECTION,
    place: Some(GroupPlace::new(200)),
    search_words: &["nuget.config", "package"],
};

/// The page Package Sources.
const SOURCES_PAGE: OptionsEntry = OptionsEntry {
    id: "nuget-package-manager.package-sources",
    name: "Package Sources",
    parent: SECTION,
    place: Some(GroupPlace::new(300)),
    search_words: &["feed", "address", "nuget.config", "machine-wide"],
};

/// The page Package Source Mapping.
const MAPPING_PAGE: OptionsEntry = OptionsEntry {
    id: "nuget-package-manager.package-source-mapping",
    name: "Package Source Mapping",
    parent: SECTION,
    place: Some(GroupPlace::new(400)),
    search_words: &["pattern", "feed", "nuget.config"],
};

/// Selects a source.
const SELECT_SOURCE: CommandId = CommandId::new("packages.select-listed-source");
/// Switches a source.
const SWITCH_SOURCE: CommandId = CommandId::new("packages.switch-listed-source");
/// Begins a new source.
const NEW_SOURCE: CommandId = CommandId::new("packages.begin-listed-source");
/// Takes the selected source out.
const DROP_SOURCE: CommandId = CommandId::new("packages.remove-listed-source");
/// Moves the selected source up.
const RAISE_SOURCE: CommandId = CommandId::new("packages.raise-listed-source");
/// Moves it down.
const LOWER_SOURCE: CommandId = CommandId::new("packages.lower-listed-source");
/// Types a name.
const TYPE_NAME: CommandId = CommandId::new("packages.type-source-name");
/// Types an address.
const TYPE_ADDRESS: CommandId = CommandId::new("packages.type-source-address");
/// Chooses a folder as the address.
const CHOOSE_FOLDER: CommandId = CommandId::new("packages.choose-source-folder");
/// Takes the name and the address over.
const TAKE_SOURCE: CommandId = CommandId::new("packages.update-listed-source");
/// Selects a configuration file.
const SELECT_FILE: CommandId = CommandId::new("packages.select-configuration-file");
/// Opens the selected one.
const OPEN_CONFIGURATION: CommandId = CommandId::new("packages.open-configuration-file");
/// Opens the manual about the files, which there is none yet.
const SHOW_MANUAL: CommandId = CommandId::new("packages.show-configuration-manual");
/// Selects a mapping.
const SELECT_MAPPING: CommandId = CommandId::new("packages.select-listed-mapping");
/// Types a pattern.
const TYPE_PATTERN: CommandId = CommandId::new("packages.type-mapping-pattern");
/// Selects a source below the pattern.
const MARK_SOURCE: CommandId = CommandId::new("packages.select-mapping-source");
/// Ticks one.
const TICK_SOURCE: CommandId = CommandId::new("packages.switch-mapping-source");
/// Takes the pattern and its sources over.
const TAKE_MAPPING: CommandId = CommandId::new("packages.add-listed-mapping");
/// Takes the selected mapping out.
const DROP_MAPPING: CommandId = CommandId::new("packages.remove-listed-mapping");
/// Takes all mappings out.
const DROP_MAPPINGS: CommandId = CommandId::new("packages.remove-all-mappings");

/// Why no agent can run any of these commands (OPTIONS-080).
const USER_ONLY: AgentAccess = AgentAccess::UserOnly { reason: "Only the user can use the Options window." };

/// The input of the commands for a row.
const ROW_PARAMETERS: &[CommandParameter] =
    &[CommandParameter { name: "row", description: "The id of the row, as the state options.window shows it.", kind: ParameterKind::Text, is_required: true }];

/// The input of the commands for a box.
const TEXT_PARAMETERS: &[CommandParameter] =
    &[CommandParameter { name: "text", description: "What stands in the box from then on.", kind: ParameterKind::Text, is_required: true }];

/// Changes the draft with the row or the text that a command got.
type DraftAction = fn(&mut SourceDraft, &str) -> Result<(), String>;

/// Returns what is on a page.
type PageContents = fn(&SourceDraft) -> Vec<OptionsItem>;

/// Returns whether a command can run with the draft as it is.
type DraftCheck = fn(&SourceDraft) -> bool;

/// Registers the pages, their commands and their draft.
///
/// # Errors
///
/// Returns that something of it is registered already.
pub(crate) fn register_source_pages(app: &mut App) -> Result<(), RegistrationError> {
    register_page_commands(app)?;
    let pages: [(OptionsEntry, PageContents); 3] = [(FILES_PAGE, file_contents), (SOURCES_PAGE, source_contents), (MAPPING_PAGE, mapping_contents)];
    for (entry, contents) in pages {
        let following = Rc::new(move |shown_app: &App| {
            shown_app.try_global::<SourceSettings>().map_or_else(Vec::new, |settings| {
                let draft = &settings.draft;
                state_of_reading(draft).into_iter().chain(contents(draft)).collect()
            })
        });
        register_options_page(app, OptionsPage { entry, contents: vec![OptionsItem::Following(following)] })?;
    }
    let draft = OptionsDraft {
        page: SOURCES_PAGE.id,
        other_pages: &[FILES_PAGE.id, MAPPING_PAGE.id],
        begin: SourceSettings::begin_draft,
        check: |checked_app| checked_app.global_mut::<SourceSettings>().draft.settle(),
        accept: SourceSettings::accept_draft,
        cancel: SourceSettings::drop_draft,
    };
    register_options_draft(app, draft);
    Ok(())
}

/// Registers the commands.
fn register_page_commands(app: &mut App) -> Result<(), CommandError> {
    let rows: [(CommandId, &'static str, DraftAction); 6] = [
        (SELECT_SOURCE, "Select Listed Package Source", SourceDraft::select_source),
        (SWITCH_SOURCE, "Switch Listed Package Source", SourceDraft::switch_source),
        (SELECT_FILE, "Select NuGet Configuration File", |draft, row| {
            draft.select_file(row.parse().map_err(|_| "There is no such file.".to_owned())?);
            Ok(())
        }),
        (SELECT_MAPPING, "Select Listed Package Source Mapping", SourceDraft::select_mapping),
        (MARK_SOURCE, "Select Source of Mapping", |draft, row| {
            draft.mark(row);
            Ok(())
        }),
        (TICK_SOURCE, "Switch Source of Mapping", SourceDraft::tick),
    ];
    for (id, label, act) in rows {
        register(app, Command::new(id, label).with_parameters(ROW_PARAMETERS), "row", act)?;
    }
    let texts: [(CommandId, &'static str, DraftAction); 3] = [
        (TYPE_NAME, "Type Name of Package Source", |draft, text| {
            draft.type_name(text);
            Ok(())
        }),
        (TYPE_ADDRESS, "Type Address of Package Source", |draft, text| {
            draft.type_address(text);
            Ok(())
        }),
        (TYPE_PATTERN, "Type Pattern of Mapping", |draft, text| {
            draft.type_pattern(text);
            Ok(())
        }),
    ];
    for (id, label, act) in texts {
        register(app, Command::new(id, label).with_parameters(TEXT_PARAMETERS), "text", act)?;
    }
    register_buttons(app)?;
    let open = Rc::new(|_: &CommandArguments, handler_app: &mut App| open_selected_file(handler_app));
    CommandDispatcher::register(app, Command::new(OPEN_CONFIGURATION, "Open NuGet Configuration File").with_agent_access(USER_ONLY), Some(open))?;
    enable(app, OPEN_CONFIGURATION, |draft| draft.file().is_some());
    let choose = Rc::new(|_: &CommandArguments, handler_app: &mut App| {
        PathDialog::Folder("Select Folder").ask(handler_app, |folder, chosen_app| {
            chosen_app.global_mut::<SourceSettings>().draft.type_address(&folder.to_string_lossy());
            refresh_options_page(chosen_app);
            Ok(())
        });
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(CHOOSE_FOLDER, "Choose Folder of Package Source").with_agent_access(USER_ONLY), Some(choose))?;
    enable(app, CHOOSE_FOLDER, SourceDraft::can_edit_source);
    CommandDispatcher::register_placeholder(app, Command::new(SHOW_MANUAL, "Learn About NuGet Configuration Files").with_agent_access(USER_ONLY))
}

/// Registers the commands of the buttons, each of which can run only while it has something to do.
fn register_buttons(app: &mut App) -> Result<(), CommandError> {
    let buttons: [(CommandId, &'static str, DraftAction, DraftCheck); 8] = [
        (NEW_SOURCE, "Add Listed Package Source", |draft, _| draft.begin_source(), SourceDraft::can_add_source),
        (DROP_SOURCE, "Remove Listed Package Source", |draft, _| draft.remove_source(), SourceDraft::can_edit_source),
        (RAISE_SOURCE, "Move Listed Package Source Up", |draft, _| draft.move_source(MoveDirection::Up), |draft| draft.can_move_source(MoveDirection::Up)),
        (
            LOWER_SOURCE,
            "Move Listed Package Source Down",
            |draft, _| draft.move_source(MoveDirection::Down),
            |draft| draft.can_move_source(MoveDirection::Down),
        ),
        (TAKE_SOURCE, "Update Listed Package Source", |draft, _| draft.take_source(), SourceDraft::has_typed_source),
        (TAKE_MAPPING, "Add Listed Package Source Mapping", |draft, _| draft.take_mapping(), SourceDraft::has_typed_mapping),
        (DROP_MAPPING, "Remove Listed Package Source Mapping", |draft, _| draft.remove_mapping(), |draft| draft.mapping().is_some()),
        (DROP_MAPPINGS, "Remove All Package Source Mappings", |draft, _| draft.remove_mappings(), |draft| !draft.mappings().is_empty()),
    ];
    for (id, label, act, check) in buttons {
        register(app, Command::new(id, label), "", act)?;
        enable(app, id, check);
    }
    Ok(())
}

/// Registers `command`, which changes the draft with `act` and what it gets in the argument `argument`, and shows the page anew.
fn register(app: &mut App, command: Command, argument: &'static str, act: DraftAction) -> Result<(), CommandError> {
    let handler = Rc::new(move |arguments: &CommandArguments, handler_app: &mut App| {
        let given = arguments.get(argument).unwrap_or_default().to_owned();
        let outcome = act(&mut handler_app.global_mut::<SourceSettings>().draft, &given);
        refresh_options_page(handler_app);
        outcome
    });
    CommandDispatcher::register(app, command.with_agent_access(USER_ONLY), Some(handler))
}

/// Lets the command `id` run only while `check` holds for the draft.
fn enable(app: &mut App, id: CommandId, check: DraftCheck) {
    CommandDispatcher::set_enablement(
        app,
        id,
        Rc::new(move |enabled_app| enabled_app.try_global::<SourceSettings>().is_some_and(|settings| check(&settings.draft))),
    );
}

/// Opens the selected configuration file in the editor, behind the options window (OPTNUGET-030).
fn open_selected_file(app: &mut App) -> Result<(), String> {
    let draft = &app.global::<SourceSettings>().draft;
    let file = draft.file().and_then(|number| draft.files()?.files().get(number)).ok_or("No configuration file is selected.")?;
    let path = file.path.to_string_lossy().into_owned();
    let outcome = CommandDispatcher::run(OPEN_FILE, &CommandArguments::default().with("path", path), app);
    if let CommandOutcome::Failed { message } = outcome { Err(message) } else { Ok(()) }
}

/// Returns a text that is there only as long as something is so.
fn note(text: impl Into<SharedString>) -> OptionsItem {
    let text = text.into();
    OptionsItem::Text(OptionsText::Following(Rc::new(move |_| text.clone())))
}

/// Returns what is said while the files are not known.
fn state_of_reading(draft: &SourceDraft) -> Option<OptionsItem> {
    match (draft.trouble(), draft.files()) {
        (Some(trouble), _) => Some(note(trouble.to_owned())),
        (None, None) => Some(note("Reading the NuGet configuration files...")),
        (None, Some(_)) => None,
    }
}

/// Returns what is on the page Configuration Files (OPTNUGET-030).
fn file_contents(draft: &SourceDraft) -> Vec<OptionsItem> {
    let files = draft.files().map_or_default(NugetFiles::files);
    let row = |(number, file): (usize, &NugetFile)| OptionsListRow {
        id: number.to_string(),
        text: file.path.to_string_lossy().into_owned().into(),
        detail: None,
        // The folder can tell who uses the computer.
        told: file.path.file_name().unwrap_or_default().to_string_lossy().into_owned().into(),
        is_checked: false,
    };
    let list = OptionsList {
        name: "configuration-files",
        label: "Configuration Files:",
        rows: files.iter().enumerate().map(row).collect(),
        selected: draft.file().map(|number| number.to_string()),
        visible_rows: 14,
        select: SELECT_FILE,
        switch: None,
        reorder: None,
        tools: Vec::new(),
    };
    vec![
        OptionsItem::List(list),
        OptionsItem::Text(OptionsText::Fixed("What a file further up says goes before what those below it say.")),
        OptionsItem::Link { label: "How the configuration files work together", command: SHOW_MANUAL },
        OptionsItem::Button { label: "Open", command: OPEN_CONFIGURATION },
    ]
}

/// Returns the row of `source`.
fn source_row(source: &ConfiguredSource) -> OptionsListRow {
    let address = source.shown_address();
    OptionsListRow {
        id: told_name(source),
        text: told_name(source).into(),
        told: format!("{}: {}", told_name(source), told_address(&address)).into(),
        detail: Some(address.into()),
        is_checked: source.is_enabled(),
    }
}

/// Returns what is on the page Package Sources (OPTNUGET-014 to OPTNUGET-020).
fn source_contents(draft: &SourceDraft) -> Vec<OptionsItem> {
    let (machine_wide, own): (Vec<_>, Vec<_>) = draft.sources().into_iter().partition(ConfiguredSource::is_machine_wide);
    let selected = draft.source().map(|source| told_name(&source));
    let list = |name, label, sources: &[ConfiguredSource], visible_rows| OptionsList {
        name,
        label,
        rows: sources.iter().map(source_row).collect(),
        selected: selected.clone(),
        visible_rows,
        select: SELECT_SOURCE,
        switch: Some(SWITCH_SOURCE),
        reorder: None,
        tools: Vec::new(),
    };
    let tools = vec![
        OptionsListTool { icon: "status-plus", label: "Add Source", command: NEW_SOURCE },
        OptionsListTool { icon: "remove", label: "Remove Source", command: DROP_SOURCE },
        OptionsListTool { icon: "chevron-up", label: "Move Source Up", command: RAISE_SOURCE },
        OptionsListTool { icon: "chevron-down", label: "Move Source Down", command: LOWER_SOURCE },
    ];
    let (name, address) = draft.source_texts();
    // What is being typed can be a password, so agents read only what is in the list.
    let is_typed = draft.has_typed_source();
    let text_box = |box_name, label, text: &str, told: String, command| OptionsTextBox {
        name: box_name,
        label,
        text: text.to_owned(),
        told: (!is_typed).then_some(told),
        is_enabled: draft.can_edit_source(),
        command,
        buttons: Vec::new(),
        message: None,
    };
    vec![
        OptionsItem::List(OptionsList { tools, reorder: Some((RAISE_SOURCE, LOWER_SOURCE)), ..list("package-sources", "Package sources:", &own, 5) }),
        OptionsItem::List(list("machine-wide-package-sources", "Machine-wide package sources:", &machine_wide, 2)),
        OptionsItem::TextBox(text_box("package-source-name", "Name:", name, name.to_owned(), TYPE_NAME)),
        OptionsItem::TextBox(OptionsTextBox {
            buttons: vec![("...", CHOOSE_FOLDER), ("Update", TAKE_SOURCE)],
            message: draft.source_message().map(str::to_owned),
            ..text_box("package-source-address", "Source:", address, told_address(address), TYPE_ADDRESS)
        }),
    ]
}

/// Returns what is on the page Package Source Mapping (OPTNUGET-031, OPTNUGET-032).
fn mapping_contents(draft: &SourceDraft) -> Vec<OptionsItem> {
    let row = |id: String, text: SharedString, detail: Option<SharedString>, is_checked| {
        let told = detail.as_ref().map_or_else(|| text.clone(), |sources| format!("{text}: {sources}").into());
        OptionsListRow { id, text, detail, told, is_checked }
    };
    let mappings = draft.mappings().into_iter().map(|mapping| {
        let sources = mapping.sources.iter().map(|name| told_address(name)).collect::<Vec<_>>().join(", ");
        row(mapping.pattern.clone(), mapping.pattern.into(), Some(sources.into()), false)
    });
    let sources = draft.sources().into_iter().map(|source| {
        let is_ticked = draft.is_ticked(source.name());
        row(told_name(&source), told_name(&source).into(), None, is_ticked)
    });
    let list = |name, label, rows, selected: Option<&str>, visible_rows, select, switch| {
        OptionsItem::List(OptionsList {
            name,
            label,
            rows,
            selected: selected.map(str::to_owned),
            visible_rows,
            select,
            switch,
            reorder: None,
            tools: Vec::new(),
        })
    };
    vec![
        list("package-source-mappings", "Package Source Mappings:", mappings.collect(), draft.mapping(), 4, SELECT_MAPPING, None),
        OptionsItem::Button { label: "Remove", command: DROP_MAPPING },
        OptionsItem::Button { label: "Remove All", command: DROP_MAPPINGS },
        OptionsItem::TextBox(OptionsTextBox {
            name: "package-source-pattern",
            label: "Pattern:",
            text: draft.pattern().to_owned(),
            told: Some(draft.pattern().to_owned()),
            is_enabled: draft.files().is_some(),
            command: TYPE_PATTERN,
            buttons: vec![("Add", TAKE_MAPPING)],
            message: draft.mapping_message().map(str::to_owned),
        }),
        list("package-source-choices", "Sources for the pattern:", sources.collect(), draft.marked(), 6, MARK_SOURCE, Some(TICK_SOURCE)),
    ]
}
