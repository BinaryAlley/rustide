//! Tests of the command that renames the symbol at the caret, with the new name given to it (specs/editor/rename.md).

use std::{fs, path::PathBuf, sync::Arc};

use gpui::VisualTestContext;
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_language::{
    ChangedFile, ChangedPlace, ChangedText, LanguageServiceError, RenameChanges, RenameConflict, RenameObstacle, RenameOverloads, RenamePlace, RenamePlaceKind,
    RenamePlaces, RenameTarget, RenameTypeFile, RenamedFile, RenamedSymbol, Utf16Place, fixtures::FakeLanguageService,
};
use rustide_text::{ByteOffset, TextVersion};
use rustide_user_interface::{CommandDispatcher, LanguageKnowledge};

use crate::{
    editor_fixture::EditorFixture,
    quick_action_menu::{open_document, status_bar},
    quick_actions::select,
    text_surface_shell::SurfaceShell,
};

/// The command that renames.
const RENAME: &str = "edit.rename";

/// The text of the file whose class is renamed.
pub(crate) const CART: &str = "class Cart\n{\n    Cart other;\n}\n";

/// The text of a file that is not open and uses the class.
pub(crate) const SHELF: &str = "class Shelf { Cart cart; }\n";

/// The SHA-256 of [`SHELF`].
const HASH_OF_SHELF: &str = "47cc0840df8067d4a01f5e8cbab413d2b2aa3958621e8b75658b77d75a6acb3b";

/// What is said when an answer cannot be used, or there is none.
const NOT_WORKED_OUT: &str = "The rename could not be worked out.";

/// What is said about a new name that cannot be one.
const NOT_VALID: &str = "The new name is not a valid name.";

/// An editor with [`CART`] open, beside a file with [`SHELF`] that is not.
pub(crate) struct Renaming {
    /// The editor.
    pub(crate) fixture: EditorFixture,
    /// The language, which answers when the test says so.
    pub(crate) service: Arc<FakeLanguageService>,
    /// The open file.
    pub(crate) cart: PathBuf,
    /// The file that is not open.
    pub(crate) shelf: PathBuf,
}

impl Renaming {
    /// Opens the file and puts the caret into the name of its class.
    ///
    /// # Errors
    ///
    /// Returns why the files could not be written or opened.
    pub(crate) fn new() -> Result<Self, String> {
        Self::with(EditorFixture::new()?)
    }

    /// Does what [`Self::new`] does in the main window, which has the shortcuts and the keyboard in the text.
    ///
    /// # Errors
    ///
    /// Returns why the files could not be written or opened.
    pub(crate) fn in_window() -> Result<(Self, VisualTestContext), String> {
        let SurfaceShell { fixture, window, .. } = SurfaceShell::new("Start.txt", "nothing\n")?;
        Ok((Self::with(fixture)?, window))
    }

    /// Opens the file in the editor of `fixture`.
    ///
    /// # Errors
    ///
    /// Returns why the files could not be written or opened.
    fn with(fixture: EditorFixture) -> Result<Self, String> {
        let service = Arc::new(FakeLanguageService::default());
        service.offer_rename();
        fixture.classify_csharp_semantically_with(&service);
        let shelf = fixture.file("Shelf.cs", SHELF)?;
        let cart = fixture.open("Cart.cs", CART)?;
        select(&fixture, 8, 8);
        Ok(Self { fixture, service, cart, shelf })
    }

    /// Runs the command for `origin` with `arguments`.
    pub(crate) fn run_for(&self, origin: CommandOrigin, arguments: &[(&str, &str)]) -> CommandOutcome {
        let arguments = arguments.iter().fold(CommandArguments::default(), |all, (name, value)| all.with(*name, *value));
        let run = |app: &mut gpui::App| CommandDispatcher::run(CommandId::new(RENAME), &arguments, app);
        let outcome = self.fixture.context.update(|app| CommandDispatcher::run_for(app, origin, run));
        self.fixture.settle();
        outcome
    }

    /// Answers the call `call` for the places with the class.
    pub(crate) fn answer_places(&self, call: usize) {
        let symbol = RenamedSymbol {
            name: "Cart".to_owned(),
            range: ByteOffset::new(6)..ByteOffset::new(10),
            overloads: RenameOverloads::None,
            type_file: None,
            files: Vec::new(),
        };
        self.service.answer_rename_places_with(call, Ok(RenamePlaces::Found(symbol)));
        self.fixture.settle();
    }

