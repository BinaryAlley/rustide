//! Integration tests for what a feature hands over to the options window (OPTIONS-070 to OPTIONS-073): sections, groups, pages and settings, and how they get
//! into its tree. The window is open without a main window.

use std::rc::Rc;

use gpui::{App, TestAppContext};
use rustide_commands::{Command, CommandArguments, CommandId, CommandOutcome};
use rustide_user_interface::{
    CommandDispatcher, OptionsEntry, OptionsHeading, OptionsItem, OptionsPage, OptionsSetting, OptionsText, RegistrationError, Setting, SettingsRegistry,
    StateRegistry, register_mcp, register_options_entry, register_options_page,
};
use serde_json::{Value, json};

use crate::{
    file_command_shell::FileCommandShell,
    options_shell::{IS_FAST, IS_HIDDEN, IS_LARGE, IS_LOUD, IS_ON, IS_PRECISE, IS_TRACKING, LONG_DESCRIPTION, OptionsShell, entry_of, find, flattened},
};

/// A setting for pages that the tests register themselves.
const IS_NEW: Setting<bool> = Setting { name: "later.is-new", default: false, description: "Whether it is new." };

/// Returns the contents of a page on which one check box works, that of [`IS_NEW`].
fn working_contents() -> Vec<OptionsItem> {
    vec![OptionsItem::Setting(OptionsSetting::check_box(&IS_NEW, "New"))]
}

/// Opens the options window of `context` and returns the depth, the name and whether something works in it of each of its tree's entries, from top to bottom.
fn tree(context: &TestAppContext) -> Vec<(u64, String, bool)> {
    let outcome = context.update(|app| CommandDispatcher::run(CommandId::new("tools.options"), &CommandArguments::default(), app));
    assert_eq!(outcome, CommandOutcome::Completed);
    let state = context.read(|app| StateRegistry::read(app, "options.window")).unwrap_or_default();
    let entries = state.get("tree").and_then(Value::as_array).cloned().unwrap_or_default();
    let name_of = |entry: &Value| entry.get("name").and_then(Value::as_str).unwrap_or_default().to_owned();
    let is_working = |entry: &Value| entry.get("isImplemented") == Some(&json!(true));
    entries.iter().map(|entry| (entry.get("depth").and_then(Value::as_u64).unwrap_or(u64::MAX), name_of(entry), is_working(entry))).collect()
}

/// Returns the names of the entries of `context`'s tree, from top to bottom.
fn names(context: &TestAppContext) -> Vec<String> {
    tree(context).into_iter().map(|(_, name, _)| name).collect()
}

/// Covers OPTIONS-020, OPTIONS-031, OPTIONS-070 and OPTIONS-072: the order is that of the places, not of the registrations, at every level.
#[test]
fn register_options_entry_when_entries_come_in_any_order_should_sort_them_by_place_at_each_level() {
    for order in [[0_usize, 1, 2, 3, 4], [4, 3, 2, 1, 0], [2, 4, 0, 3, 1]] {
        // Arrange
        let shell = FileCommandShell::new().expect("the shell can be set up");

        // Act
        let registered: Result<Vec<()>, RegistrationError> = shell.context.update(|app| {
            let mut entries = [
                entry_of("one", "One", None, Some(100)),
                entry_of("two", "Two", None, Some(200)),
                entry_of("two.late", "A Late Page", Some("two"), Some(200)),
                entry_of("two.group", "Z Early Group", Some("two"), Some(100)),
                entry_of("two.group.page", "Inside", Some("two.group"), Some(100)),
            ]
            .map(Some);
            order.into_iter().filter_map(|index| entries.get_mut(index).and_then(Option::take)).map(|entry| register_options_entry(app, entry)).collect()
        });

        // Assert
        assert!(registered.is_ok(), "{order:?}: {registered:?}");
        let expected = [(0, "One"), (0, "Two"), (1, "Z Early Group"), (2, "Inside"), (1, "A Late Page")];
        assert_eq!(tree(&shell.context), expected.map(|(depth, name)| (depth, name.to_owned(), false)), "{order:?}");
    }
}

