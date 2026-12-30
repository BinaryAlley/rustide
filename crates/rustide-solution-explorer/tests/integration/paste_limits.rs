//! Integration tests for the limits of Paste, Existing Item, Copy and Cut (specs/solution-explorer/file-operations.md, FILEOP-002, FILEOP-003, FILEOP-035,
//! FILEOP-036, FILEOP-094, FILEOP-120 to FILEOP-122, FILEOP-124 and FILEOP-210 to FILEOP-217, with ADR 0006): what an agent may paste and answer, what it reads
//! of files outside of its folders, and that no text goes that the question did not show. The files, the recycle bin and the clipboard are those of the test
//! alone.

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use rustide_commands::CommandOutcome;
use rustide_platform::CopiedFiles;
use rustide_user_interface::{
    DELETE_FILES, DISCARD_UNSAVED_WORK, FileClipboard, FileClipboardInUse, LocalFileClipboard, OPEN_SOLUTIONS, OUTSIDE_REFUSAL, READ_THE_CLIPBOARD,
    RENAME_AND_MOVE_FILES,
    fixtures::{switch_agent_permissions_off, switch_mcp},
};
use serde_json::{Value, json};

use crate::{
    deleting_items::{answer, question},
    deletion_limits::{ANSWER_QUESTION, CUSTOMER, Desk, LINKED, LINKED_FILE, LISTING, SECRET, SECRET_FILE, SECRET_FOLDER, STATES, tells_a_secret},
    reference_shell::failed_message,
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

/// The folder of [`CUSTOMER`].
const MODELS: &str = "Sample.Library/Models";

/// The project that it is in, which takes in every file of its folder.
const LIBRARY: &str = "Sample.Library";

/// A file in the folder of the solution, but in no project, with the name of [`CUSTOMER`].
const OTHER_CUSTOMER: &str = "shared/Customer.cs";

/// Another file there, whose name is not taken anywhere.
const NEW_FILE: &str = "shared/New.cs";

/// The text of the files that a test pastes.
const NEW_TEXT: &str = "class Pasted;\n";

/// What another program writes while the question is open.
const WRITTEN: &str = "written by another program meanwhile";

/// The permissions that an agent needs to paste.
const TO_PASTE: [&str; 2] = [RENAME_AND_MOVE_FILES.name, READ_THE_CLIPBOARD.name];

/// Every permission that pasting can need.
const ALL_PERMISSIONS: [&str; 5] = [RENAME_AND_MOVE_FILES.name, READ_THE_CLIPBOARD.name, OPEN_SOLUTIONS.name, DELETE_FILES.name, DISCARD_UNSAVED_WORK.name];

/// How long the clock goes on at a time.
const STEP: Duration = Duration::from_millis(50);

/// How often it does. Together this is longer than Rustide needs to see what is on the clipboard.
const STEPS: usize = 20;

/// The files of [`Desk`], inside and outside of the agent's folders, with a clipboard that only the test knows.
struct PasteDesk {
    /// The files and the shell.
    desk: Desk,
    /// The clipboard.
    clipboard: Arc<LocalFileClipboard>,
}

impl PasteDesk {
    /// Sets everything up, with the files [`OTHER_CUSTOMER`] and [`NEW_FILE`].
    ///
    /// # Errors
    ///
    /// Returns why the shell or the files could not be set up.
    fn new() -> Result<Self, String> {
        let desk = Desk::new()?;
        let clipboard = Arc::new(LocalFileClipboard::default());
        let handed_in = Arc::clone(&clipboard);
        desk.shell.files.shell.context.update(|app| FileClipboardInUse::set(app, handed_in));
        let paste_desk = Self { desk, clipboard };
        for name in [OTHER_CUSTOMER, NEW_FILE] {
            paste_desk.write(name, NEW_TEXT);
        }
        Ok(paste_desk)
    }

    /// Opens the solution again, with [`LISTING`] as a project that takes in no file by a pattern, so that a new file there needs an entry (FILEOP-091).
    /// [`Desk`] reports it as one of the .NET SDK style.
    fn load_again(&self) {
        let files = &self.desk.shell.files;
        let load = files.files.load();
        files.shell.context.update(|app| files.shell.solution.update(app, |service, context| service.open_load(load, context)));
        files.files.finish_everything();
        files.shell.context.run_until_parked();
    }

    /// Returns the path of `place`, which lies outside of the solution's folder when it begins with [`SECRET`].
    fn path(&self, place: &str) -> PathBuf {
        if place.starts_with(SECRET) { self.desk.elsewhere.path().join(place) } else { self.desk.shell.files.files.path(place) }
    }

    /// Returns the paths of `places` with semicolons between them, as Existing Item takes them.
    fn paths(&self, places: &[&str]) -> String {
        places.iter().map(|place| self.path(place).to_string_lossy().into_owned()).collect::<Vec<_>>().join(";")
    }

    /// Writes `text` into the file at `place`, with its folder.
    ///
    /// # Panics
    ///
    /// Panics when that is not possible, which makes the test fail.
    #[expect(clippy::expect_used, reason = "files that cannot be made must fail the test")]
    fn write(&self, place: &str, text: &str) {
        let path = self.path(place);
        fs::create_dir_all(path.parent().expect("it is in a folder")).expect("the folder can be made");
        fs::write(path, text).expect("the file can be written");
    }

    /// Returns the text of the file at `place`, if it is there.
    fn text(&self, place: &str) -> Option<String> {
        fs::read_to_string(self.path(place)).ok()
    }

    /// Puts the files and folders at `places` on the clipboard, as another program does, and lets Rustide see them.
    ///
    /// # Panics
    ///
    /// Panics when the clipboard does not take them, which makes the test fail.
    #[expect(clippy::expect_used, reason = "a clipboard that takes nothing must fail the test")]
    fn put(&self, places: &[&str], is_cut: bool) {
        let paths = places.iter().map(|place| self.path(place)).collect();
        self.clipboard.put(&CopiedFiles { paths, is_cut }).expect("the clipboard takes them");
        self.wait_a_moment();
    }

    /// Lets so much time go by that Rustide has looked at the clipboard and has tried everything again.
    fn wait_a_moment(&self) {
        let context = &self.desk.shell.files.shell.context;
        for _ in 0..STEPS {
            context.executor().advance_clock(STEP);
            context.run_until_parked();
        }
    }

    /// Runs Paste on the node of `target` as a person, to its end or its question.
    fn paste(&self, target: &str) -> CommandOutcome {
        let outcome = self.desk.shell.run(PASTE, &[("node", &self.desk.keys(&[target]))]);
        self.wait_a_moment();
        outcome
    }

    /// Runs the command `id` with `pairs` as an agent, to its end or its question. The permissions `names` are on until then.
    fn run_as_an_agent(&self, names: &[&'static str], id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        self.desk.shell.switch_on(names);
        let outcome = self.desk.shell.run_as_an_agent(id, pairs);
        self.wait_a_moment();
        self.desk.shell.switch_off(names);
        outcome
    }

    /// Runs Paste on the node of `target` as an agent with the permissions `names`.
    fn paste_as_an_agent(&self, names: &[&'static str], target: &str) -> CommandOutcome {
        self.run_as_an_agent(names, PASTE, &[("node", &self.desk.keys(&[target]))])
    }

    /// Gives the open question the answer `given` as an agent with the permissions `names`.
    fn answer_as_an_agent(&self, names: &[&'static str], given: &str) -> CommandOutcome {
        self.run_as_an_agent(names, ANSWER_QUESTION, &[("question", &self.desk.number()), ("answer", given)])
    }

    /// Gives the open question the answer `given` as a person.
    fn answer(&self, given: &str) -> CommandOutcome {
        let outcome = answer(&self.desk.shell.files, given);
        self.wait_a_moment();
        outcome
    }

    /// Returns the open question, or `null` when there is none.
    fn question(&self) -> Value {
        question(&self.desk.shell.files)
    }

    /// Returns why the command that ended with `outcome` did nothing: what it says itself, or how the operation ended that it has started.
    fn reason(&self, outcome: &CommandOutcome) -> String {
        if matches!(outcome, CommandOutcome::Started { .. }) { self.desk.shell.failure() } else { failed_message(outcome).to_owned() }
    }

    /// Returns the text of every file that a test could lose or change, by its path: those of the solution's folder, those outside, and those in the recycle
    /// bin.
    fn all_texts(&self) -> BTreeMap<PathBuf, String> {
        let mut texts = BTreeMap::new();
        for folder in [self.path("").as_path(), self.desk.elsewhere.path(), self.desk.bin_folder.path()] {
            add_texts_in(folder, &mut texts);
        }
        texts
    }
}

/// Adds the texts of all files below `folder` to `texts`.
pub(crate) fn add_texts_in(folder: &Path, texts: &mut BTreeMap<PathBuf, String>) {
    for path in fs::read_dir(folder).into_iter().flatten().filter_map(Result::ok).map(|entry| entry.path()) {
        if path.is_dir() {
            add_texts_in(&path, texts);
        } else {
            let text = fs::read(&path).map_or_default(|bytes| String::from_utf8_lossy(&bytes).into_owned());
            texts.insert(path, text);
        }
    }
}

/// Covers FILEOP-210, FILEOP-211 and MCPOPTIONS-043: an agent that lacks one of the permissions does nothing and is told which one, whether files were copied
/// or cut. A file that the build reads needs Open Solutions too, also deep in a folder.
#[test]
fn paste_when_an_agent_lacks_a_permission_should_name_it_and_do_nothing() {
    let (rename, read, open) = (RENAME_AND_MOVE_FILES.name, READ_THE_CLIPBOARD.name, OPEN_SOLUTIONS.name);
    let cases: [(&str, &[&'static str], &[&str]); 6] = [
        (NEW_FILE, &[], &[rename, read]),
        (NEW_FILE, &[read], &[rename]),
        (NEW_FILE, &[rename], &[read]),
        ("shared/Directory.Build.props", &TO_PASTE, &[open]),
        ("shared/Tool/Tool.csproj", &TO_PASTE, &[open]),
        ("shared/Parts", &TO_PASTE, &[open]),
    ];
    for ((source, granted, missing), is_cut) in cases.into_iter().flat_map(|case| [(case, false), (case, true)]) {
        // Arrange
        let case = format!("{source} with {granted:?}, cut: {is_cut}");
        let desk = PasteDesk::new().expect("the shell can be set up");
        for name in ["shared/Directory.Build.props", "shared/Tool/Tool.csproj", "shared/Parts/Deep/Deeper/Shop.TARGETS"] {
            desk.write(name, "<Project />");
        }
        desk.put(&[source], is_cut);
        let before = desk.all_texts();

        // Act
        let outcome = desk.paste_as_an_agent(granted, LIBRARY);

        // Assert
        let reason = desk.reason(&outcome);
        assert!(missing.iter().all(|name| reason.contains(name)), "case: {case}: {outcome:?}: {reason}");
        assert!(!granted.iter().any(|name| reason.contains(name)), "case: {case}: {outcome:?}: {reason}");
        assert_eq!((desk.all_texts(), desk.question()), (before, Value::Null), "case: {case}");
    }
}

/// Covers FILEOP-210 and ADR 0006: the permissions are asked for before anything else, so an agent without them does not learn whether there is something on
/// the clipboard.
#[test]
fn paste_when_an_agent_lacks_the_permissions_should_not_tell_what_is_on_the_clipboard() {
    // Arrange
    let desk = PasteDesk::new().expect("the shell can be set up");

    // Act
    let with_nothing = desk.paste_as_an_agent(&[], LIBRARY);
    desk.put(&[NEW_FILE], false);
    let with_a_file = desk.paste_as_an_agent(&[], LIBRARY);
    desk.put(&[SECRET_FILE], true);
    let with_one_outside = desk.paste_as_an_agent(&[], LIBRARY);

    // Assert
    assert!(!failed_message(&with_nothing).is_empty(), "{with_nothing:?}");
    assert_eq!((&with_a_file, &with_one_outside), (&with_nothing, &with_nothing));
}

/// Covers FILEOP-210 and MCPOPTIONS-061: an agent that adds an existing file which the build reads needs Open Solutions for it.
#[test]
fn add_existing_item_when_an_agent_adds_what_the_build_reads_should_need_open_solutions() {
    // Arrange
    let desk = PasteDesk::new().expect("the shell can be set up");
    desk.write("shared/Shop.props", "<Project />");
    let (node, paths) = (desk.desk.keys(&[LIBRARY]), desk.paths(&[NEW_FILE, "shared/Shop.props"]));
    let pairs = [("node", node.as_str()), ("paths", paths.as_str())];
    let before = desk.all_texts();

    // Act
    let refused = desk.run_as_an_agent(&[], ADD_EXISTING_ITEM, &pairs);
    let (reason, after_refusal) = (desk.reason(&refused), desk.all_texts());
    desk.run_as_an_agent(&[OPEN_SOLUTIONS.name], ADD_EXISTING_ITEM, &pairs);

    // Assert
    assert!(reason.contains(OPEN_SOLUTIONS.name), "{refused:?}: {reason}");
    assert_eq!(after_refusal, before);
    assert_eq!(["Sample.Library/New.cs", "Sample.Library/Shop.props"].map(|name| desk.text(name).is_some()), [true, true]);
}

/// Covers FILEOP-210 and MCPOPTIONS-041: a permission, or MCP itself, is switched off right after the agent's command or its answer, before anything was done.
/// The operation fails with the reason, nothing is changed, and no question is open.
#[test]
fn paste_when_a_permission_goes_before_the_work_begins_should_fail_and_do_nothing() {
    let cases = [
        (false, Some(RENAME_AND_MOVE_FILES.name)),
        (false, Some(READ_THE_CLIPBOARD.name)),
        (false, None),
        (true, Some(RENAME_AND_MOVE_FILES.name)),
        (true, Some(DELETE_FILES.name)),
        (true, None),
    ];
    for (is_answer, gone) in cases {
        // Arrange
        let case = format!("after the answer: {is_answer}, gone: {gone:?}");
        let desk = PasteDesk::new().expect("the shell can be set up");
        desk.put(&[if is_answer { OTHER_CUSTOMER } else { NEW_FILE }], true);
        let before = desk.all_texts();
        let shell = &desk.desk.shell;
        shell.switch_on(&[RENAME_AND_MOVE_FILES.name, READ_THE_CLIPBOARD.name, DELETE_FILES.name]);
        let target = desk.desk.keys(&[MODELS]);
        if is_answer {
            shell.run_as_an_agent(PASTE, &[("node", &target)]);
            desk.wait_a_moment();
        }
        let number = desk.desk.number();

        // Act
        let outcome = if is_answer {
            shell.start_as_an_agent(ANSWER_QUESTION, &[("question", &number), ("answer", "replace")])
        } else {
            shell.start_as_an_agent(PASTE, &[("node", &target)])
        };
        shell.files.shell.context.update(|app| if let Some(name) = gone { switch_agent_permissions_off(app, &[name]) } else { switch_mcp(app, false) });
        desk.wait_a_moment();

        // Assert
        assert_eq!(number.is_empty(), !is_answer, "case: {case}");
        assert_eq!((desk.all_texts(), desk.question()), (before, Value::Null), "case: {case}: {outcome:?}");
        assert_eq!(shell.files.results().last().map(String::as_str), Some("failed"), "case: {case}: {outcome:?}");
        assert!(shell.failure().contains(gone.unwrap_or("MCP was switched off meanwhile")), "case: {case}: {}", shell.failure());
    }
}

/// Covers FILEOP-215, QUESTION-062 and MCPOPTIONS-043: an agent that lacks a permission for the answer to a person's question is told which one, nothing is
/// replaced, and the question stays for the person, whose answer counts.
#[test]
fn answer_question_when_an_agent_lacks_a_permission_to_replace_should_leave_the_question_to_the_person() {
    let (delete, discard) = (DELETE_FILES.name, DISCARD_UNSAVED_WORK.name);
    let cases: [(&str, &[&'static str], &[&str]); 4] = [
        ("replace", &TO_PASTE, &[delete]),
        ("replace-unsaved", &[delete], &[discard]),
        ("replace-unsaved", &[discard], &[delete]),
        ("replace-unsaved", &[], &[delete, discard]),
    ];
    for (given, granted, missing) in cases {
        // Arrange
        let case = format!("{given} with {granted:?}");
        let desk = PasteDesk::new().expect("the shell can be set up");
        if given == "replace-unsaved" {
            desk.desk.edit(CUSTOMER);
        }
        desk.put(&[OTHER_CUSTOMER], false);
        desk.paste(MODELS);
        let (asked, before) = (desk.desk.number(), desk.all_texts());

        // Act
        let refused = desk.answer_as_an_agent(granted, given);

        // Assert
        let message = failed_message(&refused);
        assert!(!asked.is_empty(), "case: {case}: the person was asked");
        assert!(missing.iter().all(|name| message.contains(name)) && !granted.iter().any(|name| message.contains(name)), "case: {case}: {refused:?}");
        assert_eq!((desk.desk.number(), desk.all_texts()), (asked, before), "case: {case}");
        desk.answer(given);
        assert_eq!(desk.text(CUSTOMER).as_deref(), Some(NEW_TEXT), "case: {case}: the answer of the person counts");
    }
}

/// Covers FILEOP-215: Keep Existing is harmless, so an agent without any permission can give it, and what is there stays.
#[test]
fn answer_question_when_an_agent_keeps_what_exists_should_need_no_permission() {
    // Arrange
    let desk = PasteDesk::new().expect("the shell can be set up");
    let old = desk.text(CUSTOMER);
    desk.put(&[OTHER_CUSTOMER], false);
    desk.paste(MODELS);
    let asked = desk.desk.number();

    // Act
    let outcome = desk.answer_as_an_agent(&[], "keep-existing");

    // Assert
    assert!(!asked.is_empty(), "the person was asked");
    assert_eq!((failed_message(&outcome), desk.question()), ("", Value::Null), "{outcome:?}");
    assert_eq!((desk.text(CUSTOMER), desk.text(OTHER_CUSTOMER).as_deref()), (old, Some(NEW_TEXT)));
}

/// Covers FILEOP-035 and FILEOP-215: adding an existing file needs no permission, but replacing another one with it does, so an agent without it only asks.
#[test]
fn add_existing_item_when_an_agent_would_replace_a_file_should_need_delete_files_for_it() {
    // Arrange
    let desk = PasteDesk::new().expect("the shell can be set up");
    let before = desk.all_texts();
    desk.run_as_an_agent(&[], ADD_EXISTING_ITEM, &[("node", &desk.desk.keys(&[MODELS])), ("paths", &desk.paths(&[OTHER_CUSTOMER]))]);
    let asked = desk.desk.number();

    // Act
    let refused = desk.answer_as_an_agent(&[], "replace");

    // Assert
    assert!(!asked.is_empty(), "the agent's command asked");
    assert!(failed_message(&refused).contains(DELETE_FILES.name), "{refused:?}");
    assert_eq!((desk.desk.number(), desk.all_texts()), (asked, before));
}

/// Covers FILEOP-212 and FILEOP-217: when one of the files on the clipboard lies outside of the agent's folders, by its name or behind a link, nothing is
/// pasted, also not the files inside. The agent learns neither the name nor the path, only that there is something that it may not use.
#[test]
fn paste_when_an_agent_may_not_use_a_source_should_do_nothing_and_not_name_it() {
    let cases: [&[&str]; 6] = [&[SECRET_FILE], &[SECRET_FOLDER], &[NEW_FILE, SECRET_FILE], &[SECRET_FILE, NEW_FILE], &[LINKED_FILE], &[NEW_FILE, LINKED_FILE]];
    for (places, is_cut) in cases.into_iter().flat_map(|places| [(places, false), (places, true)]) {
        // Arrange
        let case = format!("{places:?}, cut: {is_cut}");
        let desk = PasteDesk::new().expect("the shell can be set up");
        desk.put(places, is_cut);
        let before = desk.all_texts();

        // Act
        let outcome = desk.paste_as_an_agent(&ALL_PERMISSIONS, MODELS);

        // Assert
        assert!(!desk.reason(&outcome).is_empty(), "case: {case}: {outcome:?}");
        assert_eq!((desk.all_texts(), desk.question()), (before, Value::Null), "case: {case}: {outcome:?}");
        assert!(!tells_a_secret(&json!(format!("{outcome:?}"))), "case: {case}: {outcome:?}");
        for name in STATES {
            let told = desk.desk.shell.state_for_an_agent(name);
            assert!(!tells_a_secret(&told), "case: {case}: {name}: {told}");
        }
    }
}

/// Covers FILEOP-212: a target outside of the agent's folders, by its name or behind a link, and a folder that would be merged with one behind a link, are
/// refused, and nothing changes there.
#[test]
fn paste_when_an_agent_may_not_use_the_target_should_do_nothing() {
    let cases = [(NEW_FILE, SECRET), (NEW_FILE, SECRET_FOLDER), (NEW_FILE, LINKED), ("shared/Behind.cs", LINKED), ("shared/Linked", LIBRARY)];
    for (source, target) in cases {
        // Arrange
        let case = format!("{source} into {target}");
        let desk = PasteDesk::new().expect("the shell can be set up");
        desk.write("shared/Behind.cs", NEW_TEXT);
        desk.write("shared/Linked/Behind.cs", NEW_TEXT);
        desk.put(&[source], false);
        let before = desk.all_texts();

        // Act
        let outcome = desk.paste_as_an_agent(&ALL_PERMISSIONS, target);

        // Assert
        assert_eq!(desk.reason(&outcome), OUTSIDE_REFUSAL, "case: {case}: {outcome:?}");
        assert_eq!((desk.all_texts(), desk.question()), (before, Value::Null), "case: {case}: {outcome:?}");
    }
}

/// Covers FILEOP-035, FILEOP-036 and FILEOP-212: an agent adds neither a file outside of its folders nor a link to one, by its name or behind a link, and with
/// one of several outside it adds none. A project outside gets nothing either.
#[test]
fn add_existing_item_when_an_agent_may_not_use_a_place_should_do_nothing() {
    let cases: [(&[&str], &str); 5] =
        [(&[SECRET_FILE], MODELS), (&[NEW_FILE, SECRET_FILE], MODELS), (&[LINKED_FILE], LISTING), (&[NEW_FILE, LINKED_FILE], LISTING), (&[NEW_FILE], SECRET)];
    for (id, (places, target)) in [ADD_EXISTING_ITEM, ADD_LINK].into_iter().flat_map(|id| cases.map(|case| (id, case))) {
        // Arrange
        let case = format!("{id}: {places:?} into {target}");
        let desk = PasteDesk::new().expect("the shell can be set up");
        let before = desk.all_texts();

        // Act
        let outcome = desk.run_as_an_agent(&ALL_PERMISSIONS, id, &[("node", &desk.desk.keys(&[target])), ("paths", &desk.paths(places))]);

        // Assert
        assert_eq!(desk.reason(&outcome), OUTSIDE_REFUSAL, "case: {case}: {outcome:?}");
        assert_eq!((desk.all_texts(), desk.question()), (before, Value::Null), "case: {case}: {outcome:?}");
    }
}

/// Covers FILEOP-212 and QUESTION-070: a person is asked about files that an agent may not use. The agent's answer is refused with the reason, whatever its
/// permissions, and the question stays open under its number for the person, whose answer counts.
#[test]
fn answer_question_when_an_agent_answers_about_a_paste_that_it_may_not_make_should_leave_the_question_to_the_person() {
    let cases = [("Zanzibar/Customer.cs", MODELS, CUSTOMER), ("shared/Quagga.cs", SECRET, SECRET_FILE), ("shared/Behind.cs", LINKED, LINKED_FILE)];
    for (source, target, replaced) in cases {
        // Arrange
        let case = format!("{source} into {target}");
        let desk = PasteDesk::new().expect("the shell can be set up");
        desk.write(source, NEW_TEXT);
        desk.put(&[source], false);
        desk.paste(target);
        let (asked, before) = (desk.desk.number(), desk.all_texts());

        // Act
        let refused = desk.answer_as_an_agent(&ALL_PERMISSIONS, "replace");

        // Assert
        assert!(!asked.is_empty(), "case: {case}: the person was asked");
        assert_eq!(failed_message(&refused), OUTSIDE_REFUSAL, "case: {case}: {refused:?}");
        assert_eq!((desk.desk.number(), desk.all_texts()), (asked, before), "case: {case}");
        desk.answer("replace");
        assert_eq!(desk.text(replaced).as_deref(), Some(NEW_TEXT), "case: {case}: the answer of the person counts");
    }
}

/// Covers FILEOP-217 with QUESTION-060: a person pastes files from or to a place outside of the agent's folders. While the question is open and afterwards, an
/// agent reads that there is a question or an operation and how it ended, but no name and no path of what lies outside. A person reads the names.
#[test]
fn paste_when_a_person_pastes_outside_should_not_name_it_to_an_agent() {
    let cases = [
        ("Zanzibar/Taken/Quagga.cs", MODELS, "Sample.Library/Models/Quagga.cs"),
        ("shared/Quagga.cs", SECRET, SECRET_FILE),
        ("Zanzibar/Taken/Quagga.cs", SECRET, SECRET_FILE),
    ];
    for ((source, target, replaced), given) in cases.into_iter().flat_map(|case| [(case, "replace"), (case, "cancel")]) {
        // Arrange
        let case = format!("{source} into {target}, {given}");
        let desk = PasteDesk::new().expect("the shell can be set up");
        desk.write(source, NEW_TEXT);
        desk.write(replaced, "old");
        desk.put(&[source], true);

        // Act
        desk.paste(target);
        let (asked, told) = (desk.question(), desk.desk.shell.state_for_an_agent("shell.question"));
        desk.answer(given);

        // Assert
        assert!(tells_a_secret(&asked), "case: {case}: a person reads what it is about: {asked}");
        assert!(!tells_a_secret(&told), "case: {case}: {told}");
        let is_same = |name: &&str| told.get(name).is_some_and(|value| !value.is_null() && Some(value) == asked.get(name));
        assert!(["id", "kind"].iter().all(is_same), "case: {case}: {told}");
        let (operations, told_operations) = (desk.desk.state(STATES[0]), desk.desk.shell.state_for_an_agent(STATES[0]));
        for name in ["number", "kind", "result", "done", "total"] {
            let pointer = format!("/operations/0/{name}");
            let value = told_operations.pointer(&pointer);
            assert!(value.is_some() && value == operations.pointer(&pointer), "case: {case}: {name}: {told_operations}");
        }
        for name in STATES {
            let told_after = desk.desk.shell.state_for_an_agent(name);
            assert!(!tells_a_secret(&told_after), "case: {case}: {name}: {told_after}");
        }
    }
}

/// Covers FILEOP-120, FILEOP-180 and FILEOP-217: a person copies or cuts a file outside of the agent's folders, which works, or fails because the file has
/// gone. An agent reads neither its name nor its path in the operations and in the status bar.
#[test]
fn copy_and_cut_when_a_person_takes_a_file_outside_should_not_name_it_to_an_agent() {
    for (id, is_gone) in [(COPY, false), (CUT, false), (COPY, true), (CUT, true)] {
        // Arrange
        let case = format!("{id}, gone: {is_gone}");
        let desk = PasteDesk::new().expect("the shell can be set up");
        let keys = desk.desk.keys(&[CUSTOMER, SECRET_FILE]);
        if is_gone {
            fs::remove_file(desk.path(SECRET_FILE)).expect("the file can be removed");
        }

        // Act
        desk.desk.shell.run(id, &[("nodes", &keys)]);

        // Assert
        assert_eq!(desk.desk.shell.files.results(), [if is_gone { "failed" } else { "succeeded" }], "case: {case}");
        assert!(!is_gone || tells_a_secret(&desk.desk.state(STATES[0])), "case: {case}: a person reads which file has gone");
        for name in STATES {
            let told = desk.desk.shell.state_for_an_agent(name);
            assert!(!tells_a_secret(&told), "case: {case}: {name}: {told}");
        }
    }
}

/// Covers FILEOP-214, FILEOP-217 and MCPOPTIONS-060: an agent reads in the tree that a file in its folders is cut, as a person does. That a file outside is on
/// the clipboard is not told to it.
#[test]
fn cut_when_a_file_outside_is_among_the_files_should_mark_only_the_others_for_an_agent() {
    // Arrange
    let desk = PasteDesk::new().expect("the shell can be set up");
    let shell = &desk.desk.shell;
    for place in [LIBRARY, MODELS, SECRET] {
        shell.run("solution-explorer.expand-node", &[("node", &desk.desk.keys(&[place]))]);
    }
    let cut_rows = |state: &Value| -> Vec<Value> {
        let rows = state.get("rows").and_then(Value::as_array).cloned().unwrap_or_default();
        rows.iter().filter(|row| row.get("isCut") == Some(&json!(true))).filter_map(|row| row.get("text").cloned()).collect()
    };

    // Act
    shell.run(CUT, &[("nodes", &desk.desk.keys(&[CUSTOMER, SECRET_FILE]))]);

    // Assert
    let (state, told) = (shell.files.shell.state(), shell.state_for_an_agent("solution-explorer.tree"));
    assert_eq!(cut_rows(&state).len(), 2, "a person sees both: {state}");
    assert_eq!(cut_rows(&told), [json!("Customer.cs")], "{told}");
}

/// Covers FILEOP-002, FILEOP-003 and FILEOP-122: whatever another program writes, or the user types, while the question is open, the answer Replace loses none
/// of it: what was not in the question or has changed since is not replaced.
#[test]
fn answer_question_when_something_changed_meanwhile_should_replace_only_what_the_question_showed() {
    type Change = fn(&PasteDesk);
    let cases: [(&str, &str, Change); 4] = [
        ("the file to replace", CUSTOMER, |desk| desk.write(CUSTOMER, WRITTEN)),
        ("the original", OTHER_CUSTOMER, |desk| desk.write(OTHER_CUSTOMER, WRITTEN)),
        ("a file with the name of another one", "Sample.Library/Models/New.cs", |desk| desk.write("Sample.Library/Models/New.cs", WRITTEN)),
        ("unsaved edits in the file to replace", CUSTOMER, |desk| desk.desk.edit(CUSTOMER)),
    ];
    for ((case, place, change), is_cut) in cases.into_iter().flat_map(|case| [(case, false), (case, true)]) {
        // Arrange
        let desk = PasteDesk::new().expect("the shell can be set up");
        desk.put(&[OTHER_CUSTOMER, NEW_FILE], is_cut);
        desk.paste(MODELS);
        let asked = desk.desk.number();
        change(&desk);
        let written = desk.text(place);

        // Act
        desk.answer("replace");

        // Assert
        assert!(!asked.is_empty(), "case: {case}: the person was asked");
        assert_eq!(desk.text(place), written, "case: {case}, cut: {is_cut}: {}", desk.desk.shell.failure());
        let pasted = desk.all_texts().into_values().filter(|text| text == NEW_TEXT).count();
        assert!(pasted >= if place == OTHER_CUSTOMER { 1 } else { 2 }, "case: {case}, cut: {is_cut}: no original is lost");
    }
}

/// Covers FILEOP-094 and FILEOP-122: the project file has unsaved edits and would change, so Rustide asks before anything is pasted. Cancel leaves everything
/// as it is.
#[test]
fn paste_when_the_project_file_has_unsaved_edits_should_ask_before_anything_happens() {
    for is_cut in [false, true] {
        // Arrange
        let desk = PasteDesk::new().expect("the shell can be set up");
        desk.load_again();
        desk.desk.edit("Sample.Listing/Sample.Listing.csproj");
        desk.put(&[NEW_FILE], is_cut);
        let before = desk.all_texts();

        // Act
        desk.paste(LISTING);
        let (asked, while_asking) = (desk.question(), desk.all_texts());
        desk.answer("cancel");

        // Assert
        assert_eq!(asked.get("kind"), Some(&json!("solution-explorer.save-project-file")), "cut: {is_cut}: {asked}");
        assert_eq!((&while_asking, &desk.all_texts()), (&before, &before), "cut: {is_cut}");
        assert_eq!(desk.desk.shell.files.results(), ["stopped"], "cut: {is_cut}");
    }
}
