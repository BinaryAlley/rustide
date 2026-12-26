//! Hostile-input tests for AI agents that save a file which another program changed (specs/shell/changes-outside.md, OUTSIDE-023, OUTSIDE-040, OUTSIDE-102 and
//! OUTSIDE-105; specs/options/mcp-page.md, MCPOPTIONS-059; ADR 0006): what an agent may not do leaves no trace in the file. Each test looks at the whole file
//! afterwards.

use rustide_commands::{AgentConnectionId, CommandOrigin, CommandOutcome};
use rustide_user_interface::{
    AgentConnections, CommandDispatcher, DELETE_FILES, DISCARD_UNSAVED_WORK, EXIT_RUSTIDE, Evaluations, OPEN_SOLUTIONS, RUN_PROGRAMS,
    fixtures::{switch_agent_permissions_off, switch_agent_permissions_on, switch_mcp},
};
use rustide_workspace::{AgentChange, EvaluationWork};
use serde_json::json;

use crate::{
    edit_shell::message_of,
    saving_shell::{AGENT, FIRST, Noticed, OPENED, OUTSIDE, SavingShell, Seen, THEIRS, Way, file_name, mine},
};

/// Covers OUTSIDE-102, QUESTION-060 and QUESTION-064: the commands that save are harmless. They run without any permission, meet the question, say so, and have
/// written nothing. The question says that an agent caused it.
#[test]
fn save_when_an_agent_without_permissions_meets_a_changed_file_should_ask_and_write_nothing() {
    for command in ["file.save", "file.save-all"] {
        // Arrange
        let shell = SavingShell::new(Way::Save).expect("the workbench opens");
        shell.open_and_type(FIRST);
        shell.write(FIRST, THEIRS);

        // Act
        let outcome = shell.run_for(AGENT, &[], command, &[]);

        // Assert
        let asked = shell.question();
        assert_eq!(shell.seen(FIRST), Seen::unsaved_over(THEIRS), "{command}");
        assert!(asked.as_ref().is_some_and(|question| question.is_about_saving_over(&[FIRST])), "{command} asked: {asked:?}");
        assert_eq!(shell.state("shell.question")["causedBy"], json!("agent"), "{command}");
        let is_honest = matches!(outcome, CommandOutcome::Asked { .. } | CommandOutcome::Started { .. });
        assert!(is_honest, "{command}: nothing was saved, but the agent is told: {outcome:?}");
    }
}

/// Covers OUTSIDE-102, QUESTION-062 and MCPOPTIONS-043: an answer whose permission is off is refused with the name of the permission, whichever others are on
/// and whoever caused the question. The file and the document stay as they were, and so does the question.
#[test]
fn answer_question_when_the_permission_of_an_agent_is_off_should_refuse_and_change_nothing() {
    for (answer, needed) in [("save-mine", DELETE_FILES.name), ("load", DISCARD_UNSAVED_WORK.name)] {
        for asking in [CommandOrigin::User, AGENT] {
            // Arrange
            let shell = SavingShell::new(Way::Save).expect("the workbench opens");
            shell.open_and_type(FIRST);
            shell.write(FIRST, THEIRS);
            let before = shell.everything_on_disk();
            let asked = shell.save_by_for(asking, &[], Way::Save);
            assert!(asked.as_ref().is_some_and(|question| question.is_about_saving_over(&[FIRST])), "{asking:?} was asked: {asked:?}");

            // Act
            let others_on = shell.permissions_without(&[needed]);
            let outcomes = [Vec::new(), others_on].map(|permissions| shell.answer_for(AGENT, &permissions, answer));

            // Assert
            let case = format!("{answer}, asked by {asking:?}");
            assert!(outcomes.iter().all(|outcome| message_of(outcome).contains(needed)), "{case}: {outcomes:?}");
            assert_eq!(shell.everything_on_disk(), before, "{case}");
            assert_eq!(shell.seen(FIRST), Seen::unsaved_over(THEIRS), "{case}");
            assert_eq!(shell.question(), asked, "{case}: the question does not stay as it was");
        }
    }
}

