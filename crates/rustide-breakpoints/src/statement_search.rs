//! Finding the statement for a breakpoint in the background (BREAKPOINT-003, BREAKPOINT-016).

use std::{
    ops::Range,
    path::{Path, PathBuf},
};

use gpui::{App, Entity};
use rustide_editor::StructureProvider;
use rustide_editor_view::StructureProviders;
use rustide_platform::{plain_path, plain_path_on_disk};
use rustide_text::{Bias, ByteOffset, LineIndex, TextSnapshot, TextVersion};
use rustide_user_interface::{CommandDispatcher, DocumentWell, StatusMessage, TextSurfaceHandle};
use rustide_workspace::{SourcePosition, TextFile};

use crate::{breakpoint_places::place_on_line, breakpoint_target::BreakpointTarget};

/// A statement at which a breakpoint can stand.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FoundStatement {
    /// The file, written plainly.
    pub(crate) path: PathBuf,
    /// The statement.
    pub(crate) statement: Range<SourcePosition>,
}

/// A statement in the text in which it was found.
#[derive(Debug)]
struct FoundPlace {
    /// The file, written plainly.
    path: PathBuf,
    /// The text.
    text: TextSnapshot,
    /// The statement.
    place: Range<ByteOffset>,
}

/// Finds the statement for a breakpoint at `target` in the background, in the text that the editor shows or else in the file, and gives it to `then` on behalf
/// of whoever is behind this now. When there is none, the status bar says why (BREAKPOINT-053).
///
/// # Errors
///
/// Returns at once that nothing knows where the statements of such a file are, or that the text in the editor has no such line.
pub(crate) fn find_statement(
    target: BreakpointTarget,
    documents: &Entity<DocumentWell>,
    app: &mut App,
    then: impl FnOnce(FoundStatement, &mut App) + 'static,
) -> Result<(), String> {
    let provider = StructureProviders::now(app).of(&target.path).filter(|provider| provider.knows_pause_places()).cloned();
    let provider = provider.ok_or("Rustide does not know where the statements of such a file are, so it can have no breakpoints.")?;
    let entry = documents.read(app).find(&target.path).filter(|entry| !entry.is_loading(app));
    let surface = entry.and_then(|entry| entry.text_surface(app).ok().flatten());
    let shown = surface.as_ref().and_then(|surface| surface.text_snapshot(app));
    if let Some(text) = &shown {
        line_in(text, target.line)?;
    }
    let finding = app.background_executor().spawn(async move { find_in_background(&target, shown, &*provider) });
    let origin = CommandDispatcher::origin(app);
    app.spawn(async move |task_app| {
        let found = finding.await;
        task_app.update(|update_app| {
            let outcome = found.and_then(|found| {
                let statement = positions_now(&found, surface.as_ref(), update_app)?;
                CommandDispatcher::run_for(update_app, origin, |origin_app| then(FoundStatement { path: found.path, statement }, origin_app));
                Ok(())
            });
            if let Err(message) = outcome {
                StatusMessage::set(update_app, message);
            }
        });
    })
    .detach();
    Ok(())
}

/// Returns `line`, counted from one, as a line of `text`.
///
/// # Errors
///
/// Returns that the text has no such line.
fn line_in(text: &TextSnapshot, line: u32) -> Result<LineIndex, String> {
    let index = LineIndex::new(usize::try_from(line).unwrap_or(usize::MAX).saturating_sub(1));
    if index.get() < text.line_count() { Ok(index) } else { Err(format!("The file has no line {line}.")) }
}

/// Finds the statement for `target` in `shown`, the text that an editor shows, or else in the file. This reads the disk and the whole text.
///
/// # Errors
///
/// Returns why there is no statement, as a sentence for the user that does not name the file.
fn find_in_background(target: &BreakpointTarget, shown: Option<TextSnapshot>, provider: &dyn StructureProvider) -> Result<FoundPlace, String> {
    let path = plain_path(&target.path).or_else(|| plain_path_on_disk(&target.path));
    let path = path.ok_or("The path of the file leads nowhere.")?;
    target.access.check_on_disk(&path)?;
    let text = if let Some(text) = shown {
        text
    } else {
        let file = TextFile::read(&path).map_err(|_| match path.try_exists() {
            Ok(false) => "The file for the breakpoint does not exist.",
            Ok(true) | Err(_) => "The file for the breakpoint cannot be read as a text.",
        })?;
        TextSnapshot::new(&file.text, TextVersion::default())
    };
    let line = line_in(&text, target.line)?;
    let caret = target.caret.and_then(|place| place.offset_in(&text));
    let places = provider.pause_places(&text).unwrap_or_default();
    let place = place_on_line(&places, &text, line, caret);
    let place = place.ok_or_else(|| format!("The file has no statement at line {} or below it at which a program can pause.", target.line))?;
    Ok(FoundPlace { path, text, place })
}

/// Returns where `found` is now: in the file, or in what `surface` shows after the edits since (AGENTS.md rule 25).
///
/// # Errors
///
/// Returns that the statement is gone, or its document.
fn positions_now(found: &FoundPlace, surface: Option<&TextSurfaceHandle>, app: &App) -> Result<Range<SourcePosition>, String> {
    let FoundPlace { text, place, .. } = found;
    let Some(surface) = surface else { return Ok(SourcePosition::of(place.start, text)..SourcePosition::of(place.end, text)) };
    let now = |offset, bias| surface.map_offset(offset, text.version(), bias, app);
    let mapped = now(place.start, Bias::Right).zip(now(place.end, Bias::Left)).filter(|(start, end)| start < end);
    let current = mapped.zip(surface.text_snapshot(app));
    let ((start, end), text_now) = current.ok_or("The statement went away before it got its breakpoint.")?;
    Ok(SourcePosition::of(start, &text_now)..SourcePosition::of(end, &text_now))
}

/// Finds the member of the file at `path` that holds `place` in the background, and gives its full name to `then`, such as `Shop.Cart.Add(int count)`. Nothing
/// happens when no editor shows the file or no type holds the place.
pub(crate) fn find_member(path: &Path, place: SourcePosition, documents: &Entity<DocumentWell>, app: &mut App, then: impl FnOnce(String, &mut App) + 'static) {
    let entry = documents.read(app).find(path);
    let surface = entry.and_then(|entry| entry.text_surface(app).ok().flatten());
    let Some((provider, text)) = surface.and_then(|shown| shown.structure_provider(app).zip(shown.text_snapshot(app))) else { return };
    let finding = app.background_executor().spawn(async move {
        let offset = place.offset_in(&text)?;
        let outline = provider.navigation_outline(&text)?;
        let holder = outline.type_at(offset)?;
        Some(holder.member_at(offset).map_or_else(|| holder.full_name.clone(), |member| format!("{}.{}", holder.full_name, member.signature)))
    });
    app.spawn(async move |task_app| {
        if let Some(member) = finding.await {
            task_app.update(|update_app| then(member, update_app));
        }
    })
    .detach();
}
