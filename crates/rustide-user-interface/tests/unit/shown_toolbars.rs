//! Unit tests for [`ShownToolbars`].

use std::{cell::Cell, collections::BTreeSet, rc::Rc};

use gpui::TestAppContext;
use rustide_commands::CommandId;

use crate::shown_toolbars::ShownToolbars;

/// The command of a toolbar.
const FIRST: CommandId = CommandId::new("test.toolbar-first");

/// The command of another toolbar.
const SECOND: CommandId = CommandId::new("test.toolbar-second");

/// Covers MENUBAR-054: a toolbar is shown at first, each toggle changes it alone, and the observers hear of it.
#[test]
fn toggle_when_a_toolbar_is_toggled_twice_should_hide_it_and_show_it_again() {
    // Arrange
    let context = TestAppContext::single();
    let told = Rc::new(Cell::new(0));
    let counted = Rc::clone(&told);
    context.update(|app| app.observe_global::<ShownToolbars>(move |_| counted.set(counted.get() + 1)).detach());
    let read = || context.read(|app| (ShownToolbars::is_shown(app, FIRST), ShownToolbars::is_shown(app, SECOND), ShownToolbars::change_count(app)));
    let mut seen = vec![read()];

    // Act
    for _ in 0..2 {
        context.update(|app| ShownToolbars::toggle(app, FIRST));
        seen.push(read());
    }

    // Assert
    assert_eq!(seen, [(true, true, 0), (false, true, 1), (true, true, 2)]);
    assert_eq!(told.get(), 2);
}

/// Covers MENUBAR-054 and DOCK-036: Reset Window Layout counts as a change by the user, also when nothing was hidden.
#[test]
fn show_all_when_toolbars_are_hidden_or_not_should_show_them_and_count_as_a_change() {
    for hidden in [vec![], vec![FIRST, SECOND]] {
        // Arrange
        let context = TestAppContext::single();
        context.update(|app| hidden.iter().for_each(|id| ShownToolbars::toggle(app, *id)));

        // Act
        context.update(ShownToolbars::show_all);

        // Assert
        let (left, count) = context.read(|app| (ShownToolbars::hidden(app), ShownToolbars::change_count(app)));
        assert_eq!((left, count), (BTreeSet::new(), hidden.len() + 1), "case: {hidden:?}");
    }
}

/// Covers MENUBAR-054 with DOCK-050: what was kept is no change by the user, and a name that no toolbar has stays.
#[test]
fn restore_when_names_were_kept_should_hide_those_toolbars_without_counting_as_a_change() {
    // Arrange
    let context = TestAppContext::single();
    let kept = BTreeSet::from([FIRST.as_str().to_owned(), "test.gone".to_owned()]);

    // Act
    context.update(|app| ShownToolbars::restore(app, kept.clone()));

    // Assert
    let shown = context.read(|app| [FIRST, SECOND].map(|id| ShownToolbars::is_shown(app, id)));
    assert_eq!(shown, [false, true]);
    assert_eq!(context.read(|app| (ShownToolbars::hidden(app), ShownToolbars::change_count(app))), (kept, 0));
}
