//! The text document editor: [`register_text_editor`].

use std::{
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
};

use gpui::{App, SharedString};
use rustide_commands::{CommandError, CommandId};
use rustide_editor::{BraceIndentationProvider, BraceStructureProvider};
use rustide_platform::can_add_html_to_clipboard;
use rustide_user_interface::{DocumentEditorFactory, DocumentEntry, SettingsRegistry, register_document_editor, register_new_document_opener};

use crate::{
    EditorView, LanguageSupport,
    change_mark_press::register_open_from_margin,
    change_tracking::register_change_tracking,
    clipboard_history_list::register_clipboard_history,
    code_formatting::register_code_formatting,
    comparison_document::register_comparisons,
    comparison_files::register_comparing_files,
    comparison_modes::register_modes,
    comparison_moving::register_moving,
    comparison_state::register_comparison_state,
    comparison_summary::register_summary,
    completion_commands::register_completion_commands,
    completion_list_view::register_completion_preferences,
    csharp_options::register_csharp_options,
    diagnostic_help::register_diagnostic_help,
    editor_advanced_options::register_editor_advanced_options,
    editor_commands::register_editor_commands,
    editor_context_menu::register_editor_context_menu,
    editor_options::register_editor_options,
    file_health::register_file_health,
    followed_settings::register_followed_settings,
    go_to_line::register_go_to_line,
    hint_box::register_hint_box,
    held_documents::held_document,
    horizontal_scroll_bar::HORIZONTAL_SCROLL_BAR_LOCATION,
    inheritance_margin::register_inheritance_margin,
    inserted_file::register_inserted_file,
    invisible_characters::register_white_space_command,
    language_support::{data_file_contents, has_slash_line_comments, is_brace_language, is_data_file},
    last_zoom::LAST_ZOOM,
    method_navigation::register_method_navigation,
    navigation_bar::register_navigation_bar,
    parameter_info::register_parameter_info,
    peek_definition::register_peek_definition,
    peek_difference::prepare_documents_state,
    pointed_value::register_show_value,
    quick_action_menu::register_quick_actions,
    reference_hints::register_reference_hints,
    reference_list::register_reference_list,
    reference_search_command::register_reference_search,
    region_opening::register_region_opening,
    register_language,
    rename::register_rename,
    rename_box_commands::register_rename_box,
    rename_options::register_rename_options,
    rich_copy::register_rich_copy,
    split_editor::register_split_editor,
    sticky_scroll::register_sticky_scroll,
    symbol_highlights::register_highlights,
    symbol_information::register_symbol_information,
    symbol_navigation::register_symbol_navigation,
    symbol_results_commands::register_symbol_results_commands,
    text_drop::register_text_drag,
    unnecessary_code::register_unnecessary_code,
};

/// The text editor's identifier among the document editors.
pub const TEXT_EDITOR: &str = "text";

/// Registers the text editor: it opens any file, so editors registered later for particular files win over it. Also
/// registers the editor's commands and settings, and the brace structure provider, the brace indentation provider and the `//` line
/// comments for languages written with braces; it registers no bracket pairs.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when an editor command or setting is already registered.
pub fn register_text_editor(app: &mut App) -> Result<(), CommandError> {
    register_editor_commands(app)?;
    register_completion_commands(app)?;
    register_completion_preferences(app)?;
    register_change_tracking(app)?;
    register_open_from_margin(app)?;
    register_view_settings(app)?;
    register_code_features(app)?;
    register_language(
        app,
        LanguageSupport {
            can_handle: is_brace_language,
            structure_provider: Some(Arc::new(BraceStructureProvider)),
            line_comment: None,
            classifier: None,
            language_service: None,
            indentation_provider: Some(Arc::new(BraceIndentationProvider::default())),
            bracket_pairs: None,
            opening_brace_style: None,
            new_file_contents: None,
        },
    );
    register_language(
        app,
        LanguageSupport {
            can_handle: has_slash_line_comments,
            structure_provider: None,
            line_comment: Some("//"),
            classifier: None,
            language_service: None,
            indentation_provider: None,
            bracket_pairs: None,
            opening_brace_style: None,
            new_file_contents: None,
        },
    );
    register_language(
        app,
        LanguageSupport {
            can_handle: is_data_file,
            structure_provider: None,
            line_comment: None,
            classifier: None,
            language_service: None,
            indentation_provider: None,
            bracket_pairs: None,
            opening_brace_style: None,
            new_file_contents: Some(data_file_contents),
        },
    );
    register_new_document_opener(app, Rc::new(open_new_document));
    register_document_editor(app, DocumentEditorFactory { id: TEXT_EDITOR, can_open: opens_any_file, open: Rc::new(open_document) });
    Ok(())
}

