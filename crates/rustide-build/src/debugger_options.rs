//! The options of the debugger that a session follows (OPTDEBUG-021 to OPTDEBUG-026), and what they say about the start of a program.

use std::collections::BTreeMap;

use gpui::App;
use rustide_user_interface::{RegistrationError, Setting, SettingsRegistry};

/// Whether only the user's own code counts for steps (OPTDEBUG-021).
pub(crate) const MY_CODE_ONLY: Setting<bool> = Setting {
    name: "debug.my-code-only",
    default: true,
    description: "Whether steps stop only in your own code: that of the modules with symbols, without what is marked as not yours. A change counts from the next start of the debugger on.",
};

/// Whether Rustide warns when the debugged program has none of the user's own code (OPTDEBUG-022).
pub(crate) const WARN_WITHOUT_MY_CODE: Setting<bool> = Setting {
    name: "debug.warn-without-my-code",
    default: true,
    description: "Whether Rustide says so when the program that you debug was loaded without symbols, so that breakpoints in it are not reached and steps pass over it.",
};

/// Whether code that is compiled while the debugged program runs is left unoptimized (OPTDEBUG-023).
pub(crate) const SUPPRESS_OPTIMIZATION: Setting<bool> = Setting {
    name: "debug.suppress-optimization",
    default: false,
    description: "Whether modules without symbols are left unoptimized too when they are compiled while the program runs, as the debugger always does with modules that have symbols. The program is easier to debug and runs more slowly. A change counts from the next start of the debugger on.",
};

/// Whether the debugged program uses no code that was compiled before (OPTDEBUG-023).
pub(crate) const PREVENT_PRECOMPILED_CODE: Setting<bool> = Setting {
    name: "debug.prevent-precompiled-code",
    default: false,
    description: "Whether the debugged program compiles everything while it runs, the framework too, instead of using code that was compiled before. It starts more slowly. A change counts from the next start of the debugger on.",
};

/// Whether steps go over properties and operators (OPTDEBUG-024).
pub(crate) const STEP_OVER_PROPERTIES: Setting<bool> = Setting {
    name: "debug.step-over-properties",
    default: true,
    description: "Whether Step Into goes over properties and operators instead of stopping in them. A change counts from the next start of the debugger on.",
};

/// Whether a source file must be the one that the program was built from (OPTDEBUG-025).
pub(crate) const REQUIRE_MATCHING_SOURCE: Setting<bool> = Setting {
    name: "debug.require-matching-source",
    default: true,
    description: "Whether the next statement is marked only in a source file that is the same as when the program was built. In a file that was changed since then the mark could stand at another statement. A change counts from the next pause on.",
};

/// Whether the next statement and the statements with breakpoints have a fill (OPTDEBUG-026).
pub(crate) const HIGHLIGHT_STATEMENTS: Setting<bool> = Setting {
    name: "debug.highlight-statements",
    default: true,
    description: "Whether the next statement and the statements with breakpoints have a colored background. The signs in the margin are there either way.",
};

/// Every setting of this file.
const SETTINGS: [&Setting<bool>; 7] = [
    &MY_CODE_ONLY,
    &WARN_WITHOUT_MY_CODE,
    &SUPPRESS_OPTIMIZATION,
    &PREVENT_PRECOMPILED_CODE,
    &STEP_OVER_PROPERTIES,
    &REQUIRE_MATCHING_SOURCE,
    &HIGHLIGHT_STATEMENTS,
];

/// The variables by which the .NET runtime is told how to compile, each with the setting that, while it is on, gives it the value beside it (OPTDEBUG-023).
const RUNTIME_VARIABLES: [(&Setting<bool>, &str, &str); 2] =
    [(&SUPPRESS_OPTIMIZATION, "DOTNET_JITMinOpts", "1"), (&PREVENT_PRECOMPILED_CODE, "DOTNET_ReadyToRun", "0")];

/// Registers the settings.
///
/// # Errors
///
/// Returns [`RegistrationError::DuplicateSetting`] when one of them is registered already.
pub(crate) fn register_debugger_settings(app: &mut App) -> Result<(), RegistrationError> {
    SETTINGS.into_iter().try_for_each(|setting| SettingsRegistry::register(app, setting).map_err(|name| RegistrationError::DuplicateSetting { name }))
}

/// Returns the environment variables that a program gets which is started under the debugger now (OPTDEBUG-023). An option that is off adds none, so that a
/// variable which the user has set counts as before.
pub(crate) fn environment_of_start(app: &App) -> BTreeMap<String, String> {
    let chosen = RUNTIME_VARIABLES.into_iter().filter(|(setting, ..)| SettingsRegistry::get(app, setting));
    chosen.map(|(_, name, value)| (name.to_owned(), value.to_owned())).collect()
}
