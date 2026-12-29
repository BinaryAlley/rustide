//! The completion list of the last line (IMMEDIATE-034 to IMMEDIATE-036): how the last line is read and changed for the list, which is a [`CompletedInput`].

use std::ops::Range;

use gpui::{App, Context};
use rustide_editor_view::{CompletedInput, InputCompletion, PlaceInDocument};

use crate::{
    immediate_service::{ImmediateService, TYPING},
    input_text::{check_line, input_start},
};

impl CompletedInput for ImmediateService {
    const CARET_ELSEWHERE: &'static str = "The caret has to be in the last line, with nothing selected.";

    fn completion(&self) -> &InputCompletion {
        &self.completion
    }

    fn completion_mut(&mut self) -> &mut InputCompletion {
        &mut self.completion
    }

    fn line_at_caret<'text>(&'text self, _: &'text App) -> Option<(&'text str, usize)> {
        let caret = self.reading().caret(self.sheet());
        (caret.line == self.sheet().last_index() && !self.has_selection()).then(|| (self.sheet().last_line(), caret.offset))
    }

    /// Returns where that begins which is run: behind the question mark and the white space in front of it (IMMEDIATE-003).
    fn input_start(line: &str) -> usize {
        input_start(line)
    }

    fn place_of_input(&self, app: &App) -> Result<PlaceInDocument, String> {
        self.place_of_pause(app)
    }

    fn insert_typed(&mut self, text: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.insert(text, TYPING, context)
    }

    fn replace_word(&mut self, word: Range<usize>, text: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        let line = self.sheet().last_line();
        let (before, after) = (line.get(..word.start).unwrap_or_default(), line.get(word.end..).unwrap_or_default());
        let (replaced, caret) = (format!("{before}{text}{after}"), before.len().saturating_add(text.len()));
        check_line(&replaced)?;
        self.show_last_line(replaced, caret, "Completion", context);
        Ok(())
    }

    fn apply_input(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.run_last_line(context)
    }
}