/// Registers the settings of the view: where the horizontal scroll bar is, and the zoom that the user set last, which is on no page of the options window.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
fn register_view_settings(app: &mut App) -> Result<(), CommandError> {
    let duplicate = |name| CommandError::DuplicateId { id: CommandId::new(name) };
    SettingsRegistry::register(app, &HORIZONTAL_SCROLL_BAR_LOCATION).map_err(duplicate)?;
    SettingsRegistry::register(app, &LAST_ZOOM).map_err(duplicate)
}

/// Registers what the editor shows about the meaning of code, with its settings and their pages of the options window, and going to a line.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when some of it is already registered.
fn register_code_features(app: &mut App) -> Result<(), CommandError> {
    register_navigation_bar(app)?;
    register_method_navigation(app)?;
    register_reference_hints(app)?;
    register_reference_list(app)?;
    register_hint_box(app)?;
    register_region_opening(app)?;
    register_highlights(app)?;
    register_symbol_information(app)?;
    register_parameter_info(app)?;
    register_diagnostic_help(app)?;
    register_show_value(app)?;
    register_inheritance_margin(app)?;
    register_unnecessary_code(app)?;
    register_white_space_command(app)?;
    register_go_to_line(app)?;
    register_file_health(app)?;
    register_split_editor(app)?;
    register_comparisons(app)?;
    register_comparing_files(app)?;
    register_moving(app)?;
    register_comparison_state(app)?;
    register_summary(app)?;
    register_modes(app)?;
    register_quick_actions(app)?;
    register_rename(app)?;
    register_rename_box(app)?;
    register_rename_options(app)?;
    register_editor_context_menu(app)?;
    register_symbol_navigation(app)?;
    register_reference_search(app)?;
    register_symbol_results_commands(app)?;
    register_code_formatting(app)?;
    register_peek_definition(app)?;
    prepare_documents_state(app);
    register_sticky_scroll(app)?;
    register_followed_settings(app)?;
    register_text_drag(app)?;
    register_clipboard_history(app)?;
    register_inserted_file(app)?;
    register_editor_options(app)?;
    if can_add_html_to_clipboard() {
        register_rich_copy(app)?;
    }
    register_editor_advanced_options(app)?;
    register_csharp_options(app)
}

/// Returns `true`: the text editor opens any file, and says so when a file is not text.
const fn opens_any_file(_: &Path) -> bool {
    true
}

/// Opens the file at `path` in an editor.
fn open_document(path: PathBuf, app: &mut App) -> DocumentEntry {
    // A comparison may have it open already, and a file is open once (COMPARE-049).
    let view = held_document(&path, app).unwrap_or_else(|| EditorView::open(path, app));
    DocumentEntry::new(&view, app)
}

/// Opens a new document called `name` in an editor, which the document well keeps by `identifier`.
fn open_new_document(identifier: PathBuf, name: SharedString, app: &mut App) -> DocumentEntry {
    let view = EditorView::open_new(identifier, name, app);
    DocumentEntry::new(&view, app)
}