/// Covers OPTIONS-035 and OPTIONS-072: a section without a place is sorted in by name after Debugging and a language after All Languages, among all that stand
/// there, whatever the letters' case, and never before them.
#[test]
fn register_options_entry_when_no_place_is_named_should_sort_it_in_by_name_among_the_others() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let entries = [
        entry_of("zebra", "Zebra", None, None),
        entry_of("docs", "docs", None, None),
        entry_of("apples", "Apples", None, None),
        entry_of("text-editor", "Text Editor", None, Some(100)),
        entry_of("text-editor.zoom", "Zoom", Some("text-editor"), Some(100)),
        entry_of("text-editor.all-languages", "All Languages", Some("text-editor"), Some(200)),
        entry_of("text-editor.c-sharp", "C#", Some("text-editor"), Some(300)),
        entry_of("text-editor.scss", "SCSS", Some("text-editor"), Some(400)),
        entry_of("text-editor.rust", "Rust", Some("text-editor"), None),
        entry_of("text-editor.ada", "Ada", Some("text-editor"), None),
        entry_of("text-editor.c-plus-plus", "C++", Some("text-editor"), None),
        entry_of("text-editor.zig", "zig", Some("text-editor"), None),
        entry_of("debugging", "Debugging", None, Some(200)),
        entry_of("cloud", "Cloud", None, Some(300)),
        entry_of("test", "Test", None, Some(400)),
    ];

    // Act
    let registered: Result<Vec<()>, RegistrationError> =
        shell.context.update(|app| entries.into_iter().map(|entry| register_options_entry(app, entry)).collect());

    // Assert
    assert!(registered.is_ok(), "{registered:?}");
    let languages = ["Zoom", "All Languages", "Ada", "C#", "C++", "Rust", "SCSS", "zig"];
    let sections = ["Debugging", "Apples", "Cloud", "docs", "Test", "Zebra"];
    assert_eq!(names(&shell.context), [&["Text Editor"][..], &languages[..], &sections[..]].concat());
}

/// Covers OPTIONS-072: where the entries with a place are not in alphabetical order, one without a place stands before the first of them whose name comes
/// later in the alphabet, although others after that one come earlier.
#[test]
fn register_options_entry_when_the_others_are_not_in_alphabetical_order_should_stand_before_the_first_later_name() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let sections = [
        ("text-editor", "Text Editor"),
        ("debugging", "Debugging"),
        ("linux-debugging", "Linux Debugging"),
        ("cloud", "Cloud"),
        ("test", "Test"),
        ("docks", "Docks"),
    ];
    let languages = [("text-editor.all-languages", "All Languages"), ("text-editor.sql", "SQL"), ("text-editor.c-sharp", "C#"), ("text-editor.xml", "XML")];
    let in_this_order = |entries: &[(&'static str, &'static str)], parent: Option<&'static str>| -> Vec<OptionsEntry> {
        entries.iter().zip(1..).map(|((id, name), place)| entry_of(id, name, parent, Some(place))).collect()
    };
    let without_a_place = [
        entry_of("zebra", "Zebra", None, None),
        entry_of("maps", "Maps", None, None),
        entry_of("dogs", "Dogs", None, None),
        entry_of("text-editor.zig", "Zig", Some("text-editor"), None),
        entry_of("text-editor.tcl", "Tcl", Some("text-editor"), None),
        entry_of("text-editor.ada", "Ada", Some("text-editor"), None),
        entry_of("text-editor.rust", "Rust", Some("text-editor"), None),
    ];
    let entries: Vec<OptionsEntry> =
        in_this_order(&sections, None).into_iter().chain(in_this_order(&languages, Some("text-editor"))).chain(without_a_place).collect();

    // Act
    let registered: Result<Vec<()>, RegistrationError> =
        shell.context.update(|app| entries.into_iter().map(|entry| register_options_entry(app, entry)).collect());

    // Assert
    assert!(registered.is_ok(), "{registered:?}");
    let in_the_editor = ["All Languages", "Ada", "Rust", "SQL", "C#", "Tcl", "XML", "Zig"];
    let after_it = ["Debugging", "Dogs", "Linux Debugging", "Cloud", "Maps", "Test", "Docks", "Zebra"];
    assert_eq!(names(&shell.context), [&["Text Editor"][..], &in_the_editor[..], &after_it[..]].concat());
}

