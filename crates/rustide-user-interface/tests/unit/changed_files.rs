//! Unit tests for the changed-files hook (FILECMD-030, BUILDCONFIG-052).

use std::{cell::RefCell, path::PathBuf, rc::Rc};

use gpui::{Task, TestAppContext};

use crate::{
    ChangedFilesHook,
    changed_files::{changed_files, save_changed_files, save_changed_files_only},
    register_changed_files,
};

/// Covers FILECMD-030: hooks run in the order they registered, and those with nothing to save return no task.
#[test]
fn save_changed_files_when_several_registered_should_collect_their_tasks_in_order() {
    // Arrange
    let context = TestAppContext::single();
    let calls = Rc::new(RefCell::new(Vec::new()));
    context.update(|app| {
        for (name, has_work) in [("first", true), ("idle", false), ("last", true)] {
            let calls = Rc::clone(&calls);
            register_changed_files(
                app,
                ChangedFilesHook {
                    changed_files: Rc::new(move |_| if has_work { vec![PathBuf::from(format!("{name}.sln"))] } else { Vec::new() }),
                    save: Rc::new(move |_, _| {
                        calls.borrow_mut().push(name);
                        has_work.then(|| Task::ready(Ok(())))
                    }),
                },
            );
        }
    });

    // Act
    let tasks = context.update(save_changed_files);

    // Assert
    assert_eq!(*calls.borrow(), ["first", "idle", "last"]);
    assert_eq!(tasks.len(), 2);
}

/// Covers BUILDCONFIG-052: a scope is passed to the hooks, so that Save Selected Items writes only the files it covers.
#[test]
fn save_changed_files_only_when_given_paths_should_pass_them_to_the_hooks() {
    // Arrange
    let context = TestAppContext::single();
    let seen: Rc<RefCell<Option<Vec<PathBuf>>>> = Rc::default();
    let recorded = Rc::clone(&seen);
    context.update(|app| {
        register_changed_files(
            app,
            ChangedFilesHook {
                changed_files: Rc::new(|_| vec![PathBuf::from("C:/solution/Demo.sln")]),
                save: Rc::new(move |_, only| {
                    *recorded.borrow_mut() = only.map(<[PathBuf]>::to_vec);
                    Some(Task::ready(Ok(())))
                }),
            },
        );
    });
    let paths = vec![PathBuf::from("C:/solution/Demo.sln")];

    // Act
    let tasks = context.update(|app| save_changed_files_only(app, &paths));

    // Assert
    assert_eq!(tasks.len(), 1);
    assert_eq!(seen.borrow().as_deref(), Some(paths.as_slice()));
    assert!(context.read(|app| changed_files(app) == paths));
}

/// Covers FILECMD-030: with no registered hooks nothing is saved.
#[test]
fn save_changed_files_when_none_are_registered_should_return_no_tasks() {
    // Arrange
    let context = TestAppContext::single();

    // Act
    let tasks = context.update(save_changed_files);

    // Assert
    assert!(tasks.is_empty());
    assert!(context.read(|app| changed_files(app).is_empty()));
}

/// Covers FILECMD-030: a hook shows its type name when debug-printed, without its files.
#[test]
fn changed_files_hook_when_debug_printed_should_name_the_hook() {
    // Arrange
    let hook = ChangedFilesHook { changed_files: Rc::new(|_| Vec::new()), save: Rc::new(|_, _| None) };

    // Act
    let printed = format!("{hook:?}");

    // Assert
    assert!(printed.contains("ChangedFilesHook"), "{printed}");
}
