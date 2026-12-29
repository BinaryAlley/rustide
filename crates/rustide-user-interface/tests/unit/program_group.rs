//! Unit tests for [`ProgramGroup`] (specs/debugger/running-and-stepping.md, DEBUGRUN-152 to DEBUGRUN-158): what is done after each thing that happens to the
//! programs of a session, in every order in which their debuggers can tell of it.

use rustide_debug_adapter::PauseReason;

use crate::program_group::{ProgramAction, ProgramGroup, ProgramStanding, ProgramView};

/// The number of the program that was started first.
const FIRST: u64 = 1;

/// The number of the program that was started second.
const SECOND: u64 = 2;

/// Returns the program `number`, which runs and can be paused.
const fn running(number: u64) -> ProgramView {
    ProgramView { number, standing: ProgramStanding::Running { can_be_paused: true } }
}

/// Returns the program `number`, which has paused `pause_count` times and stands still for `reason`.
const fn paused(number: u64, pause_count: u64, reason: PauseReason) -> ProgramView {
    ProgramView { number, standing: ProgramStanding::Paused { pause_count, reason, is_resuming: false } }
}

/// Returns the program `number`, which has paused `pause_count` times and is to run on.
const fn resuming(number: u64, pause_count: u64) -> ProgramView {
    ProgramView { number, standing: ProgramStanding::Paused { pause_count, reason: PauseReason::Breakpoint, is_resuming: true } }
}

/// Returns a group with two programs that run.
fn two_running() -> ProgramGroup {
    let mut group = ProgramGroup::new();
    group.add(FIRST, 0);
    group.add(SECOND, 0);
    group.settle(&[running(FIRST), running(SECOND)]);
    group
}

/// Returns a group whose first program has met a breakpoint, for which the second one was paused.
fn two_paused() -> ProgramGroup {
    let mut group = two_running();
    group.settle(&[paused(FIRST, 1, PauseReason::Breakpoint), running(SECOND)]);
    group.settle(&[paused(FIRST, 1, PauseReason::Breakpoint), paused(SECOND, 1, PauseReason::Requested)]);
    group
}

/// Covers DEBUGRUN-152: with one program nothing is ever done, and its pauses keep their own numbers.
#[test]
fn settle_when_there_is_one_program_should_want_nothing_done() {
    // Arrange
    let mut group = ProgramGroup::new();
    group.add(FIRST, 0);

    // Act
    let actions: Vec<_> = [running(FIRST), paused(FIRST, 1, PauseReason::Breakpoint), resuming(FIRST, 1), running(FIRST)]
        .iter()
        .flat_map(|view| group.settle(&[*view]))
        .collect();

    // Assert
    assert_eq!(actions, []);
    assert_eq!((group.current(), group.has_several(), group.pause_number(5)), (FIRST, false, 5));
}

/// Covers DEBUGRUN-153, DEBUGRUN-154 and DEBUGRUN-155: a program that stops while the others run is shown, the others are paused once, and the place to run to
/// is forgotten.
#[test]
fn settle_when_a_program_stops_should_show_it_and_pause_the_others_once() {
    // Arrange
    let mut group = two_running();
    let views = [running(FIRST), paused(SECOND, 1, PauseReason::Breakpoint)];

    // Act
    let actions = group.settle(&views);
    let again = group.settle(&views);

    // Assert
    assert_eq!(actions, [ProgramAction::Show(SECOND), ProgramAction::ForgetPlaces, ProgramAction::Pause(FIRST)]);
    assert_eq!((again, group.current()), (Vec::new(), SECOND));
}

/// Covers DEBUGRUN-154: a program that comes to run only when the others stand is paused too, once the debugger knows a thread of it.
#[test]
fn settle_when_a_program_comes_to_run_later_should_pause_it_as_soon_as_it_can_be() {
    // Arrange
    let mut group = two_running();
    let stopped = paused(FIRST, 1, PauseReason::Breakpoint);
    let starting = ProgramView { number: SECOND, standing: ProgramStanding::Starting };
    let without_thread = ProgramView { number: SECOND, standing: ProgramStanding::Running { can_be_paused: false } };

    // Act
    let actions = [starting, without_thread, running(SECOND)].map(|second| group.settle(&[stopped, second]));

    // Assert
    assert_eq!(actions, [vec![ProgramAction::ForgetPlaces], Vec::new(), vec![ProgramAction::Pause(SECOND)]]);
}

/// Covers DEBUGRUN-154: with the option off only the program that stopped is paused.
#[test]
fn settle_when_programs_do_not_break_together_should_leave_the_others_running() {
    // Arrange
    let mut group = two_running();
    group.set_breaks_together(false);

    // Act
    let actions = group.settle(&[running(FIRST), paused(SECOND, 1, PauseReason::Breakpoint)]);

    // Assert
    assert_eq!(actions, [ProgramAction::Show(SECOND), ProgramAction::ForgetPlaces]);
}