/// Covers OPTIONS-071: an entry waits for the one it belongs to, however many levels are missing, and is not shown anywhere else until then.
#[test]
fn register_options_entry_when_the_parent_is_missing_should_show_it_as_soon_as_the_parent_is_there() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let register = |entry: OptionsEntry| shell.context.update(|app| register_options_entry(app, entry));
    let page = OptionsPage { entry: entry_of("late.group.page", "Page", Some("late.group"), Some(100)), contents: working_contents() };
    let registered = shell.context.update(|app| {
        SettingsRegistry::register(app, &IS_NEW).map_err(|name| RegistrationError::DuplicateSetting { name })?;
        register_options_entry(app, entry_of("there", "There", None, Some(100)))?;
        register_options_page(app, page)
    });
    let at_first = names(&shell.context);

    // Act
    let group = register(entry_of("late.group", "Group", Some("late"), Some(100)));
    let with_group = names(&shell.context);
    let section = register(entry_of("late", "Late", None, Some(200)));

    // Assert
    assert_eq!((registered, group, section), (Ok(()), Ok(()), Ok(())));
    assert_eq!((at_first, with_group), (vec!["There".to_owned()], vec!["There".to_owned()]), "nothing stands in the tree without its section");
    let expected = [(0, "There", false), (0, "Late", true), (1, "Group", true), (2, "Page", true)];
    assert_eq!(tree(&shell.context), expected.map(|(depth, name, is_working)| (depth, name.to_owned(), is_working)));
}

/// Covers OPTIONS-022 and OPTIONS-071: an entry can be a page and hold others; selecting it shows its own contents, not those of its first page.
#[test]
fn select_page_when_an_entry_has_contents_and_entries_inside_should_show_its_own_contents() {
    // Arrange
    let shell = OptionsShell::new().expect("the shell can be set up");
    let text_page = |entry: OptionsEntry, text: &'static str| OptionsPage { entry, contents: vec![OptionsItem::Text(OptionsText::Fixed(text))] };
    let registered = shell.shell.context.update(|app| {
        register_options_page(app, text_page(entry_of("delta.inside", "Inside", Some("delta"), Some(100)), "The page inside."))?;
        register_options_page(app, text_page(entry_of("delta", "Delta", None, Some(400)), "The section itself."))
    });
    shell.run("tools.options", &[]);

    for (id, text) in [("delta", "The section itself."), ("delta.inside", "The page inside.")] {
        // Act
        let outcome = shell.run("options.select-page", &[("page", id)]);

        // Assert
        assert_eq!((&registered, outcome), (&Ok(()), CommandOutcome::Completed), "{id}");
        assert_eq!((shell.window_field("selected"), shell.window_field("page")), (json!(id), json!(id)));
        assert_eq!(shell.window_field("contents"), json!([{ "kind": "text", "text": text }]), "{id}");
    }
    assert_eq!(shell.entry("delta.inside").get("depth"), Some(&json!(1)), "the section still holds its page");
}

/// Covers OPTIONS-071: a page cannot name a setting that nobody registered; the error names it, wherever it stands on the page, and nothing of the page stays.
#[test]
fn register_options_page_when_a_setting_is_not_registered_should_refuse_the_page() {
    let check_box = || OptionsSetting::check_box(&IS_NEW, "New");
    let cases: [(&str, Vec<OptionsItem>); 4] = [
        ("on the page", vec![OptionsItem::Setting(check_box())]),
        ("in a group", vec![OptionsItem::Group { heading: None, items: vec![OptionsItem::Setting(check_box())] }]),
        ("in the heading of a group", vec![OptionsItem::Group { heading: Some(OptionsHeading::CheckBox(check_box())), items: Vec::new() }]),
        ("as the one another depends on", vec![OptionsItem::Setting(OptionsSetting::check_box(&IS_ON, "On").depends_on(&IS_NEW))]),
    ];
    for (case, contents) in cases {
        // Arrange
        let shell = OptionsShell::new().expect("the shell can be set up");
        let page = |items: Vec<OptionsItem>| OptionsPage { entry: entry_of("alpha.refused", "Refused", Some("alpha"), Some(300)), contents: items };

        // Act
        let refused = shell.shell.context.update(|app| register_options_page(app, page(contents)));

        // Assert
        assert_eq!(refused, Err(RegistrationError::UnknownSetting { name: IS_NEW.name }), "{case}");
        shell.run("tools.options", &[]);
        assert_eq!(shell.entry("alpha.refused"), Value::Null, "{case}");
        let again = shell.shell.context.update(|app| {
            SettingsRegistry::register(app, &IS_NEW).map_err(|name| RegistrationError::DuplicateSetting { name })?;
            register_options_page(app, page(working_contents()))
        });
        assert_eq!(again, Ok(()), "{case}: the refused page does not stand in the way of the right one");
    }
}