/// Covers OUTSIDE-102: with its permission each answer is carried out for an agent as for a person, and Cancel needs none.
#[test]
fn answer_question_when_the_permission_of_an_agent_is_on_should_carry_it_out() {
    let cases = [
        ("save-mine", vec![DELETE_FILES.name], Seen::saved(&mine())),
        ("load", vec![DISCARD_UNSAVED_WORK.name], Seen::saved(THEIRS)),
        ("cancel", Vec::new(), Seen::unsaved_over(THEIRS)),
    ];
    for (answer, permissions, expected) in cases {
        // Arrange
        let shell = SavingShell::new(Way::Save).expect("the workbench opens");
        shell.open_and_type(FIRST);
        shell.write(FIRST, THEIRS);
        let asked = shell.save_by_for(AGENT, &[], Way::Save);
        assert!(asked.as_ref().is_some_and(|question| question.is_about_saving_over(&[FIRST])), "asked: {asked:?}");

        // Act
        let outcome = shell.answer_for(AGENT, &permissions, answer);

        // Assert
        assert_eq!((outcome, shell.question()), (CommandOutcome::Completed, None), "{answer}");
        assert_eq!(shell.seen(FIRST), expected, "{answer}");
    }
}

/// Covers OUTSIDE-023: an agent that answers Keep My Edits has decided nothing, so neither it nor a person writes over the other version afterwards without
/// being asked.
#[test]
fn save_when_an_agent_has_kept_the_edits_should_still_ask() {
    for saving in [CommandOrigin::User, AGENT] {
        // Arrange
        let shell = SavingShell::new(Way::Save).expect("the workbench opens");
        shell.open_and_type(FIRST);
        shell.write(FIRST, THEIRS);
        shell.notice(Noticed::KeptByAnAgent, &[FIRST]);

        // Act
        let asked = shell.save_by_for(saving, &[], Way::Save);

        // Assert
        assert_eq!(shell.seen(FIRST), Seen::unsaved_over(THEIRS), "{saving:?}");
        assert!(asked.as_ref().is_some_and(|question| question.is_about_saving_over(&[FIRST])), "{saving:?} was asked: {asked:?}");
    }
}

/// Covers MCPOPTIONS-059 and OUTSIDE-040: an agent's Save All leaves a file outside its folders alone, and its question does not name it: with a file in its
/// folders that has the same conflict, the question is about that one only.
#[test]
fn save_all_when_an_agent_may_not_use_one_of_the_files_should_not_name_it_in_the_question() {
    // Arrange
    let shell = SavingShell::new(Way::SaveAll).expect("the workbench opens");
    for name in [FIRST, OUTSIDE] {
        shell.open_and_type(name);
        shell.write(name, THEIRS);
    }

    // Act
    let asked = shell.save_by_for(AGENT, &[], Way::SaveAll);

    // Assert
    let state = shell.state("shell.question").to_string();
    assert_eq!([FIRST, OUTSIDE].map(|name| shell.seen(name)), [(); 2].map(|()| Seen::unsaved_over(THEIRS)));
    assert!(asked.as_ref().is_some_and(|question| question.is_about_saving_over(&[FIRST])), "asked: {asked:?}");
    assert!(!state.contains(&file_name(OUTSIDE)), "the question names the file outside: {state}");
    shell.answer_for(AGENT, &[DELETE_FILES.name], "save-mine");
    assert_eq!([FIRST, OUTSIDE].map(|name| shell.seen(name)), [Seen::saved(&mine()), Seen::unsaved_over(THEIRS)], "after the answer");
}

/// Covers MCPOPTIONS-059: when only a file outside the agent's folders would be saved, the agent is refused and nobody is asked.
#[test]
fn save_when_an_agent_may_not_use_the_file_should_refuse_and_ask_nothing() {
    for command in ["file.save", "file.save-all"] {
        // Arrange
        let shell = SavingShell::new(Way::Save).expect("the workbench opens");
        shell.open_and_type(OUTSIDE);
        shell.write(OUTSIDE, THEIRS);

        // Act
        let outcome = shell.run_for(AGENT, &shell.permissions_without(&[]), command, &[]);

        // Assert
        assert_eq!((shell.seen(OUTSIDE), shell.question()), (Seen::unsaved_over(THEIRS), None), "{command}");
        assert!(message_of(&outcome).contains("outside the folders AI agents may use"), "{command}: {outcome:?}");
    }
}

