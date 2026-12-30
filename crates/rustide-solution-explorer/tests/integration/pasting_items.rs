//! Integration tests for Paste and Existing Item (specs/solution-explorer/file-operations.md, FILEOP-035, FILEOP-036, FILEOP-121 to FILEOP-127, FILEOP-129,
//! FILEOP-210, FILEOP-212, FILEOP-213, FILEOP-215 and FILEOP-217). The files, the recycle bin and the clipboard are those of the test alone.

use std::{fs, path::PathBuf, sync::Arc, time::Duration};

use gpui::PathPromptOptions;
use rustide_commands::{CommandId, CommandOutcome};
use rustide_platform::{CopiedFiles, fixtures::recycle_bin_in};
use rustide_user_interface::{
    CommandDispatcher, FileClipboard, FileClipboardInUse, LocalFileClipboard, READ_THE_CLIPBOARD, RENAME_AND_MOVE_FILES, RecycleBinInUse,
    fixtures::FakeFileClipboard,
};
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::{
    deleting_items::{answer, question},
    file_shell::FileShell,
    reference_shell::{ReferenceShell, failed_message},
    removing_links::{project_text, shell_with_links},
    selecting_several::SELECT_NODE,
};

/// The command that pastes.
const PASTE: &str = "solution-explorer.paste";

/// The command that adds existing files.
const ADD_EXISTING_ITEM: &str = "solution-explorer.add-existing-item";

/// The command that links to existing files.
const ADD_LINK: &str = "solution-explorer.add-existing-item-as-link";

/// The command that copies.
const COPY: &str = "solution-explorer.copy";

/// The command that cuts.
const CUT: &str = "solution-explorer.cut";

/// The file that most of these tests paste.
const CUSTOMER: &str = "Sample.Library/Models/Customer.cs";

/// The folder that it is in.
const MODELS: &str = "Sample.Library/Models";

/// The project that it is in, which takes in every file of its folder.
const LIBRARY: &str = "Sample.Library";

/// How long the clock goes on at a time.
const STEP: Duration = Duration::from_millis(50);

/// How often it does. Together this is longer than Rustide needs to see what is on the clipboard.
const STEPS: usize = 20;

/// The solution on the disk with a clipboard and a recycle bin of its own.
pub(crate) struct Desk {
    /// The shell with the files.
    pub(crate) files: FileShell,
    /// The clipboard.
    pub(crate) clipboard: Arc<LocalFileClipboard>,
    /// The folder with the recycle bin.
    bin_folder: TempDir,
}

impl Desk {
    /// Gives `files` a clipboard and a recycle bin.
    ///
    /// # Panics
    ///
    /// Panics when there is no folder for the bin, which makes the test fail.
    #[expect(clippy::expect_used, reason = "a folder that cannot be made must fail the test")]
    pub(crate) fn new(files: FileShell) -> Self {
        let clipboard = Arc::new(LocalFileClipboard::default());
        let bin_folder = TempDir::new().expect("a folder can be made");
        let bin = recycle_bin_in(&bin_folder.path().join("Trash"), None);
        let handed_in = Arc::clone(&clipboard);
        files.shell.context.update(|app| {
            FileClipboardInUse::set(app, handed_in);
            RecycleBinInUse::set(app, bin);
        });
        Self { files, clipboard, bin_folder }
    }

    /// Runs the command `id` on the node of `place`, with `more` arguments, to its end or its question.
    fn run_on(&self, id: &'static str, place: &str, more: &[(&str, &str)]) -> CommandOutcome {
        let key = self.files.key(place);
        let arguments: Vec<(&str, &str)> = [("node", key.as_str())].into_iter().chain(more.iter().copied()).collect();
        let outcome = self.files.shell.run(id, &arguments);
        self.wait_a_moment();
        outcome
    }

    /// Puts `paths` on the clipboard as another program does, and lets Rustide see them.
    ///
    /// # Panics
    ///
    /// Panics when the clipboard does not take them, which makes the test fail.
    #[expect(clippy::expect_used, reason = "a clipboard that takes nothing must fail the test")]
    fn put(&self, paths: Vec<PathBuf>, is_cut: bool) {
        self.clipboard.put(&CopiedFiles { paths, is_cut }).expect("the clipboard takes them");
        self.wait_a_moment();
    }

