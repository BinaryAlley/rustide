//! The behavior test of AGENTS.md rule 62 for the zoom of the panes of a split editor (SPLIT-022 to SPLIT-025): an agent zooms each pane on its own
//! and reads the level of each, through MCP alone, against a real workbench.

use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::find_in_files_over_mcp::SharedWorkbench;

/// The tool that reads the open documents.
const DOCUMENTS: &str = "state_shell_documents";

/// The tool that sets the zoom to a level in percent.
const SET_ZOOM: &str = "command_editor_set-zoom";

/// The tool that gives the other pane the focus.
const NEXT_PANE: &str = "command_window_next-split-pane";

/// Returns the state of the first open document, as the agent reads it; `Null` when no document is open.
fn document(shared: &SharedWorkbench) -> Value {
    shared.agent_call(DOCUMENTS, json!({})).0.pointer("/documents/0/state").cloned().unwrap_or_default()
}

/// Returns the zoom of the upper pane, of the lower pane and of the document as the agent reads them now, in percent; `None` for what the state does not
/// have.
fn zooms(shared: &SharedWorkbench) -> (Option<u64>, Option<u64>, Option<u64>) {
    let state = document(shared);
    let of_pane = |pane: usize| state.pointer(&format!("/split/panes/{pane}/zoomPercent")).and_then(Value::as_u64);
    (of_pane(0), of_pane(1), state.get("zoomPercent").and_then(Value::as_u64))
}

/// Returns a solution on the disk, which is there for as long as it is kept, and a workbench in which an agent, which has no permission, has opened its
/// file `Cart.cs`.
///
/// # Errors
///
/// Returns why the workbench could not be made or the file did not open.
fn workbench_with_open_file() -> Result<(SolutionOnDisk, SharedWorkbench), String> {
    let mut files = SolutionOnDisk::new();
    let path = files.write("Shop/App/Cart.cs", "class Cart\n{\n    int Total;\n}\n");
    files.add_project("App", &["Shop/App/Cart.cs"]);
    let shared = SharedWorkbench::new(&files, Vec::new())?;
    let (answer, open_failed) = shared.agent_call("command_file_open-file", json!({ "path": path.display().to_string() }));
    if open_failed {
        return Err(format!("the file did not open: {answer}"));
    }
    Ok((files, shared))
}

/// Covers SPLIT-022, SPLIT-023 and SPLIT-025: an agent that needs no permission splits a zoomed editor, finds the new pane at the level of the editor,
/// zooms each pane on its own by giving it the focus first, and reads the level of each pane and that of the pane with the focus as the document's.
#[test]
fn serve_mcp_when_an_agent_zooms_the_panes_of_a_split_editor_should_zoom_the_pane_with_the_focus_alone() {
    // Arrange
    let (_files, shared) = workbench_with_open_file().expect("the workbench can be made");
    let (_, zoom_failed) = shared.agent_call(SET_ZOOM, json!({ "percent": "150" }));
    let in_one_pane = zooms(&shared);

    // Act
    let (_, split_failed) = shared.agent_call("command_window_split-editor", json!({}));
    let after_split = zooms(&shared);
    let (_, zoom_in_failed) = shared.agent_call("command_view_zoom-in", json!({}));
    let lower_zoomed = zooms(&shared);
    let (_, next_failed) = shared.agent_call(NEXT_PANE, json!({}));
    let in_upper = zooms(&shared);
    let (_, set_failed) = shared.agent_call(SET_ZOOM, json!({ "percent": "70" }));
    let upper_zoomed = zooms(&shared);
    let (_, list_failed) = shared.agent_call("command_editor_zoom-200", json!({}));
    let upper_from_list = zooms(&shared);
    let (_, zoom_out_failed) = shared.agent_call("command_view_zoom-out", json!({}));
    let upper_zoomed_out = zooms(&shared);

    // Assert
    let failed = [zoom_failed, split_failed, zoom_in_failed, next_failed, set_failed, list_failed, zoom_out_failed];
    assert_eq!(failed, [false; 7], "no command of these needs a permission");
    assert_eq!(in_one_pane, (None, None, Some(150)), "an editor in one pane has one zoom");
    assert_eq!(after_split, (Some(150), Some(150), Some(150)), "the new pane starts at the level of the editor, which keeps it");
    let lower = lower_zoomed.1;
    assert!(lower > Some(150), "Zoom In zoomed the lower pane, which has the focus: {lower_zoomed:?}");
    assert_eq!((lower_zoomed.0, lower_zoomed.2), (Some(150), lower), "the upper pane stayed, and the document's zoom is the lower pane's");
    assert_eq!(in_upper, (Some(150), lower, Some(150)), "going to the other pane zooms nothing, and the document's zoom is the upper pane's now");
    assert_eq!(upper_zoomed, (Some(70), lower, Some(70)), "a level that is set is that of the upper pane alone");
    assert_eq!(upper_from_list, (Some(200), lower, Some(200)), "and so is a level of the zoom list");
    assert!(upper_zoomed_out.0 < Some(200) && upper_zoomed_out.0.is_some(), "Zoom Out zoomed the upper pane: {upper_zoomed_out:?}");
    assert_eq!((upper_zoomed_out.1, upper_zoomed_out.2), (lower, upper_zoomed_out.0), "the lower pane stayed through all of it");
}

