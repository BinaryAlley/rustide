//! Unit tests for [`SavePrompt`].

use std::path::PathBuf;

use gpui::{AppContext as _, TestAppContext};
use serde_json::json;

use crate::{
    DocumentError, DocumentWell,
    save_prompt::{SavePrompt, SavePromptAnswer, SavePromptPurpose},
};

#[test]
fn from_name_when_given_each_answer_name_should_return_that_answer() {
    // Arrange
    let answers = [SavePromptAnswer::Save, SavePromptAnswer::DontSave, SavePromptAnswer::Cancel];

    for expected in answers {
        // Act
        let answer = SavePromptAnswer::from_name(expected.name());

        // Assert
        assert_eq!(answer, Ok(expected), "case: {}", expected.name());
    }
}

#[test]
fn from_name_when_name_is_not_an_answer_should_return_unknown_save_answer() {
    // Arrange
    let cases = [("an empty name", ""), ("a name in capitals", "Save"), ("a label instead of a name", "Don't Save"), ("a name with spaces", " save ")];

    for (case, name) in cases {
        // Act
        let answer = SavePromptAnswer::from_name(name);

        // Assert
        assert_eq!(answer, Err(DocumentError::UnknownSaveAnswer { answer: name.to_owned() }), "case: {case}");
    }
}

#[test]
fn to_json_when_a_listed_document_is_not_open_should_list_it_by_its_file_name_with_a_star() {
    // Arrange
    let context = TestAppContext::single();
    let documents = context.update(|app| app.new(|_| DocumentWell::new()));
    let path = PathBuf::from("closed").join("Program.cs");
    let prompt = SavePrompt::new(vec![path.clone()], SavePromptPurpose::Exit);

    // Act
    let state = context.read(|app| prompt.to_json(documents.read(app), app));

    // Assert
    assert_eq!(state, json!({ "items": [{ "path": path.to_string_lossy(), "label": "Program.cs*" }], "defaultAnswer": "save" }));
}

#[test]
fn to_json_when_no_document_is_listed_should_show_an_empty_list() {
    // Arrange
    let context = TestAppContext::single();
    let documents = context.update(|app| app.new(|_| DocumentWell::new()));
    let prompt = SavePrompt::new(Vec::new(), SavePromptPurpose::CloseDocuments);

    // Act
    let state = context.read(|app| prompt.to_json(documents.read(app), app));

    // Assert
    assert_eq!(state.get("items"), Some(&json!([])));
    assert_eq!(prompt.purpose(), SavePromptPurpose::CloseDocuments);
}