/// Covers OPTIONS-031: a page works as soon as one of its settings, buttons or links does, wherever it stands, and also when it only has texts.
#[test]
fn register_options_page_when_one_thing_on_it_works_should_not_show_it_in_red() {
    let text = || OptionsItem::Text(OptionsText::Fixed("About it."));
    let planned = || OptionsItem::Setting(OptionsSetting::planned("Later"));
    let (works, is_missing) = (CommandId::new("test.count"), CommandId::new("test.not-there"));
    let cases: [(&str, bool, Vec<OptionsItem>); 7] = [
        ("only texts", true, vec![text(), OptionsItem::Group { heading: None, items: vec![text()] }]),
        ("a button that works", true, vec![planned(), OptionsItem::Button { label: "Count", command: works }]),
        (
            "a link that works, in a group",
            true,
            vec![OptionsItem::Group { heading: None, items: vec![planned(), OptionsItem::Link { label: "Count", command: works }] }],
        ),
        (
            "a setting in the heading of a group",
            true,
            vec![OptionsItem::Group { heading: Some(OptionsHeading::CheckBox(OptionsSetting::check_box(&IS_ON, "On"))), items: vec![planned()] }],
        ),
        ("a button that does not work", false, vec![text(), OptionsItem::Button { label: "Count", command: is_missing }]),
        ("a link that does not work", false, vec![text(), OptionsItem::Link { label: "Count", command: is_missing }]),
        ("nothing at all", false, Vec::new()),
    ];
    for (case, is_working, contents) in cases {
        // Arrange
        let shell = OptionsShell::new().expect("the shell can be set up");

        // Act
        let registered = shell
            .shell
            .context
            .update(|app| register_options_page(app, OptionsPage { entry: entry_of("gamma.page", "Page", Some("gamma"), Some(200)), contents }));

        // Assert
        shell.open_at("gamma.page");
        assert_eq!(registered, Ok(()), "{case}");
        for id in ["gamma.page", "gamma"] {
            assert_eq!(shell.entry(id).get("isImplemented"), Some(&json!(is_working)), "{case}: {id}");
        }
        assert_eq!(shell.window_field("notice").is_null(), is_working, "{case}");
        assert_eq!(shell.window_field("contents") != json!([]), is_working, "{case}");
    }
}

/// Covers OPTIONS-033, OPTIONS-071 and OPTIONS-073: a page fills the announced entry in, which keeps its name and place, whichever is registered first, and the
/// red goes from it and from everything it is in, and from nothing else.
#[test]
fn register_options_page_when_the_entry_is_announced_should_fill_it_in_where_it_is() {
    for is_page_first in [false, true] {
        // Arrange
        let shell = FileCommandShell::new().expect("the shell can be set up");
        let announce = |app: &mut App| {
            for entry in [
                entry_of("red", "Red", None, Some(100)),
                entry_of("red.page", "Page", Some("red"), Some(100)),
                entry_of("section", "Section", None, Some(200)),
                entry_of("section.group", "Group", Some("section"), Some(100)),
                entry_of("section.group.page", "Announced", Some("section.group"), Some(100)),
                entry_of("section.group.other", "Other", Some("section.group"), Some(200)),
            ] {
                register_options_entry(app, entry)?;
            }
            Ok::<_, RegistrationError>(())
        };
        let fill = |app: &mut App| {
            let entry = entry_of("section.group.page", "Filled", Some("section.group"), Some(900));
            register_options_page(app, OptionsPage { entry, contents: working_contents() })
        };

        // Act
        let registered = shell.context.update(|app| {
            SettingsRegistry::register(app, &IS_NEW).map_err(|name| RegistrationError::DuplicateSetting { name })?;
            if is_page_first { fill(app).and_then(|()| announce(app)) } else { announce(app).and_then(|()| fill(app)) }
        });

        // Assert
        assert!(registered.is_ok(), "page first: {is_page_first}: {registered:?}");
        let expected = [(0, "Red", false), (1, "Page", false), (0, "Section", true), (1, "Group", true), (2, "Announced", true), (2, "Other", false)];
        assert_eq!(tree(&shell.context), expected.map(|(depth, name, is_working)| (depth, name.to_owned(), is_working)), "page first: {is_page_first}");
    }
}

