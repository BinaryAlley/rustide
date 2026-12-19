//! Checking a regular expression that a person wrote, before anything is searched with it (FINDFILES-015, FINDFILES-017).

use regex_syntax::{
    ast::{self, AssertionKind, Ast, ClassSetBinaryOp, ClassSetItem, Span, Visitor, parse::ParserBuilder},
    hir::{self, Class, Hir, HirKind, translate::TranslatorBuilder},
};

/// How deep groups, classes and repetitions can be nested.
pub(crate) const MAXIMUM_NESTING: u32 = 100;

/// The most that [`size`] can be. The engine needs up to about 20 bytes for each, so an expression that is not refused here can be made ready for searching.
const MAXIMUM_SIZE: u64 = 1_000_000;

/// The size of a class of characters beside that of its ranges.
const SIZE_OF_A_CLASS: u64 = 20;

/// The most characters of an expression that a message repeats.
const MAXIMUM_QUOTED_LENGTH: usize = 30;

/// Checks the expression `text`. It does not make the expression ready for searching, which can take long, so the user interface can wait for it.
///
/// # Errors
///
/// Returns what is wrong, in one line: the expression is not valid, it needs something that people know from .NET and that the engine does not have or takes
/// for something else, or it is too large.
pub(crate) fn check_expression(text: &str, should_match_case: bool) -> Result<(), String> {
    let syntax_tree = ParserBuilder::new().nest_limit(MAXIMUM_NESTING).build().parse(text).map_err(|error| syntax_message(&error))?;
    ast::visit(&syntax_tree, MeaningCheck { text })?;
    let expression = TranslatorBuilder::new()
        .case_insensitive(!should_match_case)
        .multi_line(true)
        .crlf(true)
        .build()
        .translate(text, &syntax_tree)
        .map_err(|error| translation_message(&error))?;
    if size(&expression) > MAXIMUM_SIZE {
        return Err("This regular expression is too large: its repetitions ask for too much.".to_owned());
    }
    Ok(())
}

/// Looks for what the engine takes for something else than .NET does. Searching with it would find the wrong text without a word.
struct MeaningCheck<'text> {
    /// The expression.
    text: &'text str,
}

impl MeaningCheck<'_> {
    /// Checks the class of characters at `span`. Names such as `IsGreek` stand for a block of Unicode in .NET, but for a script in the engine, which has other
    /// characters.
    fn check_unicode_class(&self, span: Span) -> Result<(), String> {
        if names_a_block(self.text, span) { Err(not_supported(self.text, span)) } else { Ok(()) }
    }
}

impl Visitor for MeaningCheck<'_> {
    type Err = String;
    type Output = ();

    fn finish(self) -> Result<(), String> {
        Ok(())
    }

    fn visit_pre(&mut self, part: &Ast) -> Result<(), String> {
        if let Ast::ClassUnicode(class) = part {
            return self.check_unicode_class(class.span);
        }
        let Ast::Assertion(assertion) = part else { return Ok(()) };
        match assertion.kind {
            AssertionKind::StartLine
            | AssertionKind::EndLine
            | AssertionKind::StartText
            | AssertionKind::EndText
            | AssertionKind::WordBoundary
            | AssertionKind::NotWordBoundary => Ok(()),
            AssertionKind::WordBoundaryStart
            | AssertionKind::WordBoundaryEnd
            | AssertionKind::WordBoundaryStartAngle
            | AssertionKind::WordBoundaryEndAngle
            | AssertionKind::WordBoundaryStartHalf
            | AssertionKind::WordBoundaryEndHalf => Err(not_supported(self.text, assertion.span)),
        }
    }

    fn visit_class_set_item_pre(&mut self, item: &ClassSetItem) -> Result<(), String> {
        match item {
            ClassSetItem::Empty(_) | ClassSetItem::Literal(_) | ClassSetItem::Range(_) | ClassSetItem::Perl(_) | ClassSetItem::Union(_) => Ok(()),
            ClassSetItem::Unicode(class) => self.check_unicode_class(class.span),
            // A class in a class, also the one that .NET takes away from it, and the classes with names of other engines.
            ClassSetItem::Ascii(_) | ClassSetItem::Bracketed(_) => Err(not_supported(self.text, *item.span())),
        }
    }

    fn visit_class_set_binary_op_pre(&mut self, operation: &ClassSetBinaryOp) -> Result<(), String> {
        Err(not_supported(self.text, operation.span))
    }
}