    /// Lets so much time go by that Rustide has looked at the clipboard and has tried everything again.
    pub(crate) fn wait_a_moment(&self) {
        for _ in 0..STEPS {
            self.files.shell.context.executor().advance_clock(STEP);
            self.files.shell.context.run_until_parked();
        }
    }

    /// Returns `name` of the last operation in the state.
    pub(crate) fn last(&self, name: &str) -> Value {
        self.files.operations().last().and_then(|operation| operation.get(name)).cloned().unwrap_or_default()
    }

    /// Returns whether Paste can run on the node of `place`.
    fn can_paste_on(&self, place: &str) -> bool {
        self.files.shell.run(SELECT_NODE, &[("node", &self.files.key(place))]);
        self.files.shell.context.read(|app| CommandDispatcher::is_enabled(app, CommandId::new(PASTE)))
    }

    /// Writes `text` into the file `name`, with its folder.
    ///
    /// # Panics
    ///
    /// Panics when that is not possible, which makes the test fail.
    #[expect(clippy::expect_used, reason = "files that cannot be made must fail the test")]
    pub(crate) fn write(&self, name: &str, text: &str) -> PathBuf {
        let path = self.files.files.path(name);
        fs::create_dir_all(path.parent().expect("it is in a folder")).expect("the folder can be made");
        fs::write(&path, text).expect("the file can be written");
        path
    }
}

/// Returns the desk with the solution of three projects.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn desk() -> Result<Desk, String> {
    Ok(Desk::new(FileShell::new()?))
}

/// Covers FILEOP-122, FILEOP-127 and FILEOP-213: a copied file comes into the folder, is selected there, and its original and the clipboard stay as they are.
#[test]
fn paste_when_a_file_was_copied_should_copy_and_select_it() {
    // Arrange
    let desk = desk().expect("the shell can be set up");
    let text = desk.files.text(CUSTOMER);
    desk.run_on(COPY, CUSTOMER, &[]);

    // Act
    let outcome = desk.run_on(PASTE, LIBRARY, &[]);

    // Assert
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    assert_eq!([desk.last("kind"), desk.last("result"), desk.last("failures")], [json!("paste"), json!("succeeded"), json!([])]);
    assert_eq!((desk.files.text("Sample.Library/Customer.cs"), desk.files.text(CUSTOMER)), (text.clone(), text));
    assert_eq!(desk.files.shell.selected().as_deref(), Some("Customer.cs"));
    assert!(desk.clipboard.files().is_ok_and(|files| files.is_some()));
}

/// Covers FILEOP-121 and FILEOP-125: what was cut moves, and then nothing is cut any more and the clipboard is empty.
#[test]
fn paste_when_a_file_was_cut_should_move_it_and_end_the_cut() {
    // Arrange
    let desk = desk().expect("the shell can be set up");
    desk.run_on(CUT, CUSTOMER, &[]);

    // Act
    desk.run_on(PASTE, LIBRARY, &[]);

    // Assert
    assert_eq!(desk.last("result"), json!("succeeded"));
    assert_eq!([desk.files.path_exists(CUSTOMER), desk.files.path_exists("Sample.Library/Customer.cs")], [false, true]);
    assert!(desk.clipboard.files().is_ok_and(|files| files.is_none()));
    let can_cancel = desk.files.shell.context.read(|app| CommandDispatcher::is_enabled(app, CommandId::new("solution-explorer.cancel-cut")));
    assert!(!can_cancel);
}

/// Covers FILEOP-122 and FILEOP-215: each answer to the question does what it says, and nothing happens before it.
#[test]
fn paste_when_a_file_has_the_name_already_should_ask() {
    for (given, text, is_binned) in [("replace", "new", true), ("keep-existing", "old", false), ("cancel", "old", false)] {
        // Arrange
        let desk = desk().expect("the shell can be set up");
        desk.write(CUSTOMER, "old");
        let source = desk.write("elsewhere/Customer.cs", "new");
        let other = desk.write("elsewhere/Other.cs", "other");
        desk.put(vec![source, other], false);

        // Act
        desk.run_on(PASTE, MODELS, &[]);
        let asked = question(&desk.files);
        let while_asking = (desk.files.text(CUSTOMER), desk.files.path_exists("Sample.Library/Models/Other.cs"));
        answer(&desk.files, given);
        desk.wait_a_moment();

        // Assert
        assert_eq!((asked.get("title"), while_asking), (Some(&json!("Replace Files")), (Some("old".to_owned()), false)), "{given}");
        let asked_text = asked.get("question").and_then(Value::as_str).unwrap_or_default().to_owned();
        assert!(asked_text.starts_with("This file already exists in Models. Replacing it deletes the one that is there."), "{asked_text}");
        assert_eq!(desk.files.text(CUSTOMER).as_deref(), Some(text), "{given}");
        assert_eq!(desk.files.path_exists("Sample.Library/Models/Other.cs"), given != "cancel", "{given}");
        assert_eq!(desk.last("result"), json!(if given == "cancel" { "stopped" } else { "succeeded" }), "{given}");
        assert_eq!(desk.bin_folder.path().join("Trash").join("files").join("Customer.cs").exists(), is_binned, "{given}");
    }
}

