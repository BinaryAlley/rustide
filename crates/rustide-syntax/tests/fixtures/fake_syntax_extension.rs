//! The [`FakeSyntaxExtension`] type.

use parking_lot::Mutex;
use rustide_text::{ByteOffset, TextSnapshot};

use crate::{Classification, ClassifiedSpan, Preprocessed, SyntaxExtension};

/// A [`SyntaxExtension`] whose answers the test chooses, and which records every span it was asked to refine and every
/// skipped word it was asked to classify.
///
/// By default it adds nothing: `preprocess` leaves the whole text to the grammar, `refine` keeps each span as it is,
/// and `classify_skipped_word` leaves every word unclassified.
#[derive(Debug, Default)]
pub struct FakeSyntaxExtension {
    /// What the extension answers with and what it was given.
    state: Mutex<FakeSyntaxExtensionState>,
}

impl FakeSyntaxExtension {
    /// Makes `preprocess` hide from the grammar every line that starts with `marker`: it classifies each such line,
    /// without its line break, as `classification`, leaves the rest of the text to the grammar, and gives the hidden
    /// lines' text, in order, as the shape. A text with no such line is left to the grammar whole, with an empty
    /// `parsed` list. Texts in which every byte is hidden are not supported, because an empty `parsed` list means the
    /// whole text.
    pub fn hide_lines_starting_with(&self, marker: &str, classification: Classification) {
        self.state.lock().preprocessing = FakePreprocessing::HideLinesStartingWith { marker: marker.to_owned(), classification };
    }

    /// Makes `preprocess` answer `preprocessed` for every text.
    pub fn preprocess_as(&self, preprocessed: Preprocessed) {
        self.state.lock().preprocessing = FakePreprocessing::Fixed(preprocessed);
    }

    /// Makes `refine` classify every occurrence of `word` inside a span as `classification`, and the rest of the span
    /// as the span was. The words chosen should not overlap one another in the texts a test uses.
    pub fn refine_word(&self, word: &str, classification: Classification) {
        self.state.lock().refined_words.push((word.to_owned(), classification));
    }

    /// Makes `refine` add nothing for a span classified as `classification`, so that the span is dropped.
    pub fn drop_spans_classified_as(&self, classification: Classification) {
        self.state.lock().dropped_classifications.push(classification);
    }

    /// Makes `classify_skipped_word` classify `word` as `classification`.
    pub fn classify_skipped_word_as(&self, word: &str, classification: Classification) {
        self.state.lock().skipped_word_classifications.push((word.to_owned(), classification));
    }

    /// Returns every span `refine` was given, with the text it was given for it, oldest first.
    pub fn refined_spans(&self) -> Vec<(ClassifiedSpan, String)> {
        self.state.lock().refined_spans.clone()
    }

    /// Returns every word `classify_skipped_word` was given, oldest first.
    pub fn skipped_words(&self) -> Vec<String> {
        self.state.lock().skipped_words.clone()
    }
}

impl SyntaxExtension for FakeSyntaxExtension {
    fn preprocess(&self, snapshot: &TextSnapshot) -> Preprocessed {
        let preprocessing = self.state.lock().preprocessing.clone();
        match preprocessing {
            FakePreprocessing::WholeText => Preprocessed::default(),
            FakePreprocessing::HideLinesStartingWith { marker, classification } => hide_lines_starting_with(&snapshot.to_text(), &marker, classification),
            FakePreprocessing::Fixed(preprocessed) => preprocessed,
        }
    }

    fn refine(&self, span: &ClassifiedSpan, text: &str, refined: &mut Vec<ClassifiedSpan>) {
        let mut state = self.state.lock();
        state.refined_spans.push((span.clone(), text.to_owned()));
        if state.dropped_classifications.contains(&span.classification) {
            return;
        }
        let mut occurrences: Vec<(usize, usize, Classification)> = state
            .refined_words
            .iter()
            .filter(|(word, _)| !word.is_empty())
            .flat_map(|(word, classification)| text.match_indices(word.as_str()).map(|(start, found)| (start, start + found.len(), *classification)))
            .collect();
        occurrences.sort_by_key(|(start, _, _)| *start);
        let span_start = span.range.start.get();
        let mut piece_start = 0;
        for (start, end, classification) in occurrences {
            if start > piece_start {
                refined.push(ClassifiedSpan {
                    range: ByteOffset::new(span_start + piece_start)..ByteOffset::new(span_start + start),
                    classification: span.classification,
                });
            }
            refined.push(ClassifiedSpan { range: ByteOffset::new(span_start + start)..ByteOffset::new(span_start + end), classification });
            piece_start = end;
        }
        if piece_start < text.len() {
            refined.push(ClassifiedSpan {
                range: ByteOffset::new(span_start + piece_start)..ByteOffset::new(span_start + text.len()),
                classification: span.classification,
            });
        }
    }

    fn classify_skipped_word(&self, word: &str) -> Option<Classification> {
        let mut state = self.state.lock();
        state.skipped_words.push(word.to_owned());
        state.skipped_word_classifications.iter().find(|(skipped_word, _)| skipped_word == word).map(|(_, classification)| *classification)
    }
}

/// What a [`FakeSyntaxExtension`] answers with and what it was given.
#[derive(Debug, Default)]
struct FakeSyntaxExtensionState {
    /// How `preprocess` splits a text.
    preprocessing: FakePreprocessing,
    /// The words `refine` classifies inside a span, with the classification of each.
    refined_words: Vec<(String, Classification)>,
    /// The classifications whose spans `refine` drops.
    dropped_classifications: Vec<Classification>,
    /// The words `classify_skipped_word` classifies, with the classification of each.
    skipped_word_classifications: Vec<(String, Classification)>,
    /// Every span `refine` was given, with its text, oldest first.
    refined_spans: Vec<(ClassifiedSpan, String)>,
    /// Every word `classify_skipped_word` was given, oldest first.
    skipped_words: Vec<String>,
}

/// How a [`FakeSyntaxExtension`]'s `preprocess` splits a text.
#[derive(Debug, Clone, Default)]
enum FakePreprocessing {
    /// The grammar parses the whole text, and the extension classifies nothing itself.
    #[default]
    WholeText,
    /// The lines that start with `marker` are hidden from the grammar and classified as `classification`.
    HideLinesStartingWith {
        /// What a hidden line starts with.
        marker: String,
        /// The classification of a hidden line.
        classification: Classification,
    },
    /// The same answer for every text.
    Fixed(Preprocessed),
}

/// Returns how `text` splits when every line that starts with `marker` is hidden from the grammar and classified as
/// `classification`, without its line break.
fn hide_lines_starting_with(text: &str, marker: &str, classification: Classification) -> Preprocessed {
    let mut preprocessed = Preprocessed::default();
    let mut parsed_start = 0;
    let mut line_start = 0;
    for line in text.split_inclusive('\n') {
        let content = line.strip_suffix('\n').unwrap_or(line);
        if content.starts_with(marker) {
            let hidden_end = line_start + content.len();
            if line_start > parsed_start {
                preprocessed.parsed.push(ByteOffset::new(parsed_start)..ByteOffset::new(line_start));
            }
            preprocessed.spans.push(ClassifiedSpan { range: ByteOffset::new(line_start)..ByteOffset::new(hidden_end), classification });
            preprocessed.shape.push(content.to_owned());
            parsed_start = hidden_end;
        }
        line_start += line.len();
    }
    if !preprocessed.spans.is_empty() && text.len() > parsed_start {
        preprocessed.parsed.push(ByteOffset::new(parsed_start)..ByteOffset::new(text.len()));
    }
    preprocessed
}