/// Returns the message for `error`, which the parser found.
fn syntax_message(error: &ast::Error) -> String {
    let (text, span) = (error.pattern(), *error.span());
    if let ast::ErrorKind::NestLimitExceeded(_) = error.kind() {
        return "This regular expression is nested too deeply.".to_owned();
    }
    if needs_what_the_engine_lacks(error.kind(), text, span) {
        // What stands before the place that the parser names belongs to it, such as the `(?` before the `>` of an atomic group.
        let before = text.get(..span.start.offset).unwrap_or_default();
        let opening = if before.ends_with("(?") { 2 } else { 0 };
        let mut whole = span;
        whole.start.offset = span.start.offset.saturating_sub(opening);
        return not_supported(text, whole);
    }
    format!("This regular expression is not valid: {} at \"{}\".", error.kind(), quoted(text, span))
}

/// Returns whether `kind`, the mistake at `span` of `text`, is none in .NET.
fn needs_what_the_engine_lacks(kind: &ast::ErrorKind, text: &str, span: Span) -> bool {
    let at_the_place = text.get(span.start.offset..).unwrap_or_default();
    let escaped = at_the_place.strip_prefix('\\').unwrap_or(at_the_place);
    // .NET takes a brace that begins no repetition for a character.
    let is_always_fine = matches!(
        kind,
        ast::ErrorKind::UnsupportedBackreference
            | ast::ErrorKind::UnsupportedLookAround
            | ast::ErrorKind::GroupNameDuplicate { .. }
            | ast::ErrorKind::RepetitionCountUnclosed
            | ast::ErrorKind::RepetitionCountDecimalEmpty
    );
    let begins_no_repetition = |rest: &str| !rest.starts_with(|character: char| character.is_ascii_digit());
    is_always_fine
        || (*kind == ast::ErrorKind::RepetitionMissing && at_the_place.strip_prefix('{').is_some_and(begins_no_repetition))
        || (*kind == ast::ErrorKind::EscapeUnrecognized && escaped.starts_with(['G', 'Z', 'k', 'e', 'c']))
        || (*kind == ast::ErrorKind::ClassEscapeInvalid && escaped.starts_with('b'))
        || (*kind == ast::ErrorKind::FlagUnrecognized && at_the_place.starts_with(['>', '(', '\'', '#', 'n']))
        || (*kind == ast::ErrorKind::GroupNameInvalid && at_the_place.starts_with(|character: char| character == '-' || character.is_numeric()))
}

/// Returns the message for `error`, which making sense of the expression found.
fn translation_message(error: &hir::Error) -> String {
    let (text, span) = (error.pattern(), *error.span());
    // Most blocks have names that the engine does not know at all.
    if names_a_block(text, span) {
        return not_supported(text, span);
    }
    format!("This regular expression is not valid: {} at \"{}\".", error.kind(), quoted(text, span))
}

/// Returns whether the class at `span` of `text` is one of .NET's for the blocks of Unicode, such as `\p{IsGreek}`.
fn names_a_block(text: &str, span: Span) -> bool {
    let part = text.get(span.start.offset..).unwrap_or_default();
    part.starts_with(r"\p{Is") || part.starts_with(r"\P{Is")
}

/// Returns the message that says that the part `span` of `text` is not supported.
fn not_supported(text: &str, span: Span) -> String {
    format!("\"{}\" is not supported in regular expressions here.", quoted(text, span))
}

/// Returns the part `span` of `text` as a message repeats it: in one line, and cut when it is long.
fn quoted(text: &str, span: Span) -> String {
    let part = text.get(span.start.offset..span.end.offset).filter(|part| !part.is_empty());
    let shown = part.or_else(|| text.get(span.start.offset..)).filter(|part| !part.is_empty()).unwrap_or(text);
    shown.chars().take(MAXIMUM_QUOTED_LENGTH).map(|character| if character.is_control() { ' ' } else { character }).collect()
}

/// Returns about how large `expression` is once it is ready for searching. It goes over the expression and not over its repetitions, and cannot go deeper than
/// [`MAXIMUM_NESTING`] allowed the parser.
fn size(expression: &Hir) -> u64 {
    let of_all = |parts: &[Hir]| parts.iter().map(size).fold(1, u64::saturating_add);
    match expression.kind() {
        HirKind::Empty | HirKind::Look(_) => 1,
        HirKind::Literal(literal) => to_size(literal.0.len()),
        HirKind::Class(Class::Unicode(class)) => to_size(class.ranges().len()).saturating_add(SIZE_OF_A_CLASS),
        HirKind::Class(Class::Bytes(class)) => to_size(class.ranges().len()).saturating_add(SIZE_OF_A_CLASS),
        HirKind::Repetition(repetition) => {
            let copy_count = u64::from(repetition.max.unwrap_or_default().max(repetition.min).max(1));
            size(&repetition.sub).saturating_mul(copy_count).saturating_add(1)
        }
        HirKind::Capture(capture) => size(&capture.sub).saturating_add(1),
        HirKind::Concat(parts) | HirKind::Alternation(parts) => of_all(parts),
    }
}

/// Returns `count` as a size.
fn to_size(count: usize) -> u64 {
    u64::try_from(count).unwrap_or(u64::MAX)
}
