//! The page Debugging > General of the options window (OPTDEBUG-001, OPTDEBUG-027, OPTDEBUG-028), and the command of the Debug menu that opens it
//! (OPTDEBUG-029).

use std::rc::Rc;

use gpui::App;
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandId, CommandOutcome};
use rustide_user_interface::{
    CommandDispatcher, CommandHandler, GroupPlace, HIGHLIGHT_STATEMENTS, OptionsEntry, OptionsHeading, OptionsItem, OptionsPage, OptionsSetting,
    REQUIRE_MATCHING_SOURCE, RegistrationError, SHOW_OPTIONS, Setting, SettingsRegistry, register_options_page,
};

use crate::{
    console_service::CLOSE_CONSOLE,
    debugger_options::{BREAK_ALL_PROGRAMS, MY_CODE_ONLY, PREVENT_PRECOMPILED_CODE, STEP_OVER_PROPERTIES, SUPPRESS_OPTIMIZATION, WARN_WITHOUT_MY_CODE},
    front_on_pause::BRING_TO_FRONT_ON_PAUSE,
};

/// The page.
const GENERAL_PAGE: OptionsEntry = OptionsEntry {
    id: "debugging.general",
    name: "General",
    parent: Some("debugging"),
    place: Some(GroupPlace::new(100)),
    search_words: &["debugger", "breakpoint", "step", "my code", "symbols", "optimization", "source", "highlight", "foreground", "console"],
};

/// Opens the options window at the page (OPTDEBUG-029).
const DEBUG_OPTIONS: Command = Command::new(CommandId::new("debug.options"), "Options...")
    .with_icon("gear")
    .with_agent_access(AgentAccess::UserOnly { reason: "Only the user can use the Options window." });