/// Covers DEBUGRUN-156: of two that stop at the same moment the first one stays, and the other one is shown in place of the next Continue, and only once. A
/// program that was only paused with the others does not wait.
#[test]
fn show_waiting_when_two_have_stopped_at_once_should_show_the_other_one_once() {
    // Arrange
    let mut group = two_running();
    group.settle(&[paused(FIRST, 1, PauseReason::Breakpoint), running(SECOND)]);
    let both = [paused(FIRST, 1, PauseReason::Breakpoint), paused(SECOND, 1, PauseReason::Exception)];
    let mut together = two_paused();

    // Act
    let actions = group.settle(&both);
    let was_waiting = group.is_unseen(SECOND);
    let shown = [group.show_waiting(), group.show_waiting()];

    // Assert
    assert_eq!((actions, was_waiting), (Vec::new(), true));
    assert_eq!((shown, group.current(), group.is_unseen(SECOND)), ([Some(SECOND), None], SECOND, false));
    assert_eq!(together.show_waiting(), None);
}

/// Covers DEBUGRUN-155: a pause that comes when the user has let the session go on already is none, and so is the end of a step that was interrupted.
#[test]
fn settle_when_a_pause_comes_after_the_session_has_gone_on_should_let_that_program_run() {
    for reason in [PauseReason::Requested, PauseReason::Step] {
        // Arrange
        let mut group = two_running();
        group.settle(&[paused(FIRST, 1, PauseReason::Breakpoint), running(SECOND)]);
        group.let_go();

        // Act
        let actions = group.settle(&[resuming(FIRST, 1), paused(SECOND, 1, reason)]);

        // Assert
        assert_eq!((actions, group.current()), (vec![ProgramAction::Resume(SECOND)], FIRST), "{reason:?}");
    }
}

/// Covers DEBUGRUN-155 and DEBUGRUN-156: a program that stops by itself just when it was to be paused has stopped, whatever was asked of it.
#[test]
fn settle_when_an_asked_program_stops_by_itself_should_count_its_own_stop() {
    // Arrange
    let mut group = two_running();
    group.settle(&[paused(FIRST, 1, PauseReason::Breakpoint), running(SECOND)]);
    group.let_go();

    // Act
    let actions = group.settle(&[running(FIRST), paused(SECOND, 1, PauseReason::Breakpoint)]);

    // Assert
    assert_eq!(actions, [ProgramAction::Show(SECOND), ProgramAction::ForgetPlaces, ProgramAction::Pause(FIRST)]);
}

/// Covers DEBUGRUN-155: when the debugger refuses to let the current program go on, the session stands as before, so the others are paused again.
#[test]
fn settle_when_the_current_program_does_not_go_on_should_pause_the_others_again() {
    // Arrange
    let mut group = two_paused();
    group.let_go();
    group.settle(&[resuming(FIRST, 1), resuming(SECOND, 1)]);

    // Act
    let actions = group.settle(&[paused(FIRST, 1, PauseReason::Breakpoint), running(SECOND)]);

    // Assert
    assert_eq!(actions, [ProgramAction::Pause(SECOND)]);
}

/// Covers DEBUGRUN-154: a debugger that refuses to pause its program is not asked again until the session goes on and stops anew.
#[test]
fn take_refusal_when_a_program_cannot_be_paused_should_not_ask_again_before_the_next_stop() {
    // Arrange
    let mut group = two_running();
    let first_stop = [paused(FIRST, 1, PauseReason::Breakpoint), running(SECOND)];
    group.settle(&first_stop);

    // Act
    group.take_refusal(SECOND);
    let refused = group.settle(&first_stop);
    group.let_go();
    group.settle(&[running(FIRST), running(SECOND)]);
    let next_stop = group.settle(&[paused(FIRST, 2, PauseReason::Breakpoint), running(SECOND)]);

    // Assert
    assert_eq!((refused, next_stop), (Vec::new(), vec![ProgramAction::ForgetPlaces, ProgramAction::Pause(SECOND)]));
}

/// Covers DEBUGRUN-154: Break All asks for every running program, whatever the option says, and shows the one that was started first.
#[test]
fn hold_all_when_programs_run_should_return_them_and_show_the_first() {
    // Arrange
    let mut group = two_running();
    group.set_breaks_together(false);
    group.show(SECOND);

    // Act
    let asked = group.hold_all(&[running(FIRST), running(SECOND)]);
    let actions = group.settle(&[paused(FIRST, 1, PauseReason::Requested), paused(SECOND, 1, PauseReason::Requested)]);

    // Assert
    assert_eq!((asked, actions, group.current()), (vec![FIRST, SECOND], Vec::new(), FIRST));
}

