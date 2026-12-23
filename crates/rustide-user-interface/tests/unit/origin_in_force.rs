//! Unit tests for [`OriginInForce`].

use std::{
    cell::RefCell,
    panic::{AssertUnwindSafe, catch_unwind},
    rc::Rc,
};

use gpui::{App, AppContext as _, TestAppContext};
use rustide_commands::{AgentConnectionId, CommandOrigin};

use crate::origin_in_force::OriginInForce;

/// An agent with a connection of its own.
const AGENT: CommandOrigin = CommandOrigin::Agent(Some(AgentConnectionId::new(7)));

/// Another agent.
const OTHER_AGENT: CommandOrigin = CommandOrigin::Agent(Some(AgentConnectionId::new(8)));

/// Who was in force when each piece of work ran, in order.
type Seen = Rc<RefCell<Vec<Option<CommandOrigin>>>>;

/// Leaves work for the end of the update that notes in `seen` who is in force.
fn leave_note(app: &mut App, in_force: &Rc<OriginInForce>, seen: &Seen) {
    leave_steps(app, in_force, seen, 1);
}

/// Leaves work for the end of the update that notes in `seen` who is in force and leaves such work again, until `steps` of them have run.
fn leave_steps(app: &mut App, in_force: &Rc<OriginInForce>, seen: &Seen, steps: usize) {
    let Some(steps_left) = steps.checked_sub(1) else { return };
    let (in_force, seen) = (Rc::clone(in_force), Rc::clone(seen));
    app.defer(move |later_app| {
        seen.borrow_mut().push(in_force.current());
        leave_steps(later_app, &in_force, &seen, steps_left);
    });
}

/// Covers MCPOPTIONS-055 with ADR 0006, point 2, at the depth that is kept apart: to the last of those steps, what an agent's work left is the agent's and
/// what a person left in the same update is nobody's.
#[test]
fn run_for_when_an_agent_and_a_person_leave_work_as_often_as_is_kept_apart_should_tell_their_work_apart_at_every_step() {
    // Arrange
    let context = TestAppContext::single();
    let in_force = Rc::new(OriginInForce::default());
    let (of_the_agent, of_the_person) = (Seen::default(), Seen::default());
    let steps = OriginInForce::STEPS_KEPT_APART;

    // Act
    context.update(|app| {
        in_force.run_for(app, AGENT, |agent_app| leave_steps(agent_app, &in_force, &of_the_agent, steps));
        leave_steps(app, &in_force, &of_the_person, steps);
    });

    // Assert
    assert_eq!(*of_the_agent.borrow(), vec![Some(AGENT); steps]);
    assert_eq!(*of_the_person.borrow(), vec![None; steps]);
}

/// Covers MCPOPTIONS-055 beyond the depth that is kept apart: however often an agent's work leaves work again, none of it is anybody else's.
#[test]
fn run_for_when_an_agents_work_leaves_work_more_often_than_is_kept_apart_should_keep_all_of_it_the_agents() {
    // Arrange
    let context = TestAppContext::single();
    let in_force = Rc::new(OriginInForce::default());
    let seen = Seen::default();
    let steps = OriginInForce::STEPS_KEPT_APART * 3;

    // Act
    context.update(|app| in_force.run_for(app, AGENT, |agent_app| leave_steps(agent_app, &in_force, &seen, steps)));

    // Assert
    assert_eq!(*seen.borrow(), vec![Some(AGENT); steps]);
}

/// Covers MCPOPTIONS-055 beyond the depth that is kept apart: from there on nobody can tell whose work it is, so all of it counts as the agent's.
#[test]
fn run_for_when_a_person_leaves_work_more_often_than_is_kept_apart_behind_an_agent_should_take_the_rest_for_the_agents() {
    // Arrange
    let context = TestAppContext::single();
    let in_force = Rc::new(OriginInForce::default());
    let (of_the_agent, of_the_person) = (Seen::default(), Seen::default());
    let (kept_apart, more) = (OriginInForce::STEPS_KEPT_APART, 3);

    // Act
    context.update(|app| {
        in_force.run_for(app, AGENT, |agent_app| leave_note(agent_app, &in_force, &of_the_agent));
        leave_steps(app, &in_force, &of_the_person, kept_apart + more);
    });

    // Assert
    let expected: Vec<Option<CommandOrigin>> = [vec![None; kept_apart], vec![Some(AGENT); more]].concat();
    assert_eq!(*of_the_person.borrow(), expected);
}

