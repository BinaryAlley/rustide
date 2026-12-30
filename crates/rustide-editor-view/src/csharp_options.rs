//! The page Text Editor > C# > Advanced of the options window (OPTCSHARP-004), which has settings of several features.

use std::rc::Rc;

use gpui::App;
use rustide_commands::{CommandError, CommandId};
use rustide_user_interface::{
    GroupPlace, OptionsEntry, OptionsHeading, OptionsItem, OptionsPage, OptionsSetting, Setting, SettingsRegistry, register_options_page,
};

use crate::{
    inheritance_margin::{COMBINE_INHERITANCE_MARGIN_WITH_INDICATOR_MARGIN, INCLUDE_GLOBAL_IMPORTS_IN_INHERITANCE_MARGIN, SHOW_INHERITANCE_MARGIN},
    region_opening::COLLAPSE_REGIONS_ON_FILE_OPEN,
    symbol_highlights::HIGHLIGHT_SYMBOL,
    symbol_information::SHOW_REMARKS,
    unnecessary_code::{FADE_OUT_UNREACHABLE_CODE, FADE_OUT_UNUSED_USINGS},
};

/// The page of the options window.
const ADVANCED_PAGE: OptionsEntry = OptionsEntry {
    id: "text-editor.c-sharp.advanced",
    name: "Advanced",
    parent: Some("text-editor.c-sharp"),
    place: Some(GroupPlace::new(400)),
    search_words: &[
        "usings",
        "sort",
        "highlight",
        "references",
        "remarks",
        "inheritance",
        "margin",
        "fading",
        "unnecessary",
        "regular expressions",
        "JSON",
        "completion",
        "outlining",
        "collapse",
        "regions",
    ],
};

/// A setting on the page.
enum PageSetting {
    /// One of the editor.
    Own(&'static Setting<bool>),
    /// One that the C# language registers, by its name. While it is not there, nothing would follow it.
    OfLanguage(&'static str),
    /// One that Rustide does not have yet.
    Planned,
}

/// One group of the page: its heading and the settings in it, each with its label on the page.
struct OptionGroup {
    /// The heading of the group.
    heading: &'static str,
    /// The settings in the group, in order, each with its label.
    items: &'static [(PageSetting, &'static str)],
}

/// The groups of the page in its order. The features register the settings themselves.
const GROUPS: [OptionGroup; 8] = [
    OptionGroup {
        heading: "Using Directives",
        items: &[
            (PageSetting::OfLanguage("csharp.sort-system-usings-first"), "Place 'System' directives first when sorting usings"),
            (PageSetting::OfLanguage("csharp.separate-using-groups"), "Separate using directive groups"),
        ],
    },
    OptionGroup { heading: "Highlighting", items: &[(PageSetting::Own(&HIGHLIGHT_SYMBOL), "Highlight references to symbol under cursor")] },
    OptionGroup {
        heading: "Outlining",
        items: &[
            (PageSetting::Own(&COLLAPSE_REGIONS_ON_FILE_OPEN), "Collapse #regions on file open"),
            // Collapse to Definitions does not exist yet, so nothing could follow it (EDITOR-075).
            (PageSetting::Planned, "Collapse #regions when collapsing to definitions"),
        ],
    },
    OptionGroup {
        heading: "Fading",
        items: &[
            (PageSetting::Own(&FADE_OUT_UNUSED_USINGS), "Fade out unused usings"),
            (PageSetting::Planned, "Fade out unused members"),
            (PageSetting::Own(&FADE_OUT_UNREACHABLE_CODE), "Fade out unreachable code"),
        ],
    },
    OptionGroup { heading: "Editor Help", items: &[(PageSetting::Own(&SHOW_REMARKS), "Show remarks in Quick Info")] },
    OptionGroup {
        heading: "Regular Expressions",
        items: &[
            (PageSetting::OfLanguage("csharp.colorize-regular-expressions"), "Colorize regular expressions"),
            (PageSetting::Planned, "Show completion list"),
        ],
    },
    OptionGroup { heading: "JSON strings", items: &[(PageSetting::OfLanguage("csharp.colorize-json-strings"), "Colorize JSON strings")] },
    OptionGroup {
        heading: "Inheritance Margin",
        items: &[
            (PageSetting::Own(&SHOW_INHERITANCE_MARGIN), "Show inheritance margin"),
            (PageSetting::Own(&COMBINE_INHERITANCE_MARGIN_WITH_INDICATOR_MARGIN), "Combine inheritance margin with indicator margin"),
            (PageSetting::Own(&INCLUDE_GLOBAL_IMPORTS_IN_INHERITANCE_MARGIN), "Include global imports"),
        ],
    },
];

/// Registers the page.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when it is already registered.
pub(crate) fn register_csharp_options(app: &mut App) -> Result<(), CommandError> {
    let contents = GROUPS
        .iter()
        .map(|group| {
            let items = group.items.iter().map(|(setting, label)| item_of(setting, label)).collect();
            OptionsItem::Group { heading: Some(OptionsHeading::Text(group.heading)), items }
        })
        .collect();
    let duplicate = |_| CommandError::DuplicateId { id: CommandId::new(ADVANCED_PAGE.id) };
    register_options_page(app, OptionsPage { entry: ADVANCED_PAGE, contents }).map_err(duplicate)
}

/// Returns `setting` with `label` as an item of the page. None of them can do harm, so agents may change them.
fn item_of(setting: &PageSetting, label: &'static str) -> OptionsItem {
    match *setting {
        PageSetting::Own(own) => OptionsItem::Setting(OptionsSetting::check_box(own, label).harmless_for_agents()),
        PageSetting::OfLanguage(name) => OptionsItem::Following(Rc::new(move |app| {
            let is_there = SettingsRegistry::settings(app).iter().any(|(registered, _)| *registered == name);
            let shown = if is_there { OptionsSetting::check_box_named(name, label).harmless_for_agents() } else { OptionsSetting::planned(label) };
            vec![OptionsItem::Setting(shown)]
        })),
        PageSetting::Planned => OptionsItem::Setting(OptionsSetting::planned(label)),
    }
}