/// Covers OPTIONS-071.
#[test]
fn register_options_page_when_the_page_has_contents_already_should_fail_and_keep_the_first() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let page_called = |name: &'static str| OptionsPage { entry: entry_of("section.page", name, Some("section"), Some(100)), contents: working_contents() };

    // Act
    let (entry, first, second) = shell.context.update(|app| {
        let entry = SettingsRegistry::register(app, &IS_NEW)
            .map_err(|name| RegistrationError::DuplicateSetting { name })
            .and_then(|()| register_options_entry(app, entry_of("section", "Section", None, Some(100))));
        (entry, register_options_page(app, page_called("First")), register_options_page(app, page_called("Second")))
    });

    // Assert
    assert_eq!((entry, first), (Ok(()), Ok(())));
    assert_eq!(second, Err(RegistrationError::DuplicateOptionsPage { id: "section.page" }));
    assert_eq!(names(&shell.context), ["Section", "First"]);
}

/// Covers OPTIONS-019, OPTIONS-031 and OPTIONS-032: a page whose settings are all planned is as red as one that has nothing, and shows none of them. A red
/// section shows itself, not its first page.
#[test]
fn options_window_when_a_red_entry_is_selected_should_say_so_and_show_no_controls() {
    // Arrange
    let shell = OptionsShell::new().expect("the shell can be set up");
    let contents = vec![
        OptionsItem::Text(OptionsText::Fixed("About it.")),
        OptionsItem::Setting(OptionsSetting::planned("Later")),
        OptionsItem::Group { heading: None, items: vec![OptionsItem::Setting(OptionsSetting::planned("Even later"))] },
    ];
    let registered = shell
        .shell
        .context
        .update(|app| register_options_page(app, OptionsPage { entry: entry_of("gamma.planned", "Planned", Some("gamma"), Some(200)), contents }));

    for id in ["gamma.planned", "gamma.general", "gamma"] {
        // Act
        shell.open_at(id);

        // Assert
        assert_eq!((&registered, shell.window_field("selected")), (&Ok(()), json!(id)));
        assert_eq!(shell.window_field("page"), json!(id), "a red section or page shows itself");
        assert_eq!(shell.entry(id).get("isImplemented"), Some(&json!(false)), "{id}");
        assert_eq!(shell.window_field("notice"), json!("These settings are not available in Rustide yet."), "{id}");
        assert_eq!(shell.window_field("contents"), json!([]), "{id}: not even disabled controls");
    }
}

/// Covers OPTIONS-033, OPTIONS-040, OPTIONS-041, OPTIONS-070, OPTIONS-083, NOTDONE-004 and NOTDONE-006: everything a person sees on a page, in its order.
#[test]
fn options_window_when_a_page_is_shown_should_hold_everything_on_it_in_order() {
    // Arrange
    let shell = OptionsShell::new().expect("the shell can be set up");
    let box_of = |setting: &Setting<bool>, label: &str, description: Option<&str>, is_enabled: bool| {
        json!({
            "kind": "check-box", "setting": setting.name, "label": label, "description": description, "value": setting.default, "isChanged": false,
            "isEnabled": is_enabled, "isImplemented": true, "requiresRestart": false, "message": null,
        })
    };
    let planned = json!({
        "kind": "check-box", "setting": null, "label": "Make it round", "description": "It is square so far.", "value": null, "isChanged": false,
        "isEnabled": false, "isImplemented": false, "requiresRestart": false, "message": null,
    });

    // Act
    shell.open_at("alpha.general");

    // Assert
    assert_eq!(shell.window_field("notice"), Value::Null);
    let expected = [
        json!({ "kind": "text", "text": "What this page is about." }),
        box_of(&IS_ON, "Switch it on", Some(LONG_DESCRIPTION), true),
        box_of(&IS_LOUD, "Make it loud", None, false),
        json!({ "kind": "group", "heading": "Look", "items": [box_of(&IS_LARGE, "Make it large", None, true), planned] }),
        json!({
            "kind": "group", "heading": box_of(&IS_TRACKING, "Track it", None, true), "items": [box_of(&IS_PRECISE, "Track it precisely", None, false)],
        }),
        json!({ "kind": "button", "label": "Count", "command": "test.count", "isEnabled": true, "isImplemented": true }),
        json!({ "kind": "link", "label": "Read more", "command": "test.not-there", "isEnabled": false, "isImplemented": false }),
    ];
    let shown = shell.window_field("contents").as_array().cloned().unwrap_or_default();
    for (index, wanted) in expected.iter().enumerate() {
        assert_eq!(shown.get(index), Some(wanted), "item {index}");
    }
    assert_eq!(shown.len(), expected.len());
}