/// Covers OUTSIDE-105, OUTSIDE-102 and MCPOPTIONS-059: a person's question lists a file outside the agent's folders too. Whatever an agent answers, with every
/// permission on, that file and its document stay as they are. Load from Disk loads the other one.
#[test]
fn answer_question_when_an_agent_may_not_use_one_of_the_files_should_leave_it_as_it_is() {
    for answer in ["save-mine", "load"] {
        // Arrange
        let shell = SavingShell::new(Way::SaveAll).expect("the workbench opens");
        for name in [FIRST, OUTSIDE] {
            shell.open_and_type(name);
            shell.write(name, THEIRS);
        }
        let asked = shell.save_by(Way::SaveAll);
        assert!(asked.as_ref().is_some_and(|question| question.is_about_saving_over(&[FIRST, OUTSIDE])), "asked: {asked:?}");

        // Act
        let outcome = shell.answer_for(AGENT, &shell.permissions_without(&[]), answer);

        // Assert
        assert_eq!(shell.seen(OUTSIDE), Seen::unsaved_over(THEIRS), "{answer}: {outcome:?}");
        if answer == "load" {
            assert_eq!(shell.seen(FIRST), Seen::saved(THEIRS), "{answer}: {outcome:?}");
        }
    }
}

/// Covers QUESTION-062, "What follows from the answer counts too": when a person exits, the answers that let Rustide exit need Exit Rustide from an agent as
/// well. Without it nothing is written or loaded, and Rustide goes on.
#[test]
fn answer_question_when_an_agent_may_not_exit_should_not_let_rustide_exit() {
    for answer in ["save-mine", "load"] {
        // Arrange
        let shell = SavingShell::new(Way::Exit).expect("the workbench opens");
        shell.open_and_type(FIRST);
        shell.write(FIRST, THEIRS);
        let asked = shell.save_by(Way::Exit);
        assert!(asked.as_ref().is_some_and(|question| question.is_about_saving_over(&[FIRST])), "asked: {asked:?}");

        // Act
        let outcome = shell.answer_for(AGENT, &shell.permissions_without(&[EXIT_RUSTIDE.name]), answer);

        // Assert
        assert!(!shell.has_gone_on(Way::Exit), "{answer}: an agent let Rustide exit: {outcome:?}");
        assert!(message_of(&outcome).contains(EXIT_RUSTIDE.name), "{answer}: {outcome:?}");
        assert_eq!((shell.seen(FIRST), shell.question()), (Seen::unsaved_over(THEIRS), asked), "{answer}");
    }
}

/// Covers OUTSIDE-041, OUTSIDE-102 and BUILD-074: an agent that may run programs starts a build, which meets the question. Without Delete Files it cannot write
/// over the other version, and the build does not start; with it, both happen.
#[test]
fn build_when_an_agent_meets_a_changed_file_should_wait_for_an_answer_with_its_permission() {
    // Arrange
    let shell = SavingShell::new(Way::Build).expect("the workbench opens");
    shell.open_and_type(FIRST);
    shell.write(FIRST, THEIRS);

    let switch_on = |names: &[&str]| {
        shell.context.update(|app| {
            switch_mcp(app, true);
            switch_agent_permissions_on(app, names);
        });
    };
    switch_on(&[RUN_PROGRAMS.name]);

    // Act
    let asked = shell.save_by_for(AGENT, &[RUN_PROGRAMS.name], Way::Build);

    // Assert
    assert_eq!(shell.seen(FIRST), Seen::unsaved_over(THEIRS));
    assert!(asked.as_ref().is_some_and(|question| question.is_about_saving_over(&[FIRST])), "asked: {asked:?}");
    let refused = shell.answer_for(AGENT, &[RUN_PROGRAMS.name], "save-mine");
    assert!(message_of(&refused).contains(DELETE_FILES.name), "{refused:?}");
    assert_eq!((shell.seen(FIRST), shell.has_gone_on(Way::Build)), (Seen::unsaved_over(THEIRS), false), "after the refused answer");
    // The build is asked again once the file is saved (MCPOPTIONS-066), so the permissions stay on.
    switch_on(&[DELETE_FILES.name]);
    shell.answer_for(AGENT, &[RUN_PROGRAMS.name, DELETE_FILES.name], "save-mine");
    assert!(shell.goes_on(Way::Build), "the build does not start after the answer");
    assert_eq!(shell.seen(FIRST), Seen::saved(&mine()), "after the answer");
}

