//! The [`CSharpSyntaxExtension`] type.

use std::ops::Range;

use rustide_syntax::{Classification, ClassifiedSpan, Preprocessed, SyntaxExtension};
use rustide_text::{ByteOffset, TextSnapshot};

use crate::{csharp_keywords::keyword_classification, documentation_markup::markup_parts, links::link_ranges, preprocessor::preprocess};

/// What C# coloring needs beyond the grammar and the highlight query: conditional compilation, the markup of
/// documentation comments, and links in comments and strings.
#[derive(Debug, Default)]
pub(crate) struct CSharpSyntaxExtension;

impl SyntaxExtension for CSharpSyntaxExtension {
    fn preprocess(&self, snapshot: &TextSnapshot) -> Preprocessed {
        preprocess(snapshot)
    }

    fn classify_skipped_word(&self, word: &str) -> Option<Classification> {
        keyword_classification(word)
    }

    fn refine(&self, span: &ClassifiedSpan, text: &str, refined: &mut Vec<ClassifiedSpan>) {
        let classification = span.classification;
        let mut inner: Vec<(Range<usize>, Option<Classification>)> = match classification {
            Classification::COMMENT_DOCUMENTATION => markup_parts(text),
            Classification::COMMENT | Classification::STRING | Classification::STRING_VERBATIM => Vec::new(),
            _ => {
                refined.push(span.clone());
                return;
            }
        };
        for link in link_ranges(text) {
            inner = inner
                .into_iter()
                .flat_map(|(range, kind)| [(range.start..range.end.min(link.start), kind), (range.start.max(link.end)..range.end, kind)])
                .collect();
            inner.retain(|(range, _)| range.start < range.end);
            inner.push((link, Some(Classification::LINK)));
        }
        inner.sort_by_key(|(range, _)| range.start);
        let start = span.range.start.get();
        let piece = |range: Range<usize>, piece_classification| ClassifiedSpan {
            range: ByteOffset::new(start.saturating_add(range.start))..ByteOffset::new(start.saturating_add(range.end)),
            classification: piece_classification,
        };
        let mut position = 0_usize;
        for (range, inner_classification) in inner {
            let range = range.start.max(position)..range.end;
            if range.start >= range.end {
                continue;
            }
            if position < range.start {
                refined.push(piece(position..range.start, classification));
            }
            // Text that is plain has no span.
            refined.extend(inner_classification.map(|kind| piece(range.clone(), kind)));
            position = range.end;
        }
        if position < text.len() {
            refined.push(piece(position..text.len(), classification));
        }
    }
}
