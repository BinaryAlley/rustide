//! Integration tests for the one way out of Rustide: what features finish before it ends (specs/shell/exiting.md). gpui's test platform cannot quit, so the
//! tests look at [`ExitProgress::Ended`], which holds from the moment when nothing more is waited for.

use std::{array, cell::Cell, fs, rc::Rc, time::Duration};

use gpui::{App, TestAppContext, TestDispatcher, VisualTestContext};
use rustide_commands::{Command, CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_user_interface::{
    CommandDispatcher, ExitProgress, ExitWork, FLOAT, QuestionError, QuestionService, RegistrationError, Setting, SettingsRegistry, exit_rustide, exit_works,
    register_exit_work,
};
use serde_json::{Value, json};

use crate::{
    asked_questions::{AskedQuestions, SAVE, is_question_open, question_of},
    file_command_shell::{EXPLORER, FileCommandShell},
    finishing_feature::{FinishingFeature, exit, pass, progress},
    log_lines::LogLines,
};

/// The longest time a feature may ask for.
const LONGEST: Duration = Duration::from_secs(10);

/// File > Exit.
const EXIT: &str = "file.exit";

/// What every command says once Rustide is exiting.
const EXITING: &str = "Rustide is exiting.";

/// Returns an outcome that says only that Rustide is exiting.
fn refused() -> CommandOutcome {
    CommandOutcome::Failed { message: EXITING.to_owned() }
}

/// Returns work called `name` that may take `limit` and has nothing to do.
fn nothing_to_do(name: &'static str, limit: Duration) -> ExitWork {
    ExitWork { name, limit, finish: Rc::new(|_: &mut App| gpui::Task::ready(Ok(()))) }
}

/// Covers EXITING-010 and EXITING-011: every registration has a name of its own and a limit that lets Rustide end.
#[test]
fn register_exit_work_when_called_should_keep_the_name_and_the_limit_and_refuse_what_cannot_be() {
    // Arrange
    let context = TestAppContext::single();
    let before = context.read(exit_works);
    let too_long = LONGEST + Duration::from_millis(1);
    let works = [nothing_to_do("first", Duration::from_secs(1)), nothing_to_do("longest", LONGEST)];
    let wrong = [nothing_to_do("first", Duration::from_secs(2)), nothing_to_do("too long", too_long), nothing_to_do("endless", Duration::MAX)];

    // Act
    let accepted = works.map(|work| context.update(|app| register_exit_work(app, work)));
    let rejected = wrong.map(|work| context.update(|app| register_exit_work(app, work)));

    // Assert
    assert_eq!(before, Vec::new());
    assert_eq!(accepted, [Ok(()), Ok(())]);
    let expected = [
        Err(RegistrationError::DuplicateExitWork { name: "first" }),
        Err(RegistrationError::ExitLimitTooLong { name: "too long", limit: too_long }),
        Err(RegistrationError::ExitLimitTooLong { name: "endless", limit: Duration::MAX }),
    ];
    assert_eq!(rejected, expected);
    assert_eq!(context.read(exit_works), [("first", Duration::from_secs(1)), ("longest", LONGEST)]);
}

/// Covers EXITING-004: with nothing registered, or nothing left to finish, no time passes.
#[test]
fn exit_rustide_when_nothing_has_to_be_finished_should_end_without_a_pause() {
    for registered in [&[][..], &["idle", "also idle"]] {
        // Arrange
        let context = TestAppContext::single();
        for name in registered {
            context.update(|app| register_exit_work(app, nothing_to_do(name, LONGEST))).expect("the name is new");
        }
        let (before, started_at) = (progress(&context), context.executor().now());

        // Act
        exit(&context);

        // Assert
        assert_eq!(before, ExitProgress::Running, "{registered:?}");
        assert_eq!(progress(&context), ExitProgress::Ended, "{registered:?}");
        assert_eq!(context.executor().now(), started_at, "{registered:?}");
    }
}

/// Covers EXITING-010: all begin at once, none waits for another, and the last one ends it.
#[test]
fn exit_rustide_when_several_features_have_to_finish_should_begin_all_at_once_and_end_with_the_last() {
    // Arrange
    let context = TestAppContext::single();
    let features = ["first", "second", "third"].map(|name| FinishingFeature::register(&context, name, LONGEST).expect("the name is new"));
    let begun_before: Vec<usize> = features.iter().map(FinishingFeature::begun_count).collect();

    // Act
    exit(&context);

    // Assert
    assert_eq!(begun_before, [0, 0, 0]);
    assert_eq!(features.iter().map(FinishingFeature::begun_count).collect::<Vec<_>>(), [1, 1, 1], "all begin although none has finished");
    for index in [1, 0] {
        features[index].end(&context, Ok(()));
        assert_eq!(progress(&context), ExitProgress::Finishing, "feature {index} was not the last one");
    }
    features[2].end(&context, Ok(()));
    assert_eq!(progress(&context), ExitProgress::Ended);
}

/// A feature in a test about limits: its limit and when it finishes, if ever, both in seconds.
type Timed = (u64, Option<u64>);

/// Covers EXITING-010 and EXITING-011: each feature has its own limit, which begins when Rustide exits and takes no time from another.
#[test]
fn exit_rustide_when_features_take_long_should_end_with_the_last_one_or_its_limit() {
    // Arrange
    let cases: [(&str, &[Timed], u64); 7] = [
        ("one that never ends", &[(5, None)], 5),
        ("one that ends in time", &[(10, Some(2))], 2),
        ("limits that run side by side", &[(3, None), (10, None)], 10),
        ("a short limit does not end a longer work", &[(3, None), (10, Some(6))], 6),
        ("a long limit does not hold what has ended", &[(10, Some(2)), (4, Some(3))], 3),
        ("the order does not count", &[(10, Some(6)), (3, None)], 6),
        ("what ends after its limit does not count", &[(3, Some(5)), (4, None)], 4),
    ];

    for (case, timed, expected) in cases {
        let context = TestAppContext::single();
        let names = ["first", "second"];
        let features: Vec<(FinishingFeature, Option<u64>)> = names
            .into_iter()
            .zip(timed)
            .map(|(name, (limit, ends_at))| (FinishingFeature::register(&context, name, Duration::from_secs(*limit)).expect("the name is new"), *ends_at))
            .collect();

        // Act
        exit(&context);
        let mut ended_at = None;
        for second in 1..=LONGEST.as_secs() {
            pass(&context, 1);
            for (feature, _) in features.iter().filter(|(_, ends_at)| *ends_at == Some(second)) {
                feature.end(&context, Ok(()));
            }
            if progress(&context) == ExitProgress::Ended {
                ended_at = Some(second);
                break;
            }
        }

        // Assert
        assert_eq!(ended_at, Some(expected), "case: {case}");
    }
}

/// Covers EXITING-011 and GITBASE-095: what is over its limit is not stopped, as long as Rustide still waits for something else.
#[test]
fn exit_rustide_when_a_feature_is_over_its_limit_should_let_it_go_on() {
    // Arrange
    let context = TestAppContext::single();
    let slow = FinishingFeature::register(&context, "slow", Duration::from_secs(2)).expect("the name is new");
    let patient = FinishingFeature::register(&context, "patient", LONGEST).expect("the name is new");
    exit(&context);
    pass(&context, 4);

    // Act
    slow.end(&context, Ok(()));

    // Assert
    assert_eq!(slow.ended(), Some(Ok(())), "it was not thrown away at its limit");
    assert_eq!((patient.ended(), progress(&context)), (None, ExitProgress::Finishing));
}

/// Covers EXITING-012: a failure ends only its own feature, and the log names that one and those over their limits.
#[test]
fn exit_rustide_when_a_feature_fails_or_never_ends_should_wait_for_the_others_and_log_which() {
    // Arrange
    let log = LogLines::collect();
    let context = TestAppContext::single();
    let failing = FinishingFeature::register(&context, "Broken feature", LONGEST).expect("the name is new");
    let _endless = FinishingFeature::register(&context, "Endless feature", Duration::from_secs(3)).expect("the name is new");
    let good = FinishingFeature::register(&context, "Good feature", LONGEST).expect("the name is new");
    exit(&context);

    // Act
    failing.end(&context, Err("the disk is full".to_owned()));
    let after_failure = progress(&context);
    pass(&context, 4);
    let after_limit = progress(&context);
    good.end(&context, Ok(()));

    // Assert
    assert_eq!((after_failure, after_limit), (ExitProgress::Finishing, ExitProgress::Finishing));
    assert_eq!((good.ended(), progress(&context)), (Some(Ok(())), ExitProgress::Ended));
    let lines = log.take();
    let count_naming = |text: &str| lines.iter().filter(|line| line.contains(text)).count();
    assert!(lines.iter().any(|line| line.contains("Broken feature") && line.contains("the disk is full")), "{lines:?}");
    assert_eq!(["Broken feature", "Endless feature", "Good feature"].map(count_naming), [1, 1, 0], "{lines:?}");
}

/// Covers the edge case of work that a feature starts while it finishes: it belongs to what is waited for.
#[test]
fn exit_rustide_when_a_feature_starts_work_while_it_finishes_should_wait_for_that_too() {
    // Arrange
    let context = TestAppContext::single();
    let (first_gate, first) = async_channel::bounded::<()>(1);
    let (second_gate, second) = async_channel::bounded::<()>(1);
    let finish = Rc::new(move |app: &mut App| {
        let (first, second) = (first.clone(), second.clone());
        app.spawn(async move |task_app| {
            let _opened = first.recv().await;
            let next_step = task_app.background_executor().spawn(async move { second.recv().await });
            next_step.await.map_err(|error| error.to_string())
        })
    });
    context.update(|app| register_exit_work(app, ExitWork { name: "commit", limit: LONGEST, finish })).expect("the name is new");
    exit(&context);

    // Act
    first_gate.try_send(()).expect("the feature waits for it");
    context.run_until_parked();
    let between = progress(&context);
    second_gate.try_send(()).expect("the second step waits for it");
    context.run_until_parked();

    // Assert
    assert_eq!((between, progress(&context)), (ExitProgress::Finishing, ExitProgress::Ended));
}

/// Covers EXITING-003: exiting again asks nobody again and gives nobody more time.
#[test]
fn exit_rustide_when_rustide_is_exiting_should_change_nothing() {
    // Arrange
    let context = TestAppContext::single();
    let feature = FinishingFeature::register(&context, "feature", Duration::from_secs(4)).expect("the name is new");
    exit(&context);
    pass(&context, 3);

    // Act
    exit(&context);
    let while_finishing = (feature.begun_count(), progress(&context));
    pass(&context, 1);
    let at_the_limit = progress(&context);
    exit(&context);

    // Assert
    assert_eq!(while_finishing, (1, ExitProgress::Finishing));
    assert_eq!(at_the_limit, ExitProgress::Ended, "the limit counts from the first time");
    assert_eq!((feature.begun_count(), progress(&context)), (1, ExitProgress::Ended));
}

/// Covers EXITING-003: nothing new starts, for people and agents, until the process has ended.
#[test]
fn run_when_rustide_is_exiting_should_do_nothing_and_say_so() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let feature = FinishingFeature::register(&shell.context, "feature", LONGEST).expect("the name is new");
    let run_count: Rc<Cell<usize>> = Rc::default();
    let counted = Rc::clone(&run_count);
    let counting = CommandId::new("test.count");
    shell
        .context
        .update(|app| {
            let count = Rc::new(move |_: &CommandArguments, _: &mut App| {
                counted.set(counted.get() + 1);
                Ok(())
            });
            CommandDispatcher::register(app, Command::new(counting, "Count"), Some(count))
        })
        .expect("the id is new");
    let path = shell.open("exiting.txt");
    exit(&shell.context);
    let try_all = || {
        let by_person = [
            shell.run("test.count", &[]),
            shell.run("window.close-document", &[]),
            shell.run("file.open-file", &[("path", "other.txt")]),
            shell.run("file.save", &[]),
            shell.run(EXIT, &[]),
        ];
        let run = |app: &mut App| CommandDispatcher::run(counting, &CommandArguments::default(), app);
        let by_agent = shell.context.update(|app| CommandDispatcher::run_for(app, CommandOrigin::Agent(None), run));
        (by_person, by_agent)
    };

    // Act
    let while_finishing = try_all();
    feature.end(&shell.context, Ok(()));
    let after_the_end = try_all();

    // Assert
    let expected = (array::from_fn(|_| refused()), refused());
    assert_eq!(while_finishing, expected);
    assert_eq!(after_the_end, expected);
    assert_eq!(run_count.get(), 0);
    assert_eq!(shell.tabs().0, [path], "nothing is opened or closed");
    assert_eq!(feature.begun_count(), 1);
}