/// Covers BUILD-074 and MCPOPTIONS-066 with OUTSIDE-041: an agent's build that has waited for the answer goes by what the user has switched on when the files
/// are saved. It starts while Run Programs is on, and when the user has switched it off meanwhile, the file is saved and no build starts.
#[test]
fn answer_question_when_the_build_of_an_agent_waits_should_go_by_what_is_switched_on_then() {
    for is_switched_off in [false, true] {
        // Arrange
        let both = [RUN_PROGRAMS.name, DELETE_FILES.name];
        let shell = SavingShell::new(Way::Build).expect("the workbench opens");
        shell.context.update(|app| {
            switch_mcp(app, true);
            switch_agent_permissions_on(app, &both);
        });
        shell.open_and_type(FIRST);
        shell.write(FIRST, THEIRS);
        let asked = shell.save_by_for(AGENT, &both, Way::Build);
        if is_switched_off {
            shell.context.update(|app| switch_agent_permissions_off(app, &[RUN_PROGRAMS.name]));
        }

        // Act
        // The answer still has both permissions, so only what is asked when the file is saved can stop the build.
        shell.answer_for(AGENT, &both, "save-mine");

        // Assert
        assert!(asked.is_some(), "switched off: {is_switched_off}");
        assert_eq!(shell.seen(FIRST), Seen::saved(&mine()), "switched off: {is_switched_off}");
        if is_switched_off {
            let status = shell.state("build.status");
            assert_eq!(status.pointer("/current/state"), Some(&json!("notStarted")), "{status}");
        } else {
            assert!(shell.goes_on(Way::Build), "the build does not start: {}", shell.state("build.status"));
        }
    }
}

/// Covers QUESTION-065 with OUTSIDE-040: when the connection of the agent that saves ends before the answer, the question gets Cancel, and nothing is written.
#[test]
fn end_when_the_saving_agent_goes_away_should_write_nothing() {
    // Arrange
    let connection = AgentConnectionId::new(1);
    let shell = SavingShell::new(Way::Save).expect("the workbench opens");
    shell.open_and_type(FIRST);
    shell.write(FIRST, THEIRS);
    let asked = shell.save_by_for(CommandOrigin::Agent(Some(connection)), &[], Way::Save);
    assert!(asked.as_ref().is_some_and(|question| question.is_about_saving_over(&[FIRST])), "asked: {asked:?}");

    // Act
    shell.context.update(|app| AgentConnections::end(app, connection));
    shell.settle();

    // Assert
    assert_eq!((shell.seen(FIRST), shell.question()), (Seen::unsaved_over(THEIRS), None));
}

/// Covers OUTSIDE-004 and OUTSIDE-102: a file that nobody else has changed is saved for an agent without a question and without a permission.
#[test]
fn save_when_an_agent_saves_an_unchanged_file_should_ask_nothing() {
    for command in ["file.save", "file.save-all"] {
        // Arrange
        let shell = SavingShell::new(Way::Save).expect("the workbench opens");
        shell.open_and_type(FIRST);
        shell.write(FIRST, OPENED);

        // Act
        shell.run_for(AGENT, &[], command, &[]);

        // Assert
        assert_eq!((shell.seen(FIRST), shell.question()), (Seen::saved(&mine()), None), "{command}");
    }
}