/// Covers MCPOPTIONS-055: an update in which an agent's work left work always ends, and then nobody is in force any more.
#[test]
fn run_for_when_the_update_has_ended_should_leave_nobody_in_force() {
    // Arrange
    let context = TestAppContext::single();
    let in_force = Rc::new(OriginInForce::default());
    let seen = Seen::default();
    let steps = OriginInForce::STEPS_KEPT_APART * 3;

    // Act
    context.update(|app| in_force.run_for(app, AGENT, |agent_app| leave_steps(agent_app, &in_force, &seen, steps)));

    // Assert
    assert_eq!(in_force.current(), None);
    context.update(|app| leave_note(app, &in_force, &seen));
    assert_eq!(seen.borrow().last(), Some(&None), "the next update is nobody's");
}

/// Covers MCPOPTIONS-055 for a person: what a person's work leaves is nobody's in particular, as before.
#[test]
fn run_for_when_the_user_ran_the_work_should_leave_nobody_behind_what_it_left() {
    // Arrange
    let context = TestAppContext::single();
    let in_force = Rc::new(OriginInForce::default());
    let seen = Seen::default();

    // Act
    let during = context.update(|app| {
        in_force.run_for(app, CommandOrigin::User, |user_app| {
            leave_steps(user_app, &in_force, &seen, 2);
            in_force.current()
        })
    });

    // Assert
    assert_eq!(during, Some(CommandOrigin::User));
    assert_eq!(*seen.borrow(), [None, None]);
}

/// Covers MCPOPTIONS-055 for work inside work: whoever was in force before is in force again afterwards.
#[test]
fn run_for_when_called_inside_work_for_somebody_else_should_put_that_one_back_afterwards() {
    // Arrange
    let context = TestAppContext::single();
    let in_force = Rc::new(OriginInForce::default());

    // Act
    let seen = context.update(|app| {
        in_force.run_for(app, AGENT, |agent_app| {
            let inside = in_force.run_for(agent_app, OTHER_AGENT, |_| in_force.current());
            let by_the_user = in_force.run_for(agent_app, CommandOrigin::User, |_| in_force.current());
            [inside, by_the_user, in_force.current()]
        })
    });

    // Assert
    assert_eq!(seen, [Some(OTHER_AGENT), Some(CommandOrigin::User), Some(AGENT)]);
    assert_eq!(in_force.current(), None);
}

/// Covers MCPOPTIONS-055 for an agent's work that is run by what another agent's work left: what it leaves is its own agent's, and the rest of what the
/// first one left is the first one's again.
#[test]
fn run_for_when_work_that_an_agent_left_runs_work_for_another_agent_should_put_the_first_agent_back_behind_the_rest() {
    // Arrange
    let context = TestAppContext::single();
    let in_force = Rc::new(OriginInForce::default());
    let (of_the_first, of_the_other) = (Seen::default(), Seen::default());
    let steps = 3;

    // Act
    context.update(|app| {
        in_force.run_for(app, AGENT, |agent_app| {
            let (state, first, other) = (Rc::clone(&in_force), Rc::clone(&of_the_first), Rc::clone(&of_the_other));
            agent_app.defer(move |later_app| {
                state.run_for(later_app, OTHER_AGENT, |other_app| leave_steps(other_app, &state, &other, steps));
                leave_steps(later_app, &state, &first, steps);
            });
        });
    });

    // Assert
    assert_eq!(*of_the_other.borrow(), vec![Some(OTHER_AGENT); steps]);
    assert_eq!(*of_the_first.borrow(), vec![Some(AGENT); steps]);
    assert_eq!(in_force.current(), None);
}

/// Covers MCPOPTIONS-055 for the user's work inside an agent's, as when an agent answers a question that the user caused: what it leaves is the agent's.
#[test]
fn run_for_when_work_for_the_user_inside_an_agents_work_leaves_work_should_keep_it_the_agents() {
    // Arrange
    let context = TestAppContext::single();
    let in_force = Rc::new(OriginInForce::default());
    let seen = Seen::default();

    // Act
    context.update(|app| {
        in_force.run_for(app, AGENT, |agent_app| in_force.run_for(agent_app, CommandOrigin::User, |user_app| leave_steps(user_app, &in_force, &seen, 2)));
    });

    // Assert
    assert_eq!(*seen.borrow(), [Some(AGENT), Some(AGENT)]);
}

