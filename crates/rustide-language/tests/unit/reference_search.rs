//! Unit tests for [`ReferenceSearch`].

use std::task::{Context, Poll, Waker};

use crate::{EndedReferenceSearch, LanguageServiceError, ReferenceSearch, ReferenceSearchStep};

#[test]
fn next_when_the_search_was_over_before_it_began_should_tell_the_end_once() {
    // Arrange
    let failure = LanguageServiceError::Failed { message: "no search today".to_owned() };
    let cases = [
        ("without a symbol", EndedReferenceSearch::without_symbol(), Ok(ReferenceSearchStep::Finished { symbol: String::new(), has_more: false })),
        ("failed", EndedReferenceSearch::failed(failure.clone()), Err(failure)),
    ];

    for (case, mut search, expected) in cases {
        // Act
        let told = [(); 2].map(|()| search.next().as_mut().poll(&mut Context::from_waker(Waker::noop())));

        // Assert
        assert_eq!(told, [Poll::Ready(expected), Poll::Ready(Err(LanguageServiceError::Outdated))], "case: {case}");
    }
}