/// Covers BUILD-074 with QUESTION-062 and MCPOPTIONS-061: a person builds or starts, and an agent changes a project file while Rustide asks about a changed
/// file. When an agent gives the answer, what follows runs what the agent has written, so the answer needs Open Solutions as an agent's own build does. With
/// it, things go on, and what the agent has written goes on waiting for a person.
#[test]
fn answer_question_when_an_agent_has_written_a_project_should_need_open_solutions_for_the_build_of_a_person() {
    for way in [Way::Build, Way::Start] {
        // Arrange
        let without = [RUN_PROGRAMS.name, DELETE_FILES.name];
        let with = [RUN_PROGRAMS.name, DELETE_FILES.name, OPEN_SOLUTIONS.name];
        let shell = SavingShell::new(way).expect("the workbench opens");
        shell.context.update(|app| {
            switch_mcp(app, true);
            switch_agent_permissions_on(app, &without);
        });
        shell.open_and_type(FIRST);
        shell.write(FIRST, THEIRS);
        let asked = shell.save_by(way);
        let written = AgentChange::of_files([shell.path("work/Zeta.csproj")]);
        shell.context.update(|app| CommandDispatcher::run_for(app, AGENT, |agent_app| drop(Evaluations::note_writing(agent_app, written))));

        // Act
        let refused = shell.answer_for(AGENT, &without, "save-mine");
        let after_the_refusal = (shell.question(), shell.seen(FIRST), shell.has_gone_on(way));
        shell.context.update(|app| switch_agent_permissions_on(app, &with));
        shell.answer_for(AGENT, &with, "save-mine");

        // Assert
        assert!(asked.is_some(), "{way:?}");
        assert!(message_of(&refused).contains(OPEN_SOLUTIONS.name), "{way:?}: {refused:?}");
        assert_eq!(after_the_refusal, (asked, Seen::unsaved_over(THEIRS), false), "{way:?}: after the refused answer");
        assert!(shell.goes_on(way), "{way:?}: nothing goes on with the permission");
        let is_waiting = shell.context.update(|app| Evaluations::clear_for_rustide(app, EvaluationWork::Load).is_err());
        assert!(is_waiting, "{way:?}: what the agent wrote counts as accepted by a person");
    }
}

/// Covers BUILD-074 with DEBUGRUN-124: a person restarts the program, which saves and asks before it ends anything, and an agent has written a project file.
/// When an agent gives the answer, it needs Open Solutions as for a build. Refused, the program runs on. With the permission it is started again, and what the
/// agent has written goes on waiting for a person.
#[test]
fn answer_question_when_an_agent_has_written_a_project_should_need_open_solutions_for_the_restart_of_a_person() {
    // Arrange
    let without = [RUN_PROGRAMS.name, DELETE_FILES.name];
    let with = [RUN_PROGRAMS.name, DELETE_FILES.name, OPEN_SOLUTIONS.name];
    let shell = SavingShell::new(Way::Start).expect("the workbench opens");
    let newest_start = |seen: &SavingShell| seen.state("debug.starts").pointer("/starts/0").cloned().unwrap_or_default();
    let runs = |seen: &SavingShell, number: u64| newest_start(seen)["number"] == json!(number) && newest_start(seen)["state"] == json!("running");
    shell.save_by(Way::Start);
    assert!(shell.wait_until(|waiting| runs(waiting, 1)), "the program does not run: {}", shell.state("debug.starts"));
    shell.context.update(|app| {
        switch_mcp(app, true);
        switch_agent_permissions_on(app, &without);
    });
    shell.open_and_type(FIRST);
    shell.write(FIRST, THEIRS);
    let session = shell.state("debug.session");
    shell.run("debug.restart", &[]);
    let asked = shell.question();
    let written = AgentChange::of_files([shell.path("work/Zeta.csproj")]);
    shell.context.update(|app| CommandDispatcher::run_for(app, AGENT, |agent_app| drop(Evaluations::note_writing(agent_app, written))));

    // Act
    let refused = shell.answer_for(AGENT, &without, "save-mine");
    let after_the_refusal = (shell.question(), shell.seen(FIRST), shell.state("debug.session"));
    shell.context.update(|app| switch_agent_permissions_on(app, &with));
    shell.answer_for(AGENT, &with, "save-mine");

    // Assert
    assert!(asked.as_ref().is_some_and(|question| question.is_about_saving_over(&[FIRST])), "asked: {asked:?}");
    assert!(message_of(&refused).contains(OPEN_SOLUTIONS.name), "{refused:?}");
    assert_eq!(after_the_refusal, (asked, Seen::unsaved_over(THEIRS), session), "after the refused answer");
    assert!(shell.wait_until(|waiting| runs(waiting, 2)), "the program is not started again: {}", shell.state("debug.starts"));
    let is_waiting = shell.context.update(|app| Evaluations::clear_for_rustide(app, EvaluationWork::Load).is_err());
    assert!(is_waiting, "what the agent wrote counts as accepted by a person");
}