/// Covers OPTIONS-070: a text can follow something that changes, also while its page is shown.
#[test]
fn options_window_when_a_text_follows_something_should_show_it_as_it_is_now() {
    // Arrange
    let shell = OptionsShell::new().expect("the shell can be set up");
    shell.open_at("beta.last");
    let text = || shell.window_field("contents").pointer("/0/text").cloned();
    let before = text();

    // Act
    shell.shell.context.update(|app| SettingsRegistry::set(app, &IS_HIDDEN, false));

    // Assert
    assert_eq!((before, text()), (Some(json!("It is hidden now.")), Some(json!("It is not hidden now."))));
}

/// Covers OPTIONS-041 and OPTIONS-070: a button names a command, whose state it follows.
#[test]
fn options_window_when_the_command_of_a_button_is_disabled_should_disable_the_button() {
    // Arrange
    let shell = OptionsShell::new().expect("the shell can be set up");
    let stop = CommandId::new("test.stop");
    let registered = shell.shell.context.update(|app| {
        CommandDispatcher::register(app, Command::new(stop, "Stop"), Some(Rc::new(|_, _| Ok(())))).map_err(|error| error.to_string())?;
        CommandDispatcher::set_enablement(app, stop, Rc::new(|_| false));
        let contents = vec![OptionsItem::Setting(OptionsSetting::check_box(&IS_FAST, "Fast")), OptionsItem::Button { label: "Stop", command: stop }];
        let entry = entry_of("beta.stop", "Stop", Some("beta"), Some(300));
        register_options_page(app, OptionsPage { entry, contents }).map_err(|error| error.to_string())
    });

    // Act
    let outcome = shell.open_at("beta.stop");

    // Assert
    assert_eq!((registered, outcome), (Ok(()), CommandOutcome::Completed));
    let button = find(&Value::Array(flattened(&shell.window_field("contents"))), "label", "Stop");
    assert_eq!((button.get("isEnabled"), button.get("isImplemented")), (Some(&json!(false)), Some(&json!(true))));
}

/// Covers OPTIONS-083: every registered setting, also those on no page, while the window is closed as well.
#[test]
fn options_settings_when_read_should_list_every_registered_setting() {
    // Arrange
    let shell = OptionsShell::with_settings(&json!({ "test.is-on": true })).expect("the shell can be set up");
    let fields = |setting: &Setting<bool>| {
        let listed = shell.listed(setting);
        ["page", "label", "description", "value", "default", "requiresRestart", "isForUserOnly"]
            .map(|name| listed.get(name).cloned().unwrap_or_else(|| json!("missing")))
    };

    // Act
    let listed = shell.shell.state("options.settings");

    // Assert
    let registered = shell.shell.context.read(SettingsRegistry::settings);
    let listed_names: Vec<&str> = listed.as_array().into_iter().flatten().filter_map(|setting| setting.get("name").and_then(Value::as_str)).collect();
    assert_eq!(listed_names, registered.iter().map(|(name, _)| *name).collect::<Vec<_>>());
    let on = [json!("alpha.general"), json!("Switch it on"), json!(LONG_DESCRIPTION), json!(true), json!(false), json!(false), json!(true)];
    assert_eq!(fields(&IS_ON), on);
    let fast = [json!("alpha.restarting"), json!("Make it fast"), json!(IS_FAST.description), json!(false), json!(false), json!(true), json!(true)];
    assert_eq!(fields(&IS_FAST), fast, "without a description on the page, that of the setting");
    let hidden = [Value::Null, Value::Null, json!(IS_HIDDEN.description), json!(true), json!(true), json!(false), json!(true)];
    assert_eq!(fields(&IS_HIDDEN), hidden);
    let is_of_the_tests = |setting: &&Value| setting.get("name").and_then(Value::as_str).is_some_and(|name| name.starts_with("test."));
    for setting in listed.as_array().into_iter().flatten().filter(is_of_the_tests) {
        assert_eq!(setting.get("allowed"), Some(&json!({ "kind": "boolean" })), "{setting}");
    }
}