/// Covers FILEOP-122, FILEOP-124 and FILEOP-129: Paste can run while something is on the clipboard that can go to the node.
#[test]
fn is_enabled_when_files_are_on_the_clipboard_should_go_by_where_they_can_go() {
    // Arrange
    let desk = desk().expect("the shell can be set up");
    let without_files = desk.can_paste_on(LIBRARY);

    // Act
    desk.put(vec![desk.files.files.path(MODELS)], false);
    let with_the_folder = [LIBRARY, MODELS, CUSTOMER].map(|place| desk.can_paste_on(place));
    desk.put(vec![desk.files.files.path(CUSTOMER)], false);
    let with_a_file = [LIBRARY, MODELS, CUSTOMER].map(|place| desk.can_paste_on(place));

    // Assert
    assert!(!without_files);
    assert_eq!((with_the_folder, with_a_file), ([true, false, false], [true; 3]));
}

/// Covers FILEOP-120 and FILEOP-036: a cut link moves only its entry, and the real file stays where it is.
#[test]
fn paste_when_a_link_was_cut_should_leave_the_file() {
    // Arrange
    let desk = Desk::new(shell_with_links(&project_text(&["One.cs", "Two.cs"])));
    desk.files.shell.run(CUT, &[("node", &desk.files.shell.key("One.cs"))]);
    desk.wait_a_moment();

    // Act
    desk.run_on(PASTE, LIBRARY, &[]);

    // Assert
    assert_eq!((desk.last("kind"), desk.last("result")), (json!("paste"), json!("succeeded")));
    assert!(desk.files.path_exists("shared/One.cs") && !desk.files.path_exists("Sample.Library/One.cs"));
    assert!(desk.files.text("Sample.Library/Sample.Library.csproj").is_some_and(|text| text.contains("One.cs")));
}

/// Covers FILEOP-121: once a cut file has another name the clipboard would lead to nothing, so the cut ends.
#[test]
fn rename_when_the_file_was_cut_should_end_the_cut() {
    // Arrange
    let desk = desk().expect("the shell can be set up");
    desk.run_on(CUT, CUSTOMER, &[]);

    // Act
    desk.run_on("solution-explorer.rename", CUSTOMER, &[("name", "Client.cs")]);

    // Assert
    assert!(desk.files.path_exists("Sample.Library/Models/Client.cs"));
    assert!(desk.clipboard.files().is_ok_and(|files| files.is_none()));
}

/// Covers FILEOP-035: files from elsewhere are copied, those that are in the folder already stay as they are, and the original stays.
#[test]
fn add_existing_item_when_files_are_named_should_copy_those_from_elsewhere() {
    // Arrange
    let desk = desk().expect("the shell can be set up");
    let source = desk.write("elsewhere/Other.cs", "other");
    let there = desk.files.files.path(CUSTOMER);
    let paths = format!("{};{}", source.display(), there.display());

    // Act
    let outcome = desk.run_on(ADD_EXISTING_ITEM, MODELS, &[("paths", &paths)]);

    // Assert
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    assert_eq!([desk.last("kind"), desk.last("result")], [json!("add-existing-item"), json!("succeeded")]);
    assert_eq!(desk.files.text("Sample.Library/Models/Other.cs").as_deref(), Some("other"));
    assert!(source.is_file() && !desk.files.path_exists("Sample.Library/Models/Customer - Copy.cs"));
}