/// Covers MCPOPTIONS-055 for work that fails: nothing of the agent stays in force, and what the work had left is still the agent's.
#[test]
fn run_for_when_the_work_panics_should_put_back_who_was_in_force_and_keep_what_it_left_the_agents() {
    // Arrange
    let context = TestAppContext::single();
    let in_force = Rc::new(OriginInForce::default());
    let seen = Seen::default();

    // Act
    let (has_panicked, afterwards) = context.update(|app| {
        let ended = catch_unwind(AssertUnwindSafe(|| {
            in_force.run_for(app, AGENT, |agent_app| {
                leave_steps(agent_app, &in_force, &seen, 2);
                panic!("the work of this test fails");
            });
        }));
        (ended.is_err(), in_force.current())
    });

    // Assert
    assert!(has_panicked);
    assert_eq!(afterwards, None, "right after the work");
    assert_eq!(*seen.borrow(), [Some(AGENT), Some(AGENT)]);
    assert_eq!(in_force.current(), None, "after the update");
}

/// Covers MCPOPTIONS-055 where gpui runs what was left before the work has ended, as it does outside of an update: all of it is the agent's, and nothing
/// stays in force.
#[test]
fn run_for_when_gpui_runs_what_was_left_before_the_work_has_ended_should_keep_all_of_it_the_agents() {
    // Arrange
    let context = TestAppContext::single();
    let in_force = Rc::new(OriginInForce::default());
    let seen = Seen::default();

    // Act
    {
        let mut app = context.app.borrow_mut();
        in_force.run_for(&mut app, AGENT, |agent_app| {
            leave_steps(agent_app, &in_force, &seen, 2);
            // Outside of an update, making something ends an update of its own, which runs everything that was left.
            drop(agent_app.new(|_| ()));
            leave_steps(agent_app, &in_force, &seen, 2);
        });
    }
    let afterwards = in_force.current();
    context.update(|app| leave_note(app, &in_force, &seen));

    // Assert
    assert_eq!(afterwards, None);
    assert_eq!(*seen.borrow(), [Some(AGENT), Some(AGENT), Some(AGENT), Some(AGENT), None]);
}

/// Covers MCPOPTIONS-055 where the whole update is an agent's: the agent is behind everything that nobody else is behind, until the hold is dropped.
#[test]
fn hold_for_the_update_when_held_should_put_the_agent_behind_what_nobody_else_is_behind() {
    // Arrange
    let context = TestAppContext::single();
    let in_force = Rc::new(OriginInForce::default());
    let seen = Seen::default();
    let steps = OriginInForce::STEPS_KEPT_APART * 3;

    // Act
    let hold = in_force.hold_for_the_update(AGENT);
    let inside = context.update(|app| {
        leave_steps(app, &in_force, &seen, steps);
        in_force.run_for(app, CommandOrigin::User, |_| in_force.current())
    });
    let after_the_update = in_force.current();
    drop(hold);

    // Assert
    assert_eq!(inside, Some(CommandOrigin::User), "somebody else is behind this work");
    assert_eq!(*seen.borrow(), vec![Some(AGENT); steps]);
    assert_eq!((after_the_update, in_force.current()), (Some(AGENT), None), "the agent is held exactly until the hold is dropped");
}

/// Covers MCPOPTIONS-059 where two agents are behind the rest of one update: nobody can tell their work apart there, so it gets the folders of neither.
#[test]
fn hold_for_the_update_when_two_agents_hold_should_put_an_agent_without_a_connection_behind_the_rest() {
    // Arrange
    let in_force = Rc::new(OriginInForce::default());
    let first = in_force.hold_for_the_update(AGENT);

    // Act
    let second = in_force.hold_for_the_update(OTHER_AGENT);

    // Assert
    assert_eq!(in_force.current(), Some(CommandOrigin::Agent(None)));
    drop(first);
    assert_eq!(in_force.current(), Some(CommandOrigin::Agent(None)), "one of the two still holds");
    drop(second);
    assert_eq!(in_force.current(), None);
}

/// Covers MCPOPTIONS-055: the same agent holding twice, as when its work runs out of steps twice in one update, stays that agent until both are over.
#[test]
fn hold_for_the_update_when_the_same_agent_holds_twice_should_keep_that_agent_until_both_are_dropped() {
    // Arrange
    let in_force = Rc::new(OriginInForce::default());
    let first = in_force.hold_for_the_update(AGENT);

    // Act
    let second = in_force.hold_for_the_update(AGENT);

    // Assert
    assert_eq!(in_force.current(), Some(AGENT));
    drop(second);
    assert_eq!(in_force.current(), Some(AGENT), "one of the two still holds");
    drop(first);
    assert_eq!(in_force.current(), None);
}
