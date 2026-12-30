//! Integration tests for documents that the real editor saves before something else goes on, for an agent (specs/solution-explorer/file-operations.md,
//! FILEOP-218).

use std::{cell::RefCell, fs, rc::Rc};

use rustide_commands::{AgentConnectionId, CommandOrigin};
use rustide_user_interface::{
    AgentConnections, AgentFolders, AgentPermissions, CommandDispatcher, FolderPlace, OPEN_SOLUTIONS, SavePurpose,
    fixtures::{switch_agent_permissions_off, switch_agent_permissions_on, switch_mcp},
    main_document_well, save_documents,
};

use crate::editor_fixture::EditorFixture;

/// The connection of the agent.
const CONNECTION: AgentConnectionId = AgentConnectionId::new(1);

/// Covers FILEOP-218: when an agent may not have any more what goes on after the saving, or is gone, while the file is not written yet, it is not written,
/// however long the writing waits for its turn, and the edits stay.
#[test]
fn save_documents_when_an_agent_loses_what_follows_before_the_writing_should_write_nothing() {
    for is_connection_lost in [false, true] {
        let mut stopped_count = 0;
        for step_count in 0..300 {
            // Arrange
            let fixture = EditorFixture::new().expect("the shell can be set up");
            let path = fixture.open("own.txt", "one").expect("the file can be opened");
            fixture.run("editor.insert-text", &[("text", "x")]);
            let ended = Rc::new(RefCell::new(None));
            let sink = Rc::clone(&ended);
            fixture.context.update(|app| {
                AgentFolders::give(app, CONNECTION, path.parent().map(|folder| FolderPlace::new(folder).follow()).into_iter().collect());
                switch_mcp(app, true);
                switch_agent_permissions_on(app, &[OPEN_SOLUTIONS.name]);
                let purpose = SavePurpose::before(|check_app| AgentPermissions::check_going_on(check_app, &[&OPEN_SOLUTIONS]));
                let documents = main_document_well(app).map_or_default(|well| well.read(app).documents().into_iter().cloned().collect());
                let saving = CommandDispatcher::run_for(app, CommandOrigin::Agent(Some(CONNECTION)), |agent_app| save_documents(documents, purpose, agent_app));
                app.spawn(async move |_| *sink.borrow_mut() = Some(saving.await)).detach();
            });
            (0..step_count).all(|_| fixture.context.executor().tick());
            if fs::read_to_string(&path).ok().as_deref() != Some("one") {
                break;
            }

            // Act
            fixture.context.update(|app| {
                if is_connection_lost { AgentConnections::end(app, CONNECTION) } else { switch_agent_permissions_off(app, &[OPEN_SOLUTIONS.name]) }
            });
            fixture.settle();

            // Assert
            let case = format!("the connection is lost: {is_connection_lost}, after {step_count} steps");
            let is_dirty =
                fixture.context.read(|app| main_document_well(app).is_some_and(|well| well.read(app).documents().iter().any(|entry| entry.is_dirty(app))));
            assert_eq!(fs::read_to_string(&path).ok().as_deref(), Some("one"), "{case}");
            assert!(is_dirty && matches!(&*ended.borrow(), Some(Err(_))), "{case}: {:?}", ended.borrow());
            stopped_count += 1;
        }
        assert!(stopped_count > 0, "it was never stopped");
    }
}