/// Covers EXITING-002 and EXITING-003 with QUESTION-051: the open question gets its way out while its window is still there, and no other is asked.
#[test]
fn exit_rustide_when_a_question_is_open_should_give_the_way_out_before_the_windows_close() {
    // Arrange
    let mut shell = FileCommandShell::new().expect("the shell can be set up");
    let _window = shell.open_window();
    let asked = AskedQuestions::with_kinds(&shell.context).expect("the kinds are new");
    let feature = FinishingFeature::register(&shell.context, "feature", LONGEST).expect("the name is new");
    let seen: Rc<Cell<Option<(&'static str, bool)>>> = Rc::default();
    let answered = Rc::clone(&seen);
    shell
        .context
        .update(|app| QuestionService::ask(app, question_of(&SAVE), move |answer, answer_app| answered.set(Some((answer, answer_app.windows().is_empty())))))
        .expect("no question is open");
    shell.context.run_until_parked();

    // Act
    exit(&shell.context);

    // Assert
    assert_eq!(seen.get(), Some(("cancel", false)), "the answer, whether the windows were gone");
    assert!(!is_question_open(&shell.context));
    let again = shell.context.update(|app| asked.ask("again", question_of(&SAVE), app));
    assert_eq!(again, Err(QuestionError::Exiting));
    assert_eq!((feature.begun_count(), progress(&shell.context)), (1, ExitProgress::Finishing));
    assert!(shell.context.windows().is_empty(), "the dialog is gone with the other windows");
}

/// Closes the window of `main` as its close button does: the platform closes it when it may be closed.
fn close_by_title_bar(main: &mut VisualTestContext) {
    if main.simulate_close() {
        main.update(|window, _| window.remove_window());
    }
}

/// Covers EXITING-001 and EXITING-002: every way out ends in the same place, and all windows close at once, while a feature still finishes.
#[test]
fn exit_rustide_when_reached_by_any_way_out_should_close_all_windows_and_wait_for_the_features() {
    for way in ["the command", "the title bar", "Save", "Don't Save", "Don't Save with the keyboard", "a direct call"] {
        // Arrange
        let mut shell = FileCommandShell::new().expect("the shell can be set up");
        let mut main = shell.open_window();
        shell.run(FLOAT.as_str(), &[("toolWindow", EXPLORER.as_str())]);
        let path = shell.open("way-out.txt");
        let feature = FinishingFeature::register(&shell.context, "feature", LONGEST).expect("the name is new");
        let window_count = shell.context.windows().len();
        let answer_with = |answer: &str| {
            shell.change(&path);
            shell.run(EXIT, &[]);
            let number = shell.state("shell.question")["id"].to_string();
            shell.run("window.answer-question", &[("question", &number), ("answer", answer)]);
        };

        // Act
        match way {
            "the command" => drop(shell.run(EXIT, &[])),
            "the title bar" => close_by_title_bar(&mut main),
            "Save" => answer_with("save"),
            "Don't Save" => answer_with("dont-save"),
            "Don't Save with the keyboard" => {
                let known = shell.context.windows();
                shell.change(&path);
                shell.run(EXIT, &[]);
                let opened = shell.context.windows().into_iter().find(|handle| !known.contains(handle)).expect("the dialog opens");
                let mut dialog = VisualTestContext::from_window(opened, &shell.context);
                dialog.simulate_keystrokes("tab");
                // The window goes away with the key, so the rest goes through the app.
                dialog.simulate_keystrokes("enter");
            }
            _ => exit(&shell.context),
        }
        shell.context.run_until_parked();

        // Assert
        assert_eq!(window_count, 2, "{way}: the main window and the floating one were open");
        assert!(shell.context.windows().is_empty(), "{way}: a window is left");
        assert_eq!((feature.begun_count(), progress(&shell.context)), (1, ExitProgress::Finishing), "{way}");
        feature.end(&shell.context, Ok(()));
        assert_eq!(progress(&shell.context), ExitProgress::Ended, "{way}");
    }
}

/// Covers EXITING-001 with QUESTION-021: a way out that the user takes back begins nothing.
#[test]
fn exit_rustide_when_the_user_cancels_the_question_before_should_not_have_begun() {
    // Arrange
    let mut shell = FileCommandShell::new().expect("the shell can be set up");
    let _main = shell.open_window();
    let path = shell.open("stays.txt");
    let feature = FinishingFeature::register(&shell.context, "feature", LONGEST).expect("the name is new");
    shell.change(&path);

    // Act
    shell.run(EXIT, &[]);
    let while_open = (feature.begun_count(), progress(&shell.context));
    let number = shell.state("shell.question")["id"].to_string();
    shell.run("window.answer-question", &[("question", &number), ("answer", "cancel")]);

    // Assert
    assert_eq!(while_open, (0, ExitProgress::Running), "nothing begins before the answer");
    assert_eq!((feature.begun_count(), progress(&shell.context)), (0, ExitProgress::Running));
    assert_eq!(shell.context.windows().len(), 1);
    assert_eq!(shell.run("file.save", &[]), CommandOutcome::Completed, "Rustide goes on as before");
}

/// Covers EXITING-014: when the operating system ends Rustide, the same begins, and it does not begin a second time after the usual way out.
#[test]
fn quit_when_the_system_ends_rustide_should_ask_every_feature_once() {
    for has_exited in [false, true] {
        // Arrange
        let context = TestAppContext::single();
        let features = ["first", "second"].map(|name| FinishingFeature::register(&context, name, LONGEST).expect("the name is new"));
        if has_exited {
            exit(&context);
            pass(&context, 1);
        }

        // Act
        context.quit();

        // Assert
        assert_eq!(features.each_ref().map(FinishingFeature::begun_count), [1, 1], "had exited before: {has_exited}");
    }
}

/// Covers EXITING-011, EXITING-013 and the edge case of a document whose saving still runs: whether the question or the waiting covers it, Rustide does not end
/// before the file is written.
#[test]
fn exit_when_a_document_is_being_saved_should_not_end_before_it_is_written() {
    for is_saved_by_save_all in [false, true] {
        // Arrange
        let shell = FileCommandShell::new().expect("the shell can be set up");
        let path = shell.open("slow-disk.txt");
        shell.change(&path);
        let gate = shell.hold_saving(&path);
        shell.run(if is_saved_by_save_all { "file.save-all" } else { "file.save" }, &[]);

        // Act
        shell.run(EXIT, &[]);
        let while_saving = progress(&shell.context);
        pass(&shell.context, 9);
        let shortly_before_the_limit = progress(&shell.context);
        drop(gate);
        shell.context.run_until_parked();
        if is_question_open(&shell.context) {
            let number = shell.state("shell.question")["id"].to_string();
            shell.run("window.answer-question", &[("question", &number), ("answer", "save")]);
        }

        // Assert
        assert_ne!(while_saving, ExitProgress::Ended, "Save All: {is_saved_by_save_all}");
        assert_ne!(shortly_before_the_limit, ExitProgress::Ended, "Save All: {is_saved_by_save_all}");
        assert_eq!(progress(&shell.context), ExitProgress::Ended, "Save All: {is_saved_by_save_all}");
        assert_eq!(shell.changes_and_saves(&path).map(|(is_changed, _)| is_changed), Some(false), "Save All: {is_saved_by_save_all}");
    }
}

/// A setting of the tests.
const SIZE: Setting<u32> = Setting { name: "test.size", default: 10, description: "The size." };

/// Covers EXITING-011 and EXITING-013: a choice made right before is in the file when Rustide ends, without the usual delay, and a file that cannot be written
/// does not keep it from ending.
#[test]
fn exit_rustide_when_a_setting_is_not_written_yet_should_write_it_before_it_ends() {
    let cases = [("after the start", true, true), ("while the file is read", false, true), ("to a file that cannot be written", true, false)];
    // The seed decides which of the tasks that could run does, so that a file that is written only by luck is found out.
    for ((case, reads_first, can_write), seed) in cases.into_iter().flat_map(|case| (0..100).map(move |seed| (case, seed))) {
        // Arrange
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        let file = folder.path().join("settings.json");
        if !can_write {
            fs::create_dir_all(&file).expect("a folder can be in the way");
        }
        let context = TestAppContext::build(TestDispatcher::new(seed), None);
        let registered = context.update(|app| {
            SettingsRegistry::start(app, Some(folder.path().to_path_buf()));
            SettingsRegistry::register(app, &SIZE)
        });
        if reads_first {
            context.run_until_parked();
        }
        context.update(|app| SettingsRegistry::set(app, &SIZE, 20));
        let exits_at = context.executor().now();

        // Act
        context.update(exit_rustide);
        while progress(&context) != ExitProgress::Ended && context.executor().tick() {
            // One task at a time, so that nothing of what Rustide did not wait for runs before the file is looked at.
        }
        let written = fs::read(&file).ok().and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok());

        // Assert
        assert_eq!(registered, Ok(()));
        assert!(context.read(exit_works).iter().any(|(_, limit)| *limit == LONGEST), "case: {case}, seed: {seed}: the settings have ten seconds");
        assert_eq!((progress(&context), context.executor().now()), (ExitProgress::Ended, exits_at), "case: {case}, seed: {seed}");
        assert_eq!(written, can_write.then(|| json!({ "test.size": 20 })), "case: {case}, seed: {seed}");
    }
}
