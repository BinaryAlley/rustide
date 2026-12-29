//! The mode `rename` of the harness: typing the new name of a symbol that stands at 10,000 places of a text of 100,000 lines (RENAME-011, RENAME-012).

use std::{
    fmt::Write as _,
    fs,
    sync::Arc,
    time::{Duration, Instant},
};

use anyhow::{Context as _, anyhow, ensure};
use gpui::Keystroke;
use rustide_language::{
    ChangedText, LanguageService, RenameOverloads, RenamePlace, RenamePlaceKind, RenamePlaces, RenamedFile, RenamedSymbol, Utf16Place,
    fixtures::FakeLanguageService,
};
use rustide_text::ByteOffset;
use rustide_user_interface::StateRegistry;
use serde_json::json;
use tempfile::TempDir;

use crate::{EditorShell, percentile_99};

/// How many lines the text has.
const LINES: usize = 100_000;

/// Every how many lines the symbol is used.
const LINES_PER_PLACE: usize = 10;

/// The name that is renamed.
const OLD_NAME: &str = "Basket";

/// How many keys are typed.
const KEYS: usize = 200;

/// What was measured.
#[derive(Debug, Clone, Copy)]
pub(crate) struct RenameFigures {
    /// From the answer with the places to the frame with their marks, in milliseconds. The user waits for nothing meanwhile.
    pub(crate) first_marks: f64,
    /// From a key in the box to the frame with the new name at the places, the 99th percentile in milliseconds.
    pub(crate) typing_p99: f64,
}

/// Opens the box for the name in the first line, and types letters and Backspace into it.
pub(crate) fn measure_rename() -> anyhow::Result<RenameFigures> {
    let folder = TempDir::new().context("creating the folder of the file")?;
    let path = folder.path().join("Baskets.cs");
    let (text, places) = text_with_places()?;
    fs::write(&path, &text).context("writing the file")?;
    let service = Arc::new(FakeLanguageService::default());
    service.offer_rename();
    let for_shell: Arc<dyn LanguageService> = Arc::<FakeLanguageService>::clone(&service);
    let mut shell = EditorShell::new(Some(for_shell), false)?;
    shell.open_file(&path)?;
    shell.settle();
    let first = places.first().map(|place| place.range.start.get()).ok_or_else(|| anyhow!("the text has no place"))?;
    let caret = first.to_string();
    shell.run_command("editor.set-selection", &[("anchor", &caret), ("head", &caret)])?;
    shell.run_command("edit.rename", &[])?;
    shell.window.run_until_parked();

    let version = service.rename_places_calls().first().map(|(snapshot, _)| snapshot.version()).ok_or_else(|| anyhow!("the places are not asked for"))?;
    let start = ByteOffset::new(usize::try_from(first)?);
    let range = start..ByteOffset::new(start.get().saturating_add(OLD_NAME.len()));
    let files = vec![RenamedFile { path, text: ChangedText::Open(version), places }];
    let answered = Instant::now();
    service.answer_rename_places_with(
        0,
        Ok(RenamePlaces::Found(RenamedSymbol { name: OLD_NAME.to_owned(), range, overloads: RenameOverloads::None, type_file: None, files })),
    );
    shell.window.run_until_parked();
    let first_marks = answered.elapsed();

    let samples = (0..KEYS).map(|number| type_key(&mut shell, number)).collect::<anyhow::Result<Vec<Duration>>>()?;
    let state = shell.context.read(|app| StateRegistry::read(app, "editor.rename")).unwrap_or_default();
    let count = state.pointer("/drawnIn/0/placeCount").cloned();
    ensure!(count == Some(json!(LINES / LINES_PER_PLACE)) && state.get("drawnName") == Some(&json!("aaaaaaaa")), "the typed name is not drawn: {state}");
    Ok(RenameFigures { first_marks: percentile_99(&[first_marks])?, typing_p99: percentile_99(&samples)? })
}

/// Returns the text and every place of the name in it.
fn text_with_places() -> anyhow::Result<(String, Vec<RenamePlace>)> {
    let (mut text, mut places) = (String::new(), Vec::new());
    for line in 0..LINES {
        if line % LINES_PER_PLACE == 0 {
            text.push_str("    ");
            let start = u32::try_from(text.len())?;
            let end = start.saturating_add(u32::try_from(OLD_NAME.len())?);
            places.push(RenamePlace { range: Utf16Place::new(start)..Utf16Place::new(end), kind: RenamePlaceKind::Code });
            text.push_str(OLD_NAME);
        }
        writeln!(text, "    total{line} = first{line} + second{line};").context("writing a line")?;
    }
    Ok((text, places))
}

/// Presses the key with the number `number`: eight letters, then as many times Backspace, and so on. Returns how long it took to the painted frame.
fn type_key(shell: &mut EditorShell, number: usize) -> anyhow::Result<Duration> {
    let key = if (number / 8).is_multiple_of(2) { "a" } else { "backspace" };
    let keystroke = Keystroke::parse(key).context("parsing a keystroke")?;
    let started = Instant::now();
    shell.context.dispatch_keystroke(shell.window_handle, keystroke);
    Ok(started.elapsed())
}
