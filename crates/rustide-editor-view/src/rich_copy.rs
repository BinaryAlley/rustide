//! Copying text with its colors for other programs (EDITOR-145): the [`RichClipboard`] trait and the settings.

use std::{fmt, io, sync::Arc, time::Duration};

use gpui::{App, Global};
use rustide_commands::{CommandError, CommandId};
use rustide_editor::{ColoredCopy, CopiedText};
use rustide_theme::Theme;
use rustide_user_interface::{ActiveTheme, Setting, SettingsRegistry};

/// How often the clipboard is asked to take the colors, since another program may have it open for a moment.
const ATTEMPTS: usize = 10;

/// How long to wait between two attempts.
const PAUSE: Duration = Duration::from_millis(20);

/// Whether copied text keeps its colors for other programs.
pub(crate) const COPY_RICH_TEXT: Setting<bool> = Setting {
    name: "editor.copy-rich-text",
    default: true,
    description: "Whether text that is copied or cut keeps its colors for programs that take them. The plain text is always there too.",
};

/// How many characters a text may have for that.
pub(crate) const RICH_TEXT_MAXIMUM_LENGTH: Setting<RichTextLength> = Setting {
    name: "editor.rich-text-maximum-length",
    default: RichTextLength(10_240),
    description: "How many characters a copied text may have to keep its colors, from 1 to 1000000. A longer one is copied without them.",
};

/// A number of characters from 1 to 1,000,000.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(try_from = "u32", into = "u32")]
pub(crate) struct RichTextLength(u32);

impl From<RichTextLength> for u32 {
    fn from(length: RichTextLength) -> Self {
        length.0
    }
}

impl TryFrom<u32> for RichTextLength {
    type Error = String;

    fn try_from(count: u32) -> Result<Self, Self::Error> {
        if (1..=1_000_000).contains(&count) { Ok(Self(count)) } else { Err(format!("{count} is not from 1 to 1000000")) }
    }
}

/// Takes the colored form of a text that is on the clipboard. [`SystemRichClipboard`] is the one of the desktop. It has to be asked for with
/// [`use_rich_clipboard`]: without one, text is copied without its colors, so that no test changes what the user has copied.
pub trait RichClipboard: fmt::Debug + Send + Sync {
    /// Puts `html`, a piece of HTML, beside `text`, the plain text that was put on the clipboard just before. Called on a background thread, and again after a
    /// moment when it fails.
    ///
    /// # Errors
    ///
    /// Returns why the clipboard did not take it. The plain text is there all the same.
    fn add_html(&self, text: &str, html: &str) -> io::Result<()>;
}

/// The clipboard of the desktop.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemRichClipboard;

impl RichClipboard for SystemRichClipboard {
    fn add_html(&self, text: &str, html: &str) -> io::Result<()> {
        rustide_platform::add_html_to_clipboard(text, html)
    }
}

/// The clipboard that gets the colors.
#[derive(Debug)]
struct RichClipboardInUse(Arc<dyn RichClipboard>);

impl Global for RichClipboardInUse {}

/// Lets the editors of `app` give the colors of copied text to `clipboard`.
pub fn use_rich_clipboard(app: &mut App, clipboard: Arc<dyn RichClipboard>) {
    app.set_global(RichClipboardInUse(clipboard));
}

/// Registers both settings.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_rich_copy(app: &mut App) -> Result<(), CommandError> {
    SettingsRegistry::register(app, &COPY_RICH_TEXT)
        .and_then(|()| SettingsRegistry::register(app, &RICH_TEXT_MAXIMUM_LENGTH))
        .map_err(|name| CommandError::DuplicateId { id: CommandId::new(name) })
}

/// Puts the colors `colored` of `copied`, which is on the clipboard, beside it, when the settings ask for that. The work is done in the background.
pub(crate) fn add_colors(copied: &CopiedText, colored: ColoredCopy, app: &App) {
    let Some(clipboard) = app.try_global::<RichClipboardInUse>().map(|used| Arc::clone(&used.0)) else { return };
    let maximum = usize::try_from(SettingsRegistry::get(app, &RICH_TEXT_MAXIMUM_LENGTH).0).unwrap_or(usize::MAX);
    if !SettingsRegistry::get(app, &COPY_RICH_TEXT) || copied.text.chars().nth(maximum).is_some() {
        return;
    }
    let (text, theme) = (copied.text.clone(), ActiveTheme::of(app));
    let executor = app.background_executor().clone();
    let work = async move {
        let html = html_of(&colored, &theme);
        for attempt in 1..=ATTEMPTS {
            match clipboard.add_html(&text, &html) {
                Ok(()) => return,
                Err(error) if attempt == ATTEMPTS => tracing::warn!(%error, "the copied text has no colors"),
                Err(_) => executor.timer(PAUSE).await,
            }
        }
    };
    app.background_executor().spawn(work).detach();
}

/// Returns `colored` as HTML in the font and the colors that `theme` has for the editor.
fn html_of(colored: &ColoredCopy, theme: &Theme) -> String {
    let color = |color: rustide_theme::ThemeColor| format!("#{:06x}", color.to_rgba() >> 8);
    let mut html = format!(
        "<div style=\"white-space:pre;font-family:'{}',monospace;color:{};background-color:{}\">",
        theme.fonts.editor_family,
        color(theme.colors.editor_text),
        color(theme.colors.editor_surface)
    );
    for (index, line) in colored.lines().into_iter().enumerate() {
        if index > 0 {
            html.push_str("<br>");
        }
        for (text, classification) in line {
            let style = classification.and_then(|known| theme.classification_styles.style_for(known.name()));
            match style {
                Some(style) => {
                    html.push_str("<span style=\"color:");
                    html.push_str(&color(style.color));
                    html.push_str("\">");
                    push_escaped(&mut html, &text);
                    html.push_str("</span>");
                }
                None => push_escaped(&mut html, &text),
            }
        }
    }
    html.push_str("</div>");
    html
}

/// Adds `text` to `html` so that it is read as text.
fn push_escaped(html: &mut String, text: &str) {
    for character in text.chars() {
        match character {
            '&' => html.push_str("&amp;"),
            '<' => html.push_str("&lt;"),
            '>' => html.push_str("&gt;"),
            '"' => html.push_str("&quot;"),
            other => html.push(other),
        }
    }
}