/// Covers SPLIT-022 and EDITOR-042: a level that is refused fails for the agent with a sentence and changes the zoom of neither pane.
#[test]
fn serve_mcp_when_an_agent_sets_a_level_that_is_refused_should_fail_and_leave_both_panes_as_they_are() {
    for refused in ["401", "19", "big", ""] {
        // Arrange
        let (_files, shared) = workbench_with_open_file().expect("the workbench can be made");
        shared.agent_call("command_window_split-editor", json!({}));
        shared.agent_call(SET_ZOOM, json!({ "percent": "150" }));
        shared.agent_call(NEXT_PANE, json!({}));
        let before = zooms(&shared);

        // Act
        let (answer, failed) = shared.agent_call(SET_ZOOM, json!({ "percent": refused }));

        // Assert
        assert!(failed, "case: {refused:?}: {answer}");
        assert_eq!(before, (Some(100), Some(150), Some(100)), "case: {refused:?}");
        assert_eq!(zooms(&shared), before, "case: {refused:?}: what was refused zoomed nothing");
    }
}

/// Covers SPLIT-024 and SPLIT-025: when an agent removes the split, the pane that stays keeps its level, which is then the document's, whichever pane
/// stays.
#[test]
fn serve_mcp_when_an_agent_removes_the_split_should_keep_the_level_of_the_pane_that_stays() {
    let cases = [("the pane with the focus, the upper one", json!({}), 70), ("the lower pane, by its name", json!({ "keep": "lower" }), 150)];

    for (case, arguments, expected) in cases {
        // Arrange
        let (_files, shared) = workbench_with_open_file().expect("the workbench can be made");
        shared.agent_call("command_window_split-editor", json!({}));
        shared.agent_call(SET_ZOOM, json!({ "percent": "150" }));
        shared.agent_call(NEXT_PANE, json!({}));
        shared.agent_call(SET_ZOOM, json!({ "percent": "70" }));
        let while_split = zooms(&shared);

        // Act
        let (answer, failed) = shared.agent_call("command_window_remove-split", arguments);

        // Assert
        assert!(!failed, "case: {case}: {answer}");
        assert_eq!(while_split, (Some(70), Some(150), Some(70)), "case: {case}: each pane had a level of its own");
        assert_eq!(document(&shared)["split"], Value::Null, "case: {case}");
        assert_eq!(zooms(&shared), (None, None, Some(expected)), "case: {case}: the editor is one pane at the level of the pane that stayed");
    }
}
