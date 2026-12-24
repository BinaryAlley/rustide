//! The [`LoadedModules`] type: what the debugged program has loaded, for the options that need to know it (OPTDEBUG-022, OPTDEBUG-025).

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

use gpui::{App, AppContext as _, Context, Entity, Subscription};
use rustide_platform::can_be_local_file;
use rustide_user_interface::{DebugPhase, DebugService, DebuggedModule, SettingsRegistry};

use crate::{
    debugger_options::{MY_CODE_ONLY, REQUIRE_MATCHING_SOURCE, WARN_WITHOUT_MY_CODE},
    source_comparison::SourceComparison,
};

/// What is known of a source file of the debugged program (OPTDEBUG-025).
#[derive(Debug)]
pub(crate) enum SourceState {
    /// It is the one that the program was built from, or nobody can say or asks.
    Matching,
    /// It was changed after the program was built.
    Changed,
    /// It was not compared yet.
    Unknown(SourceComparison),
}

/// The modules of the running session that have symbols, and the source files that were compared with them. It warns when the program itself has no symbols.
pub(crate) struct LoadedModules {
    /// The files of the modules with symbols that are ordinary files on this computer, each once.
    with_symbols: Vec<PathBuf>,
    /// The source files that were compared in this session, each with whether it was changed after the build.
    compared: BTreeMap<PathBuf, bool>,
    /// Whether the user was warned in this session.
    has_warned: bool,
    /// The subscriptions to the session.
    _subscriptions: [Subscription; 2],
}

impl LoadedModules {
    /// Creates the service, which follows the debugging session from now on.
    pub(crate) fn follow_session(app: &mut App) -> Entity<Self> {
        let debug = DebugService::global(app);
        app.new(|context| {
            let subscriptions = [
                context.subscribe(&debug, |this: &mut Self, source, module, module_context| this.take_module(&source, module, module_context)),
                context.observe(&debug, |this, _, observer_context| this.forget(observer_context)),
            ];
            Self { with_symbols: Vec::new(), compared: BTreeMap::new(), has_warned: false, _subscriptions: subscriptions }
        })
    }

    /// Returns what is known of the source file at `source`, by the option as it is now.
    pub(crate) fn state_of(&self, source: &Path, app: &App) -> SourceState {
        if self.with_symbols.is_empty() || !SettingsRegistry::get(app, &REQUIRE_MATCHING_SOURCE) {
            return SourceState::Matching;
        }
        match self.compared.get(source) {
            Some(false) => SourceState::Matching,
            Some(true) => SourceState::Changed,
            None => SourceState::Unknown(SourceComparison::new(source.to_path_buf(), self.with_symbols.clone())),
        }
    }

    /// Keeps for the rest of the session whether the source file at `source` was changed after the build, as a comparison has found.
    pub(crate) fn keep(&mut self, source: PathBuf, is_changed: bool) {
        self.compared.insert(source, is_changed);
    }

    /// Takes `module`, which the program has loaded.
    fn take_module(&mut self, debug: &Entity<DebugService>, module: &DebuggedModule, context: &mut Context<'_, Self>) {
        match module.has_symbols {
            Some(true) => {
                if can_be_local_file(&module.path) && !self.with_symbols.contains(&module.path) {
                    self.with_symbols.push(module.path.clone());
                }
            }
            Some(false) if module.is_program => self.warn(debug, module, context),
            Some(false) | None => {}
        }
    }

    /// Says that `module`, the program itself, has no symbols, if the options ask for that and it was not said yet (OPTDEBUG-022).
    fn warn(&mut self, debug: &Entity<DebugService>, module: &DebuggedModule, context: &mut Context<'_, Self>) {
        let is_wanted = SettingsRegistry::get(context, &MY_CODE_ONLY) && SettingsRegistry::get(context, &WARN_WITHOUT_MY_CODE);
        if self.has_warned || !is_wanted {
            return;
        }
        self.has_warned = true;
        let project = &module.project_name;
        let text =
            format!("{project} was loaded without symbols, so none of it counts as your code: breakpoints in it are not reached, and steps pass over it.");
        debug.update(context, |service, debug_context| service.warn(text, debug_context));
    }

    /// Forgets everything once there is no session any more.
    fn forget(&mut self, app: &App) {
        if DebugService::phase(app) == DebugPhase::Stopped {
            self.with_symbols.clear();
            self.compared.clear();
            self.has_warned = false;
        }
    }
}