    /// Answers the call `call` for the places with the class and all three places where its name stands.
    pub(crate) fn answer_all_places(&self, call: usize) {
        self.answer_all_places_with(call, RenameOverloads::None);
    }

    /// Does what [`Self::answer_all_places`] does for a name of which there are `overloads`.
    pub(crate) fn answer_all_places_with(&self, call: usize, overloads: RenameOverloads) {
        self.answer_all_places_of(call, overloads, None);
    }

    /// Does what [`Self::answer_all_places_with`] does for a name whose file is as `type_file` says, if it is that of a type.
    pub(crate) fn answer_all_places_of(&self, call: usize, overloads: RenameOverloads, type_file: Option<RenameTypeFile>) {
        let version = self.service.rename_places_calls().get(call).map_or(TextVersion::new(0), |(snapshot, _)| snapshot.version());
        let place = |start: u32| RenamePlace { range: Utf16Place::new(start)..Utf16Place::new(start + 4), kind: RenamePlaceKind::Code };
        let files = vec![
            RenamedFile { path: self.cart.clone(), text: ChangedText::Open(version), places: vec![place(6), place(17)] },
            RenamedFile { path: self.shelf.clone(), text: ChangedText::Closed(HASH_OF_SHELF.to_owned()), places: vec![place(14)] },
        ];
        let symbol = RenamedSymbol { name: "Cart".to_owned(), range: ByteOffset::new(6)..ByteOffset::new(10), overloads, type_file, files };
        self.service.answer_rename_places_with(call, Ok(RenamePlaces::Found(symbol)));
        self.fixture.settle();
    }

    /// Answers the call `call` for the edits with `answer`.
    pub(crate) fn answer_edits(&self, call: usize, answer: RenameChanges) {
        self.service.answer_rename_with(call, Ok(answer));
        self.fixture.settle();
    }

    /// Returns the text of the open file that the call `call` for the edits was made for.
    fn text_of_call(&self, call: usize) -> ChangedText {
        ChangedText::Open(self.service.rename_calls().get(call).map_or(TextVersion::new(0), |(snapshot, ..)| snapshot.version()))
    }

    /// Returns the edits of the open file that put `new_text` in the place of its two uses of the name, for the call `call`.
    pub(crate) fn cart_edits(&self, call: usize, new_text: &str) -> ChangedFile {
        ChangedFile { path: self.cart.clone(), text: self.text_of_call(call), edits: vec![edit(6, 10, new_text), edit(17, 21, new_text)] }
    }

    /// Returns the edit of the file that is not open which puts `new_text` in the place of the name.
    pub(crate) fn shelf_edits(&self, new_text: &str) -> ChangedFile {
        ChangedFile { path: self.shelf.clone(), text: ChangedText::Closed(HASH_OF_SHELF.to_owned()), edits: vec![edit(14, 18, new_text)] }
    }

    /// Returns the text of the open file and whether it has unsaved changes.
    pub(crate) fn cart_document(&self) -> Option<(String, bool)> {
        open_document(&self.fixture, "Cart.cs")
    }

    /// Returns whether both files are as they were.
    pub(crate) fn is_untouched(&self) -> bool {
        self.cart_document() == Some((CART.to_owned(), false)) && fs::read_to_string(&self.shelf).is_ok_and(|text| text == SHELF)
    }
}

/// Returns an edit that puts `text` in the place of the code units from `start` to `end`.
fn edit(start: u32, end: u32, text: &str) -> ChangedPlace {
    ChangedPlace { range: Utf16Place::new(start)..Utf16Place::new(end), text: text.to_owned() }
}

/// Returns the answer that changes `files` without a conflict.
pub(crate) const fn renamed(files: Vec<ChangedFile>) -> RenameChanges {
    RenameChanges::Renamed { files, conflicts: Vec::new(), has_more_conflicts: false }
}