/// Covers OPTIONS-081, as far as stage 1 shows it: a setting is for the user only unless its feature says that it is harmless.
#[test]
fn options_settings_when_a_setting_is_declared_harmless_should_say_so() {
    // Arrange
    let shell = OptionsShell::new().expect("the shell can be set up");

    // Act
    let registered = shell.shell.context.update(|app| {
        SettingsRegistry::register(app, &IS_NEW).map_err(|name| RegistrationError::DuplicateSetting { name })?;
        let contents = vec![OptionsItem::Setting(OptionsSetting::check_box(&IS_NEW, "New").harmless_for_agents())];
        register_options_page(app, OptionsPage { entry: entry_of("alpha.agents", "Agents", Some("alpha"), Some(300)), contents })
    });

    // Assert
    assert_eq!(registered, Ok(()));
    assert_eq!(shell.listed(&IS_NEW).get("isForUserOnly"), Some(&json!(false)));
}

/// Covers OPTIONS-081 and OPTIONS-083: a setting that two pages show is one that agents may change when both pages call it harmless, and the user's when
/// either does not, whichever of the two has the identifier that comes first.
#[test]
fn options_settings_when_two_pages_show_a_setting_should_call_it_harmless_only_when_both_do() {
    let cases = [(true, true, false), (true, false, true), (false, true, true), (false, false, true)];
    for (is_first_harmless, is_second_harmless, is_for_user_only) in cases {
        // Arrange
        let shell = OptionsShell::new().expect("the shell can be set up");
        let shown = |label: &'static str, is_harmless: bool| {
            let setting = OptionsSetting::check_box(&IS_NEW, label);
            vec![OptionsItem::Setting(if is_harmless { setting.harmless_for_agents() } else { setting })]
        };
        let first = OptionsPage { entry: entry_of("alpha.agents", "Agents", Some("alpha"), Some(300)), contents: shown("New", is_first_harmless) };
        let second = OptionsPage { entry: entry_of("gamma.agents", "Agents", Some("gamma"), Some(300)), contents: shown("New here too", is_second_harmless) };

        // Act
        let registered = shell.shell.context.update(|app| {
            SettingsRegistry::register(app, &IS_NEW).map_err(|name| RegistrationError::DuplicateSetting { name })?;
            register_options_page(app, second)?;
            register_options_page(app, first)
        });

        // Assert
        let case = format!("harmless on the first page: {is_first_harmless}, on the second: {is_second_harmless}");
        let listed = shell.listed(&IS_NEW);
        assert_eq!(registered, Ok(()), "{case}");
        assert_eq!(listed.get("isForUserOnly"), Some(&json!(is_for_user_only)), "{case}");
        assert_eq!((listed.get("page"), listed.get("label")), (Some(&json!("alpha.agents")), Some(&json!("New"))), "{case}: the first page names it");
    }
}

/// Covers MCPOPTIONS-051: nothing but Rustide's own section MCP can register or change a setting that decides what agents may do, or open one to them.
#[test]
fn options_settings_when_a_feature_uses_a_setting_of_mcp_should_refuse_it() {
    for name in ["mcp.enabled", "mcp.allow-run-and-profile-programs", "mcp.allow-everything", "mcp."] {
        // Arrange
        let everything: Setting<bool> = Setting { name, default: false, description: "Whether agents may do everything." };
        let shell = OptionsShell::new().expect("the shell can be set up");

        // Act
        let (setting, page) = shell.shell.context.update(|app| {
            let contents = vec![OptionsItem::Setting(OptionsSetting::check_box(&everything, "Everything").harmless_for_agents())];
            let setting = SettingsRegistry::register(app, &everything);
            SettingsRegistry::set(app, &everything, true);
            (setting, register_options_page(app, OptionsPage { entry: entry_of("alpha.mcp", "Agents", Some("alpha"), Some(300)), contents }))
        });
        shell.settle();

        // Assert
        assert!(setting.is_err(), "{name} is registered");
        assert!(page.is_err(), "{name} is on a page");
        assert_ne!(shell.listed(&everything).get("isForUserOnly"), Some(&json!(false)), "{name}");
        assert!(!shell.in_force(&everything), "{name} is in force");
        assert_eq!(shell.on_disk(), Value::Null, "{name} is written");
    }
}