/// Covers FILEOP-035: without files a person gets the dialog, for several files.
#[test]
fn add_existing_item_when_no_file_is_named_should_ask_a_person() {
    // Arrange
    let desk = desk().expect("the shell can be set up");
    let source = desk.write("elsewhere/Other.cs", "other");

    // Act
    desk.run_on(ADD_EXISTING_ITEM, MODELS, &[]);
    let is_asked = desk.files.shell.context.did_prompt_for_paths();
    desk.files.shell.context.simulate_path_prompt_response(|options: &PathPromptOptions| (options.files && options.multiple).then(|| vec![source.clone()]));
    desk.wait_a_moment();

    // Assert
    assert!(is_asked);
    assert!(desk.files.path_exists("Sample.Library/Models/Other.cs"));
}

/// Covers FILEOP-036: a link adds an entry and copies nothing, and a file in the project's own folder cannot be linked.
#[test]
fn add_existing_item_as_link_when_a_file_is_named_should_write_only_an_entry() {
    // Arrange
    let desk = desk().expect("the shell can be set up");
    let source = desk.write("elsewhere/Other.cs", "other");
    let inside = desk.files.files.path(CUSTOMER);

    // Act
    desk.run_on(ADD_LINK, MODELS, &[("paths", &source.to_string_lossy())]);
    let linked = (desk.last("kind"), desk.last("result"), desk.files.text("Sample.Library/Sample.Library.csproj").unwrap_or_default());
    desk.run_on(ADD_LINK, LIBRARY, &[("paths", &inside.to_string_lossy())]);

    // Assert
    assert_eq!((linked.0, linked.1), (json!("add-existing-item-as-link"), json!("succeeded")));
    assert!(linked.2.contains("Other.cs"), "{}", linked.2);
    assert!(!desk.files.path_exists("Sample.Library/Models/Other.cs"));
    assert_eq!(desk.last("result"), json!("failed"));
    assert!(desk.last("failures").to_string().contains("cannot link to it"));
}

/// Covers FILEOP-210, FILEOP-212 and FILEOP-217: an agent pastes only with both permissions, and hears nothing of a file outside its folders.
#[test]
fn paste_when_an_agent_runs_it_should_need_both_permissions_and_its_folders() {
    // Arrange
    let shell = ReferenceShell::new(0, &[]).expect("the shell can be set up");
    let clipboard = Arc::new(LocalFileClipboard::default());
    let handed_in = Arc::clone(&clipboard);
    shell.files.shell.context.update(|app| FileClipboardInUse::set(app, handed_in));
    let elsewhere = TempDir::new().expect("a folder can be made");
    let secret = elsewhere.path().join("Zanzibar.cs");
    fs::write(&secret, "").expect("the file can be written");
    clipboard.put(&CopiedFiles { paths: vec![secret], is_cut: false }).expect("the clipboard takes it");
    for _ in 0..STEPS {
        shell.files.shell.context.executor().advance_clock(STEP);
        shell.files.shell.context.run_until_parked();
    }
    let key = shell.files.key(LIBRARY);
    shell.run(SELECT_NODE, &[("node", &key)]);
    let before = shell.files.everything_on_disk();

    // Act
    let refused = [&[][..], &[RENAME_AND_MOVE_FILES.name], &[READ_THE_CLIPBOARD.name]].map(|names| shell.run_as_an_agent_with(names, PASTE, &[("node", &key)]));
    let allowed = shell.run_as_an_agent_with(&[RENAME_AND_MOVE_FILES.name, READ_THE_CLIPBOARD.name], PASTE, &[("node", &key)]);

    // Assert
    for outcome in &refused {
        assert!(failed_message(outcome).contains("off for AI agents"), "{outcome:?}");
    }
    assert_eq!(shell.files.everything_on_disk(), before);
    let told = shell.state_for_an_agent("solution-explorer.file-operations").to_string();
    assert!(!format!("{allowed:?} {told}").contains("Zanzibar"), "{told}");
}

/// Covers FILEOP-212: an agent does not open the dialog on the user's desktop.
#[test]
fn add_existing_item_when_an_agent_names_no_file_should_refuse_it() {
    // Arrange
    let shell = ReferenceShell::new(0, &[]).expect("the shell can be set up");
    let key = shell.files.key(LIBRARY);
    shell.run(SELECT_NODE, &[("node", &key)]);

    // Act
    let outcome = shell.run_as_an_agent(ADD_EXISTING_ITEM, &[("node", &key)]);

    // Assert
    assert!(failed_message(&outcome).contains("paths"), "{outcome:?}");
    assert!(!shell.files.shell.context.did_prompt_for_paths());
}