/// Covers DEBUGRUN-154: when nothing runs there is nothing to pause, and the current program stays what it is.
#[test]
fn hold_all_when_no_program_runs_should_change_nothing() {
    // Arrange
    let mut group = two_paused();
    group.show(SECOND);

    // Act
    let asked = group.hold_all(&[paused(FIRST, 1, PauseReason::Breakpoint), paused(SECOND, 1, PauseReason::Requested)]);

    // Assert
    assert_eq!((asked, group.current()), (Vec::new(), SECOND));
}

/// Covers DEBUGRUN-153: after the current program comes one that has stopped and was not shown, or else the first that is paused, or else the first. When
/// another one has gone, the current one stays.
#[test]
fn remove_when_a_program_is_gone_should_say_which_is_the_current_one_now() {
    // Arrange
    let third = 3;
    let group_of_three = || {
        let mut group = two_running();
        group.add(third, 0);
        group
    };
    let mut unseen = group_of_three();
    unseen.set_breaks_together(false);
    unseen.settle(&[paused(FIRST, 1, PauseReason::Breakpoint), running(SECOND), running(third)]);
    unseen.settle(&[paused(FIRST, 1, PauseReason::Breakpoint), running(SECOND), paused(third, 1, PauseReason::Breakpoint)]);
    let mut only_paused = group_of_three();
    let mut all_run = group_of_three();
    let mut other_gone = group_of_three();
    let mut alone = ProgramGroup::new();
    alone.add(FIRST, 0);

    // Act
    let after = [
        unseen.remove(FIRST, &[paused(SECOND, 1, PauseReason::Requested), paused(third, 1, PauseReason::Breakpoint)]),
        only_paused.remove(FIRST, &[running(SECOND), paused(third, 1, PauseReason::Requested)]),
        all_run.remove(FIRST, &[running(SECOND), running(third)]),
        other_gone.remove(SECOND, &[running(FIRST), running(third)]),
        alone.remove(FIRST, &[]),
    ];

    // Assert
    assert_eq!(after, [Some(third), Some(third), Some(SECOND), None, None]);
    assert_eq!((other_gone.current(), unseen.is_unseen(third)), (FIRST, false));
}

/// Covers DEBUGRUN-164: in a session of several, the number of the pause is another one whenever another pause is shown, also one of the same number of another
/// program, and stays while the same one is.
#[test]
fn pause_number_when_another_program_is_shown_should_be_another_one() {
    // Arrange
    let mut group = two_paused();
    let views = [paused(FIRST, 1, PauseReason::Breakpoint), paused(SECOND, 1, PauseReason::Requested)];
    let mut numbers = Vec::new();

    // Act
    for shown in [FIRST, FIRST, SECOND, FIRST] {
        group.show(shown);
        group.note_shown_pause(&views);
        numbers.push(group.pause_number(1));
    }

    // Assert
    assert_eq!(numbers, [1, 1, 2, 3]);
}

/// Covers DEBUGRUN-152: a program that joins one that is paused changes nothing of the number of that pause, and is paused with it.
#[test]
fn add_when_the_first_program_is_paused_should_keep_its_pause_number_and_hold_the_new_one() {
    // Arrange
    let mut group = ProgramGroup::new();
    group.add(FIRST, 0);
    let stopped = paused(FIRST, 4, PauseReason::Breakpoint);

    // Act
    group.add(SECOND, 4);
    let actions = group.settle(&[stopped, running(SECOND)]);
    group.note_shown_pause(&[stopped, running(SECOND)]);

    // Assert
    assert!(actions.contains(&ProgramAction::Pause(SECOND)), "{actions:?}");
    assert_eq!((group.current(), group.pause_number(4)), (FIRST, 4));
}

/// Covers DEBUGRUN-159: while the whole session is being ended nothing is done with those that are left, and the next session begins anew.
#[test]
fn end_when_called_should_want_nothing_done_until_the_next_session() {
    // Arrange
    let mut group = two_running();
    group.set_breaks_together(false);

    // Act
    group.end();
    let actions = group.settle(&[paused(FIRST, 1, PauseReason::Breakpoint), running(SECOND)]);
    group.remove(SECOND, &[]);
    group.remove(FIRST, &[]);
    group.add(SECOND, 0);
    group.add(FIRST, 0);
    let next = group.settle(&[running(SECOND), paused(FIRST, 1, PauseReason::Breakpoint)]);

    // Assert
    assert_eq!(actions, []);
    assert_eq!(next, [ProgramAction::Show(FIRST), ProgramAction::ForgetPlaces], "the option is kept from one session to the next");
}