/// Covers RENAME-004: nothing is renamed and no box opens while the solution is not there, and a rename that was started before stops.
#[test]
fn rename_when_the_solution_is_loading_should_be_refused_and_stop() {
    let loading = "The solution is still loading. Rename when it is there.";
    let cases: [&[(&str, &str)]; 2] = [&[], &[("newName", "Hamper")]];
    for arguments in cases {
        // Arrange
        let renaming = Renaming::new().expect("the file opens");
        renaming.run_for(CommandOrigin::User, arguments);
        let calls = renaming.service.rename_places_calls().len();

        // Act
        renaming.fixture.context.update(|app| LanguageKnowledge::set_loading(app, true));
        renaming.answer_places(0);
        let stopped = status_bar(&renaming.fixture);
        let outcome = renaming.run_for(CommandOrigin::User, arguments);

        // Assert
        assert_eq!((calls, renaming.service.rename_places_calls().len()), (1, 1));
        assert_eq!(stopped, loading);
        assert_eq!(outcome, CommandOutcome::Failed { message: loading.to_owned() });
        assert!(renaming.is_untouched());
    }
}

/// Covers RENAME-019, RENAME-022 and RENAME-023: open files are changed in their documents, closed ones on disk, the caret is behind the name, and one Undo
/// takes everything back.
#[test]
fn rename_when_a_name_is_given_should_change_open_and_closed_files_as_one_step() {
    // Arrange
    let renaming = Renaming::new().expect("the file opens");

    // Act
    let outcome = renaming.run_for(CommandOrigin::User, &[("newName", " Hamper ")]);
    renaming.answer_places(0);
    renaming.answer_edits(0, renamed(vec![renaming.cart_edits(0, "Hamper"), renaming.shelf_edits("Hamper")]));

    // Assert
    let asked = renaming.service.rename_calls().into_iter().map(|(_, target, name)| (target, name)).collect::<Vec<_>>();
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(asked, [(RenameTarget { position: ByteOffset::new(8), ..RenameTarget::default() }, "Hamper".to_owned())]);
    assert_eq!(renaming.cart_document(), Some((CART.replace("Cart", "Hamper"), true)));
    assert_eq!(fs::read_to_string(&renaming.shelf).ok(), Some(SHELF.replace("Cart", "Hamper")));
    assert_eq!(open_document(&renaming.fixture, "Shelf.cs"), None, "no file is opened");
    assert_eq!(renaming.fixture.selection(), (12, 12), "the caret is behind the new name");
    let undo = renaming.fixture.context.read(|app| CommandDispatcher::label(app, CommandId::new("edit.undo-last-global-action")));
    assert!(undo.contains("Rename 'Cart' to 'Hamper'"), "{undo}");
    renaming.fixture.run("edit.undo", &[]);
    assert!(renaming.is_untouched(), "one Undo takes it back");
}

/// Covers RENAME-019: the caret goes behind the name also when the answer writes more in its place, and stays where the user has put it meanwhile.
#[test]
fn rename_when_done_should_put_the_caret_behind_the_name_unless_it_was_moved() {
    for (caret, new_text, expected) in [(6, "Hamper", 12), (10, "@class", 12), (8, "My.Hamper", 15), (17, "Hamper", 25)] {
        // Arrange
        let renaming = Renaming::new().expect("the file opens");
        renaming.run_for(CommandOrigin::User, &[("newName", "Hamper")]);
        renaming.answer_places(0);
        select(&renaming.fixture, caret, caret);

        // Act
        renaming.answer_edits(0, renamed(vec![renaming.cart_edits(0, new_text)]));

        // Assert
        let is_moved_away = caret == 17;
        let (anchor, head) = renaming.fixture.selection();
        assert_eq!(anchor, head);
        if is_moved_away {
            assert!(head > 12, "the caret stays at the other place, not {expected}: {head}");
        } else {
            assert_eq!(head, expected, "{caret} {new_text}");
        }
    }
}

/// Covers RENAME-013, RENAME-023, RENAME-025 and RENAME-028: what cannot be a name, or is not available, fails before anything is asked.
#[test]
fn rename_when_the_arguments_are_wrong_should_fail_without_asking() {
    let long_name = "a".repeat(513);
    let cases: [(&[(&str, &str)], &str); 5] = [
        (&[("newName", "  ")], NOT_VALID),
        (&[("newName", "@")], NOT_VALID),
        (&[("newName", &long_name)], NOT_VALID),
        (&[("newName", "Hamper"), ("renameFile", "maybe")], "renameFile must be true or false, not \"maybe\"."),
        (&[("newName", "Hamper"), ("includeStrings", "1")], "includeStrings must be true or false, not \"1\"."),
    ];
    for (arguments, expected) in cases {
        // Arrange
        let renaming = Renaming::new().expect("the file opens");

        // Act
        let outcome = renaming.run_for(CommandOrigin::User, arguments);

        // Assert
        assert_eq!(outcome, CommandOutcome::Failed { message: expected.to_owned() });
        assert_eq!(renaming.service.rename_places_calls().len(), 0);
        assert_eq!(status_bar(&renaming.fixture), expected);
    }
}