/// Covers FILEOP-215: when an agent answers that the files stay which exist, the others come only when it may paste. The question is answered in any case.
#[test]
fn answer_question_when_an_agent_keeps_what_exists_should_bring_the_others_only_with_the_permissions() {
    for (names, are_brought) in [(&[][..], false), (&[RENAME_AND_MOVE_FILES.name, READ_THE_CLIPBOARD.name][..], true)] {
        // Arrange
        let shell = ReferenceShell::new(0, &[]).expect("the shell can be set up");
        let clipboard = Arc::new(LocalFileClipboard::default());
        let handed_in = Arc::clone(&clipboard);
        shell.files.shell.context.update(|app| FileClipboardInUse::set(app, handed_in));
        let paths = ["elsewhere/Customer.cs", "elsewhere/Further.cs"].map(|name| shell.files.files.path(name));
        fs::create_dir_all(shell.files.files.path("elsewhere")).expect("the folder can be made");
        for path in &paths {
            fs::write(path, "new").expect("the file can be written");
        }
        clipboard.put(&CopiedFiles { paths: paths.to_vec(), is_cut: false }).expect("the clipboard takes them");
        shell.run(PASTE, &[("node", &shell.files.key(MODELS))]);
        let number = question(&shell.files)["id"].to_string();
        let old = shell.files.text(CUSTOMER);

        // Act
        shell.run_as_an_agent_with(names, "window.answer-question", &[("question", &number), ("answer", "keep-existing")]);

        // Assert
        assert_eq!(question(&shell.files), Value::Null, "the permissions {names:?}");
        assert_eq!(shell.files.path_exists("Sample.Library/Models/Further.cs"), are_brought, "the permissions {names:?}");
        assert_eq!(shell.files.text(CUSTOMER), old, "the permissions {names:?}");
    }
}

/// Covers FILEOP-210 and MCPOPTIONS-061: to link to a file that a build would read needs no permission, because a link does not make the build read it. To
/// bring a copy of it does.
#[test]
fn add_existing_item_as_link_when_an_agent_links_to_a_build_file_should_not_need_open_solutions() {
    // Arrange
    let shell = ReferenceShell::new(0, &[]).expect("the shell can be set up");
    let source = shell.files.files.path("elsewhere/Common.props");
    fs::create_dir_all(shell.files.files.path("elsewhere")).expect("the folder can be made");
    fs::write(&source, "<Project />").expect("the file can be written");
    let (key, paths) = (shell.files.key(LIBRARY), source.to_string_lossy().into_owned());
    let arguments = [("node", key.as_str()), ("paths", paths.as_str())];

    // Act
    let copied = shell.run_as_an_agent_with(&[], ADD_EXISTING_ITEM, &arguments);
    let linked = shell.run_as_an_agent_with(&[], ADD_LINK, &arguments);

    // Assert
    assert!(failed_message(&copied).contains("Open Solutions"), "{copied:?}");
    assert!(matches!(linked, CommandOutcome::Started { .. }), "{linked:?}");
    assert_eq!(shell.files.results(), ["succeeded"], "{}", shell.failure());
    assert!(shell.text(LIBRARY).contains("Common.props"));
}

/// Covers FILEOP-122: while nothing else is put on the clipboard, Rustide looks at its mark alone and does not read its files again.
#[test]
fn watch_when_the_clipboard_stays_the_same_should_not_read_it_again() {
    // Arrange
    let desk = desk().expect("the shell can be set up");
    let clipboard = Arc::new(FakeFileClipboard::default());
    let handed_in = Arc::clone(&clipboard);
    desk.files.shell.context.update(|app| FileClipboardInUse::set(app, handed_in));
    let path = desk.write("elsewhere/Other.cs", "other");
    clipboard.put(&CopiedFiles { paths: vec![path], is_cut: false }).expect("the clipboard takes it");
    desk.wait_a_moment();
    let read_count = clipboard.read_count();

    // Act
    for _ in 0..10 {
        desk.wait_a_moment();
    }

    // Assert
    assert!(read_count > 0, "the files were read once");
    assert_eq!(clipboard.read_count(), read_count);
}
