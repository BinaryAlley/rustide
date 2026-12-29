//! Integration tests for the links in the list of a question (QUESTION-071).

use std::{io, sync::Arc};

use async_channel::Sender;
use gpui::TestAppContext;
use rustide_commands::{CommandArguments, CommandOrigin, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, OPEN_QUESTION_LINK, Question, QuestionItem, WebPageOpener, WebPages, fixtures::expect_other_threads};

use crate::asked_questions::{AskedQuestions, SAVE, is_question_open, question_of, question_state};

/// The page of the tests.
const PAGE: &str = "https://example.com/license";

/// A browser that tells the test what it is to open.
#[derive(Debug)]
struct RecordedPages(Sender<String>);

impl WebPageOpener for RecordedPages {
    fn open(&self, address: &str) -> io::Result<()> {
        self.0.try_send(address.to_owned()).map_err(io::Error::other)
    }
}

/// Covers QUESTION-071: the page opens and the question stays; an item without a link, and one that is not there, open nothing.
#[test]
fn open_question_link_when_the_item_has_a_link_should_open_the_page() {
    // Arrange
    let context = TestAppContext::single();
    expect_other_threads(&context);
    let asked = AskedQuestions::register(&context).expect("nothing is registered yet");
    let (sender, opened) = async_channel::unbounded();
    context.update(|app| WebPages::use_opener(app, Arc::new(RecordedPages(sender))));
    let items = vec![QuestionItem::new("plain"), QuestionItem::new("linked").with_detail("MIT").with_link(PAGE)];
    let id = context.update(|app| asked.ask("it", Question { items, ..question_of(&SAVE) }, app)).expect("no question is open");
    let open = |item: &str| {
        let arguments = CommandArguments::default().with("question", id.to_string()).with("item", item);
        context.update(|app| CommandDispatcher::run(OPEN_QUESTION_LINK, &arguments, app))
    };

    // Act
    let refused = ["0", "2", "first"].map(open);
    let outcome = open("1");

    // Assert
    assert!(refused.iter().all(|other| matches!(other, CommandOutcome::Failed { .. })), "{refused:?}");
    assert_eq!(outcome, CommandOutcome::Completed);
    context.run_until_parked();
    assert_eq!(opened.recv_blocking(), Ok(PAGE.to_owned()));
    assert!(is_question_open(&context), "the question has closed");
}

/// Covers QUESTION-071: the state has the address, and what is no page makes no link.
#[test]
fn with_link_when_the_address_is_no_web_page_should_make_no_link() {
    // Arrange
    let context = TestAppContext::single();
    let asked = AskedQuestions::register(&context).expect("nothing is registered yet");
    let items = vec![QuestionItem::new("page").with_link(PAGE), QuestionItem::new("file").with_detail("MIT").with_link("file:///C:/program.exe")];

    // Act
    context.update(|app| asked.ask("it", Question { items, ..question_of(&SAVE) }, app)).expect("no question is open");

    // Assert
    let state = question_state(&context);
    assert_eq!((&state["items"][0]["link"], &state["items"][0]["detail"]), (&PAGE.into(), &PAGE.into()));
    assert!(state["items"][1].get("link").is_none(), "{state}");
}

/// Covers QUESTION-071: an agent needs Run Programs.
#[test]
fn open_question_link_when_an_agent_lacks_the_permission_should_be_refused() {
    // Arrange
    let context = TestAppContext::single();
    let asked = AskedQuestions::register(&context).expect("nothing is registered yet");
    let question = Question { items: vec![QuestionItem::new("page").with_link(PAGE)], ..question_of(&SAVE) };
    let id = context.update(|app| asked.ask("it", question, app)).expect("no question is open");
    let arguments = CommandArguments::default().with("question", id.to_string()).with("item", "0");

    // Act
    let outcome = context.update(|app| {
        CommandDispatcher::run_for(app, CommandOrigin::Agent(None), |origin_app| CommandDispatcher::run(OPEN_QUESTION_LINK, &arguments, origin_app))
    });

    // Assert
    assert!(!matches!(outcome, CommandOutcome::Completed), "{outcome:?}");
}