/// Covers RENAME-014 and RENAME-023: the sign before a keyword is not part of the name, and the switches go along.
#[test]
fn rename_when_the_name_has_the_sign_of_a_keyword_should_ask_without_it() {
    // Arrange
    let renaming = Renaming::new().expect("the file opens");

    // Act
    let arguments = [("newName", "@class"), ("includeOverloads", "false"), ("includeComments", "true"), ("includeStrings", "true"), ("renameFile", "false")];
    renaming.run_for(CommandOrigin::User, &arguments);
    renaming.answer_places(0);

    // Assert
    let expected = RenameTarget { position: ByteOffset::new(8), has_overloads: false, has_comments: true, has_strings: true };
    let asked = renaming.service.rename_calls().into_iter().map(|(_, target, name)| (target, name)).collect::<Vec<_>>();
    assert_eq!(asked, [(expected, "class".to_owned())]);
    assert_eq!(renaming.service.rename_places_calls().iter().map(|(_, target)| *target).collect::<Vec<_>>(), [expected]);
}

/// Covers RENAME-019: the old name changes nothing and asks for no edits.
#[test]
fn rename_when_the_name_stays_should_change_nothing() {
    // Arrange
    let renaming = Renaming::new().expect("the file opens");

    // Act
    renaming.run_for(CommandOrigin::User, &[("newName", "Cart")]);
    renaming.answer_places(0);

    // Assert
    assert_eq!(renaming.service.rename_calls().len(), 0);
    assert!(renaming.is_untouched());
}

/// Covers RENAME-003, RENAME-027 and RENAME-033: the status bar says why there is nothing to rename.
#[test]
fn rename_when_there_are_no_places_should_say_why() {
    let failed = || Err(LanguageServiceError::Failed { message: "broken".to_owned() });
    let stopped = || Err(LanguageServiceError::Unavailable { reason: "it has stopped".to_owned() });
    let cases = [
        (Ok(RenamePlaces::NotRenamable(RenameObstacle::NoName)), "There is no name to rename here."),
        (Ok(RenamePlaces::NotRenamable(RenameObstacle::Library("Trim".to_owned()))), "'Trim' comes from a library and cannot be renamed."),
        (Ok(RenamePlaces::TooMany), "Too many places to rename at once."),
        (failed(), NOT_WORKED_OUT),
        (stopped(), "Nothing was renamed: the language service is not available: it has stopped."),
    ];
    for (answer, expected) in cases {
        // Arrange
        let renaming = Renaming::new().expect("the file opens");
        renaming.run_for(CommandOrigin::User, &[("newName", "Hamper")]);

        // Act
        renaming.service.answer_rename_places_with(0, answer);
        renaming.fixture.settle();

        // Assert
        assert_eq!(status_bar(&renaming.fixture), expected);
        assert_eq!(renaming.service.rename_calls().len(), 0);
    }
}