/// A row of the page.
enum Row {
    /// A setting that agents may change too.
    Harmless(&'static Setting<bool>, &'static str),
    /// A setting that protects the user, who alone may change it (OPTDEBUG-028).
    Protecting(&'static Setting<bool>, &'static str),
    /// A setting that protects the user and depends on another one.
    ProtectingBelow(&'static Setting<bool>, &'static str, &'static Setting<bool>),
    /// The setting with this name, which another feature brings, or this one only on some systems, and agents may change; planned while it is not there
    /// (OPTDEBUG-027, OPTDEBUG-033).
    HarmlessOfOther(&'static str, &'static str),
    /// The setting with this name, which another feature brings and which protects the user; planned while it is not there.
    ProtectingOfOther(&'static str, &'static str),
    /// A setting that Rustide does not have yet.
    Planned(&'static str),
    /// A setting that Rustide does not have yet and that will depend on the one above it.
    PlannedBelow(&'static str),
}

/// The rows of the page, top to bottom (OPTDEBUG-001).
const ROWS: [Row; 35] = [
    Row::ProtectingOfOther("debug.confirm-delete-all-breakpoints", "Ask before deleting all breakpoints"),
    Row::Harmless(&BREAK_ALL_PROGRAMS, "Break all processes when one process breaks"),
    Row::Planned("Enable address-level debugging"),
    Row::PlannedBelow("Show disassembly if source is not available"),
    Row::Planned("Enable breakpoint filters"),
    Row::HarmlessOfOther("debug.show-exception-window", "Use the new exception window"),
    Row::Harmless(&MY_CODE_ONLY, "Enable My Code Only"),
    Row::ProtectingBelow(&WARN_WITHOUT_MY_CODE, "Warn if no user code on start debugging", &MY_CODE_ONLY),
    Row::Planned("Automatically deoptimize debugged functions when possible"),
    Row::Harmless(&SUPPRESS_OPTIMIZATION, "Suppress JIT optimization on module load"),
    Row::Harmless(&PREVENT_PRECOMPILED_CODE, "Prevent using precompiled images on module load"),
    Row::Harmless(&STEP_OVER_PROPERTIES, "Step over properties and operators"),
    Row::Planned("Enable property evaluation and other implicit function calls"),
    Row::PlannedBelow("Call string-conversion function on objects in variables windows"),
    Row::Planned("Enable source server support"),
    Row::PlannedBelow("Print source server diagnostic messages to the Output window"),
    Row::PlannedBelow("Always run untrusted source server commands without prompting"),
    Row::Planned("Enable Source Link support"),
    Row::PlannedBelow("Fall back to the credential helper for all Source Link requests"),
    Row::Protecting(&REQUIRE_MATCHING_SOURCE, "Require source files to exactly match the original version"),
    Row::Planned("Redirect all Output window text to the Immediate window"),
    Row::Planned("Show raw structure of objects in variables windows"),
    Row::Planned("Warn when using custom debugger visualizers against potentially unsafe processes"),
    Row::HarmlessOfOther("debug.diagnostic-tools", "Enable Diagnostic Tools while debugging"),
    Row::HarmlessOfOther("debug.show-elapsed-time", "Show elapsed time in the editor while debugging"),
    Row::Planned("Enable Hot Reload"),
    Row::HarmlessOfOther("debug.show-run-to-click", "Show Run To Click button while debugging"),
    Row::HarmlessOfOther(CLOSE_CONSOLE.name, "Automatically close the console when debugging stops"),
    Row::Harmless(&BRING_TO_FRONT_ON_PAUSE, "Bring Rustide to the foreground when breaking in the debugger"),
    Row::Planned("Enable fast expression evaluation"),
    Row::Planned("Enable the External Sources node in Solution Explorer"),
    Row::HarmlessOfOther("debug.keep-expanded-values-open", "Keep expanded data tips open until clicked away"),
    Row::Planned("Automatically decompile to source when needed"),
    Row::Harmless(&HIGHLIGHT_STATEMENTS, "Highlight current statement and statements with breakpoints"),
    Row::Planned("Show variable values inline in editor while debugging"),
];

impl Row {
    /// Returns the row as the options window takes it.
    fn to_item(&self) -> OptionsItem {
        let shown = match *self {
            Self::Harmless(setting, label) => OptionsSetting::check_box(setting, label).harmless_for_agents(),
            Self::Protecting(setting, label) => OptionsSetting::check_box(setting, label),
            Self::ProtectingBelow(setting, label, above) => OptionsSetting::check_box(setting, label).depends_on(above),
            Self::HarmlessOfOther(name, label) => return of_other_feature(name, label, OptionsSetting::check_box_named(name, label).harmless_for_agents()),
            Self::ProtectingOfOther(name, label) => return of_other_feature(name, label, OptionsSetting::check_box_named(name, label)),
            Self::Planned(label) => OptionsSetting::planned(label),
            Self::PlannedBelow(label) => OptionsSetting::planned(label).indented(),
        };
        OptionsItem::Setting(shown)
    }
}

/// Returns the row of the setting `name` of another feature: `shown` while that setting is registered, and one that is planned, with `label`, while it is not.
fn of_other_feature(name: &'static str, label: &'static str, shown: OptionsSetting) -> OptionsItem {
    OptionsItem::Following(Rc::new(move |app| {
        let is_there = SettingsRegistry::settings(app).iter().any(|(registered, _)| *registered == name);
        vec![OptionsItem::Setting(if is_there { shown } else { OptionsSetting::planned(label) })]
    }))
}

/// Opens the options window at the page. The window belongs to the shell, so it is asked with its command, and says itself what keeps it from opening.
///
/// # Errors
///
/// Returns why the window did not open.
fn show_page(app: &mut App) -> Result<(), String> {
    match CommandDispatcher::run(SHOW_OPTIONS, &CommandArguments::default().with("page", GENERAL_PAGE.id), app) {
        CommandOutcome::Completed | CommandOutcome::Started { .. } | CommandOutcome::Asked { .. } => Ok(()),
        CommandOutcome::Failed { message } | CommandOutcome::NotImplemented { message } => Err(message),
        CommandOutcome::Unknown => Err("Rustide runs without the options window here.".to_owned()),
    }
}

/// Registers the page and the command that opens it. The settings on it are registered by then.
///
/// # Errors
///
/// Returns a [`RegistrationError`] when the page or the command is registered already.
pub(crate) fn register_debugger_page(app: &mut App) -> Result<(), RegistrationError> {
    let items = ROWS.iter().map(Row::to_item).collect();
    let contents = vec![OptionsItem::Group { heading: Some(OptionsHeading::Text("General")), items }];
    register_options_page(app, OptionsPage { entry: GENERAL_PAGE, contents })?;
    let show: CommandHandler = Rc::new(|_, handler_app| show_page(handler_app));
    CommandDispatcher::register(app, DEBUG_OPTIONS, Some(show))?;
    Ok(())
}
