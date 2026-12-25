//! Unit tests for [`VariablesService`].

use std::collections::HashSet;

use gpui::{AppContext as _, Context, TestAppContext};
use rustide_debug_adapter::{DebuggedVariable, VariableSetId};
use rustide_user_interface::{DebuggedVariables, DocumentWell};

use crate::{
    variables_service::{StatementNames, VariablesService},
    variables_window_kind::VariablesWindowKind,
};

/// Covers VARIABLES-062 and VARIABLES-071: when the debugger has refused the members of a row that is open in both windows, closing it in one of them does not
/// ask again for the other one, because that would run code of the program. Opening it again does.
#[test]
fn toggle_when_a_refused_row_is_closed_in_one_window_should_not_ask_again() {
    // Arrange
    let context = TestAppContext::single();
    let set = VariableSetId::from_reference(2).expect("two names a set");
    let slow = DebuggedVariable {
        name: "slow".to_owned(),
        value: "{Slow}".to_owned(),
        type_name: "Slow".to_owned(),
        evaluate_name: "slow".to_owned(),
        members: Some(set),
        named_count: Some(1),
    };
    let asked = context.update(|app| {
        let documents = app.new(|_| DocumentWell::new());
        let service = app.new(|service_context| VariablesService::new(&documents, service_context));
        service.update(app, |this, service_context| {
            this.is_paused = true;
            this.names = StatementNames::Known(HashSet::from(["slow".to_owned()]));
            this.shown.add_frame(vec![slow], false, &mut this.numbers);
            this.rebuild(service_context);
            let row = this.locals.rows.row(0).map(|first| first.key.to_text()).unwrap_or_default();
            let mut toggle = |kind, toggle_context: &mut Context<'_, VariablesService>| {
                this.toggle(kind, &row, toggle_context).expect("the row can be opened and closed");
                let asked_now = this.asked.len();
                if asked_now > 0 {
                    this.take_answer(DebuggedVariables::Members { set, first: 0, variables: Err("no pears".to_owned()) }, toggle_context);
                }
                asked_now
            };

            // Act
            let opened = [VariablesWindowKind::Locals, VariablesWindowKind::Autos].map(|kind| toggle(kind, service_context));
            let closed = toggle(VariablesWindowKind::Autos, service_context);
            let opened_again = toggle(VariablesWindowKind::Autos, service_context);
            (opened, closed, opened_again)
        })
    });

    // Assert
    assert_eq!(asked, ([1, 1], 0, 1));
}