/// Covers RENAME-013, RENAME-023, RENAME-027 and RENAME-033: nothing changes for an answer without edits, or one that cannot be used.
#[test]
fn rename_when_the_edits_cannot_be_made_should_change_nothing_and_say_why() {
    type Answer = fn(&Renaming) -> Result<RenameChanges, LanguageServiceError>;
    let conflicting: Answer = |renaming| {
        let place = |path: &PathBuf, start: u32| RenameConflict { path: path.clone(), range: Utf16Place::new(start)..Utf16Place::new(start + 1) };
        let conflicts = vec![place(&renaming.cart, 17), place(&renaming.shelf, 0)];
        Ok(RenameChanges::Renamed { files: vec![renaming.cart_edits(0, "Hamper")], conflicts, has_more_conflicts: true })
    };
    let never_sent: Answer = |renaming| Ok(renamed(vec![ChangedFile { text: ChangedText::Open(TextVersion::new(9000)), ..renaming.cart_edits(0, "Hamper") }]));
    let outside_text: Answer = |renaming| Ok(renamed(vec![ChangedFile { edits: vec![edit(900, 901, "x")], ..renaming.cart_edits(0, "Hamper") }]));
    let other_text: Answer = |renaming| {
        let shelf = ChangedFile { text: ChangedText::Closed("0".repeat(64)), ..renaming.shelf_edits("Hamper") };
        Ok(renamed(vec![renaming.cart_edits(0, "Hamper"), shelf]))
    };
    let cases: [(Answer, &str); 8] = [
        (|_| Ok(RenameChanges::InvalidName), NOT_VALID),
        (|_| Ok(RenameChanges::TooMany), "Too many places to rename at once."),
        (|_| Ok(renamed(Vec::new())), NOT_WORKED_OUT),
        (|_| Err(LanguageServiceError::Failed { message: "broken".to_owned() }), NOT_WORKED_OUT),
        (conflicting, "Nothing was renamed: 'Hamper' is already used in 'Cart.cs' (line 3), 'Shelf.cs' (line 1) and at other places."),
        (never_sent, NOT_WORKED_OUT),
        (outside_text, NOT_WORKED_OUT),
        (other_text, "Nothing was renamed: 'Shelf.cs' has changed since it was searched."),
    ];
    for (answer, expected) in cases {
        // Arrange
        let renaming = Renaming::new().expect("the file opens");
        renaming.run_for(CommandOrigin::User, &[("newName", "Hamper")]);
        renaming.answer_places(0);

        // Act
        renaming.service.answer_rename_with(0, answer(&renaming));
        renaming.fixture.settle();

        // Assert
        assert_eq!(status_bar(&renaming.fixture), expected);
        assert!(renaming.is_untouched(), "{expected}");
    }
}

/// Covers RENAME-032: a text that changes while the answer is awaited is not renamed.
#[test]
fn rename_when_the_text_changes_meanwhile_should_change_nothing_more() {
    for is_edited_before_places in [true, false] {
        // Arrange
        let renaming = Renaming::new().expect("the file opens");
        renaming.run_for(CommandOrigin::User, &[("newName", "Hamper")]);
        if !is_edited_before_places {
            renaming.answer_places(0);
        }
        let edits = renaming.cart_edits(0, "Hamper");

        // Act
        renaming.fixture.run("editor.insert-text", &[("text", "x")]);
        renaming.answer_places(0);
        renaming.answer_edits(0, renamed(vec![edits, renaming.shelf_edits("Hamper")]));

        // Assert
        assert_eq!(status_bar(&renaming.fixture), "Nothing was renamed: 'Cart.cs' has changed since it was searched.");
        assert_eq!(renaming.cart_document().map(|(text, _)| text), Some(CART.replacen("Cart", "Caxrt", 1)));
        assert_eq!(fs::read_to_string(&renaming.shelf).ok().as_deref(), Some(SHELF));
    }
}

/// Covers RENAME-033: the window has one rename under way, so the next one cancels the requests of the one before, also in another editor.
#[test]
fn rename_when_run_again_should_cancel_the_one_before() {
    // Arrange
    let renaming = Renaming::new().expect("the file opens");
    renaming.run_for(CommandOrigin::User, &[("newName", "Hamper")]);
    renaming.run_for(CommandOrigin::User, &[("newName", "Basket")]);
    renaming.answer_places(1);

    // Act
    renaming.fixture.open("Other.cs", CART).expect("the other file opens");
    renaming.run_for(CommandOrigin::User, &[("newName", "Crate")]);

    // Assert
    let cancelled = [0, 1, 2].map(|call| renaming.service.is_rename_places_cancelled(call));
    assert_eq!(cancelled, [true, false, false]);
    assert!(renaming.service.is_rename_cancelled(0));
}

/// Covers RENAME-001: where the language cannot rename, the command is disabled and says that there is nothing.
#[test]
fn rename_when_the_language_cannot_should_be_refused() {
    // Arrange
    let renaming = Renaming::new().expect("the file opens");
    renaming.fixture.open("Notes.txt", "Cart\n").expect("the text opens");

    // Act
    let outcome = renaming.run_for(CommandOrigin::User, &[("newName", "Hamper")]);

    // Assert
    let is_enabled = renaming.fixture.context.read(|app| CommandDispatcher::is_enabled(app, CommandId::new(RENAME)));
    assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{outcome:?}");
    assert!(!is_enabled);
    assert_eq!(renaming.service.rename_places_calls().len(), 0);
}
