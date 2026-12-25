//! The [`AutomaticFormatting`] type, the settings that hold the user's choice, and their page of the options window (FORMAT-010, FORMAT-018, OPTCSHARP-006).

use std::sync::atomic::{AtomicBool, Ordering};

use gpui::App;
use rustide_commands::CommandId;
use rustide_language::FormattingTrigger;
use rustide_user_interface::{
    GroupPlace, OptionsEntry, OptionsHeading, OptionsItem, OptionsPage, OptionsSetting, OptionsText, RegistrationError, Setting, SettingsRegistry,
    register_options_page,
};

/// Whether typing formats code: the head before a `{` that is typed, and what the two settings for `;` and `}` say.
pub(crate) const FORMAT_WHEN_TYPING: Setting<bool> = Setting {
    name: "csharp.format-when-typing",
    default: true,
    description: "Whether C# code is formatted while it is typed. While it is off, typing `{`, `;` and `}` formats nothing.",
};

/// Whether typing `;` formats the statement that ends there.
pub(crate) const FORMAT_STATEMENT_ON_SEMICOLON: Setting<bool> = Setting {
    name: "csharp.format-statement-on-semicolon",
    default: true,
    description: "Whether typing `;` formats the C# statement that ends there, unless formatting while typing is off.",
};

/// Whether typing `}` formats the block that ends there.
pub(crate) const FORMAT_BLOCK_ON_CLOSING_BRACE: Setting<bool> = Setting {
    name: "csharp.format-block-on-closing-brace",
    default: true,
    description: "Whether typing `}` formats the C# block that ends there with its statement, unless formatting while typing is off.",
};

/// Whether Enter between a `{` and its `}` formats the block.
pub(crate) const FORMAT_ON_RETURN: Setting<bool> = Setting {
    name: "csharp.format-on-return",
    default: true,
    description: "Whether Enter between the braces of a C# block formats the block and the head before it.",
};

/// Whether pasted code is formatted.
pub(crate) const FORMAT_ON_PASTE: Setting<bool> =
    Setting { name: "csharp.format-on-paste", default: true, description: "Whether C# code is formatted when it is pasted." };

/// The page of the options window.
const FORMATTING_PAGE: OptionsEntry = OptionsEntry {
    id: "text-editor.c-sharp.code-style.formatting.general",
    name: "General",
    parent: Some("text-editor.c-sharp.code-style.formatting"),
    place: Some(GroupPlace::new(100)),
    search_words: &["format", "typing", "paste", "semicolon", "brace", "return", "enter"],
};

/// Opens what there is to read about `.editorconfig` files. It does not exist yet, so its link is drawn as not implemented.
const SHOW_CODE_STYLE_FILES: CommandId = CommandId::new("help.show-code-style-files");

/// What formats C# code without being asked. All documents of a [`crate::CSharpLanguageService`] share one, so that a change of the settings holds for what is
/// typed next in each of them.
#[derive(Debug)]
pub(crate) struct AutomaticFormatting {
    /// What [`FORMAT_WHEN_TYPING`] says.
    when_typing: AtomicBool,
    /// What [`FORMAT_STATEMENT_ON_SEMICOLON`] says.
    on_semicolon: AtomicBool,
    /// What [`FORMAT_BLOCK_ON_CLOSING_BRACE`] says.
    on_closing_brace: AtomicBool,
    /// What [`FORMAT_ON_RETURN`] says.
    on_return: AtomicBool,
    /// What [`FORMAT_ON_PASTE`] says.
    on_paste: AtomicBool,
}

impl AutomaticFormatting {
    /// Returns whether `trigger` formats code (FORMAT-010).
    pub(crate) fn formats_after(&self, trigger: FormattingTrigger) -> bool {
        let is_on = |setting: &AtomicBool| setting.load(Ordering::Relaxed);
        match trigger {
            FormattingTrigger::Typed('{') => is_on(&self.when_typing),
            FormattingTrigger::Typed(';') => is_on(&self.when_typing) && is_on(&self.on_semicolon),
            FormattingTrigger::Typed('}') => is_on(&self.when_typing) && is_on(&self.on_closing_brace),
            FormattingTrigger::Typed(_) => false,
            FormattingTrigger::NewLineBetweenBraces => is_on(&self.on_return),
            FormattingTrigger::Pasted => is_on(&self.on_paste),
        }
    }

    /// Takes over what the settings of `app` say.
    pub(crate) fn follow_settings(&self, app: &App) {
        for (setting, followed) in [
            (&FORMAT_WHEN_TYPING, &self.when_typing),
            (&FORMAT_STATEMENT_ON_SEMICOLON, &self.on_semicolon),
            (&FORMAT_BLOCK_ON_CLOSING_BRACE, &self.on_closing_brace),
            (&FORMAT_ON_RETURN, &self.on_return),
            (&FORMAT_ON_PASTE, &self.on_paste),
        ] {
            followed.store(SettingsRegistry::get(app, setting), Ordering::Relaxed);
        }
    }
}

impl Default for AutomaticFormatting {
    /// Returns what the settings say unless the user has changed them.
    fn default() -> Self {
        Self {
            when_typing: AtomicBool::new(FORMAT_WHEN_TYPING.default),
            on_semicolon: AtomicBool::new(FORMAT_STATEMENT_ON_SEMICOLON.default),
            on_closing_brace: AtomicBool::new(FORMAT_BLOCK_ON_CLOSING_BRACE.default),
            on_return: AtomicBool::new(FORMAT_ON_RETURN.default),
            on_paste: AtomicBool::new(FORMAT_ON_PASTE.default),
        }
    }
}

/// Registers the settings and their page of the options window.
///
/// # Errors
///
/// Returns a [`RegistrationError`] when a setting or the page is already registered.
pub(crate) fn register_automatic_formatting(app: &mut App) -> Result<(), RegistrationError> {
    for setting in [&FORMAT_WHEN_TYPING, &FORMAT_STATEMENT_ON_SEMICOLON, &FORMAT_BLOCK_ON_CLOSING_BRACE, &FORMAT_ON_RETURN, &FORMAT_ON_PASTE] {
        SettingsRegistry::register(app, setting).map_err(|name| RegistrationError::DuplicateSetting { name })?;
    }
    let check_box = |setting, label| OptionsSetting::check_box(setting, label).harmless_for_agents();
    let items = vec![
        OptionsItem::Setting(check_box(&FORMAT_WHEN_TYPING, "Automatically format when typing")),
        OptionsItem::Setting(check_box(&FORMAT_STATEMENT_ON_SEMICOLON, "Automatically format statement on ;").depends_on(&FORMAT_WHEN_TYPING)),
        OptionsItem::Setting(check_box(&FORMAT_BLOCK_ON_CLOSING_BRACE, "Automatically format block on }").depends_on(&FORMAT_WHEN_TYPING)),
        OptionsItem::Setting(check_box(&FORMAT_ON_RETURN, "Automatically format on return")),
        OptionsItem::Setting(check_box(&FORMAT_ON_PASTE, "Automatically format on paste")),
    ];
    let contents = vec![
        OptionsItem::Text(OptionsText::Fixed("Where an .editorconfig file of the solution says how code looks, the file counts and not these pages.")),
        OptionsItem::Link { label: "Learn more", command: SHOW_CODE_STYLE_FILES },
        OptionsItem::Group { heading: Some(OptionsHeading::Text("General")), items },
    ];
    register_options_page(app, OptionsPage { entry: FORMATTING_PAGE, contents })
}

#[cfg(test)]
#[path = "../tests/unit/automatic_formatting.rs"]
mod tests;