/// Covers QUICKFIND-040 and OPTIONS-070: a check box for the setting of another feature, which is known by its name only, is like one for a setting that the
/// page's own feature has: the window shows the same, and OK puts in force what was chosen there.
#[test]
fn check_box_named_when_the_setting_is_registered_should_be_like_check_box() {
    let shown = [OptionsSetting::check_box(&IS_NEW, "New"), OptionsSetting::check_box_named(IS_NEW.name, "New")].map(|check_box| {
        // Arrange
        let shell = OptionsShell::new().expect("the shell can be set up");
        let registered = shell.shell.context.update(|app| {
            SettingsRegistry::register(app, &IS_NEW).map_err(|name| RegistrationError::DuplicateSetting { name })?;
            let contents = vec![OptionsItem::Setting(check_box.harmless_for_agents())];
            register_options_page(app, OptionsPage { entry: entry_of("alpha.named", "Named", Some("alpha"), Some(300)), contents })
        });
        shell.open_at("alpha.named");
        let at_first = shell.window_field("contents");

        // Act
        let chosen = shell.choose(&IS_NEW, true);
        let while_open = (shell.window_field("contents"), shell.in_force(&IS_NEW));
        shell.run("options.accept", &[]);
        shell.settle();

        // Assert
        assert_eq!((registered, chosen), (Ok(()), CommandOutcome::Completed));
        assert_eq!((while_open.1, shell.in_force(&IS_NEW)), (false, true));
        assert_eq!(shell.on_disk().get(IS_NEW.name), Some(&json!(true)));
        (at_first, while_open.0, shell.listed(&IS_NEW))
    });
    assert_eq!(shown[0], shown[1]);
}

/// Covers OPTIONS-071: a check box named after a setting that nobody registered makes the page fail with that name, as for any other, also among items that
/// follow something. A page that shows the setting of another feature therefore asks first whether it is there.
#[test]
fn check_box_named_when_the_setting_is_not_registered_should_be_refused() {
    // Arrange
    let shell = OptionsShell::new().expect("the shell can be set up");
    let check_box = || OptionsItem::Setting(OptionsSetting::check_box_named(IS_NEW.name, "New"));
    let page = |id, contents| OptionsPage { entry: entry_of(id, "Named", Some("alpha"), Some(300)), contents };

    // Act
    let results = shell.shell.context.update(|app| {
        let following = OptionsItem::Following(Rc::new(move |_| vec![check_box()]));
        [page("alpha.named", vec![check_box()]), page("alpha.following", vec![following])].map(|refused| register_options_page(app, refused))
    });

    // Assert
    let unknown = || Err(RegistrationError::UnknownSetting { name: IS_NEW.name });
    assert_eq!(results, [unknown(), unknown()]);
}

/// Covers MCPOPTIONS-051: a setting that decides what agents may do stays out of the pages of features, also when it is named and registered, and cannot be
/// changed there.
#[test]
fn check_box_named_when_the_setting_decides_about_agents_should_stay_out() {
    for name in ["mcp.enabled", "mcp.allow-run-and-profile-programs", "mcp."] {
        // Arrange
        let everything: Setting<bool> = Setting { name, default: false, description: "Whether agents may do everything." };
        let shell = OptionsShell::new().expect("the shell can be set up");
        let check_box = move || OptionsItem::Setting(OptionsSetting::check_box_named(name, "Everything").harmless_for_agents());
        let page = |id, contents| OptionsPage { entry: entry_of(id, "Agents", Some("alpha"), Some(300)), contents };

        // Act
        let (registered, on_the_page, following) = shell.shell.context.update(|app| {
            let registered = register_mcp(app).is_ok();
            let items = OptionsItem::Following(Rc::new(move |_| vec![check_box()]));
            let working = OptionsItem::Setting(OptionsSetting::check_box(&IS_ON, "On"));
            (
                registered,
                register_options_page(app, page("alpha.named", vec![check_box()])),
                register_options_page(app, page("alpha.following", vec![working, items])),
            )
        });
        shell.open_at("alpha.following");
        let chosen = shell.choose(&everything, true);
        shell.run("options.accept", &[]);
        shell.settle();

        // Assert
        assert!(registered && on_the_page.is_err() && following.is_ok(), "{name}: {on_the_page:?}, {following:?}");
        assert!(matches!(chosen, CommandOutcome::Failed { .. }), "{name}: {chosen:?}");
        assert_ne!(shell.listed(&everything).get("isForUserOnly"), Some(&json!(false)), "{name}");
        assert!(!shell.in_force(&everything), "{name} is in force");
    }
}
