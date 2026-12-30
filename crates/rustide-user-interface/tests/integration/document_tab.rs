//! Integration tests for the tabs of the document well: how wide they are and what color they have, each as its setting says (DOCWELL-008, DOCWELL-013,
//! DOCWELL-039 to DOCWELL-041).

use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    time::Duration,
};

use async_channel::{Receiver, Sender};
use gpui::{AppContext as _, Bounds, Hsla, Modifiers, Pixels, Point, TestAppContext, VisualTestContext, point, px, size};
use rustide_commands::CommandError;
use rustide_host_protocol::{EvaluatedProject, ProjectEvaluationOutcome, ProjectItem};
use rustide_theme::{LogicalPixels, Theme, ThemeColor};
use rustide_user_interface::{ACTIVATE_DOCUMENT, ActiveTheme, DocumentEntry, OPEN_FILE, PIN_TAB, SET_TAB_LAYOUT, SolutionService, TAB_LIST, to_color};
use rustide_workspace::{SolutionFile, SolutionLoad, SolutionLoadEvent, WorkspaceError};
use serde_json::{Value, json};

use crate::{
    chosen_settings::{choose, not_registered, start_with_file},
    document_well::{NEW_TABS_TO_THE_RIGHT, bounds_of, file, many_names, open_window, paths_in, run, run_with, shell, state, tab_bounds, window_state},
    fake_document_view::FakeDocumentView,
    file_command_shell::EXPLORER,
    focus_after_closing::FocusShell,
    main_window::tooltip_after_resting_at,
};

/// The setting of how narrow a tab may be (DOCWELL-008).
const MINIMUM_TAB_WIDTH: &str = "document-well.minimum-tab-width";

/// The setting of how wide a tab may be (DOCWELL-008).
const MAXIMUM_TAB_WIDTH: &str = "document-well.maximum-tab-width";

/// The setting of what decides a tab's color (DOCWELL-013).
const COLOR_TABS_BY: &str = "document-well.color-tabs-by";

/// The colors a tab can have, by the names of DOCWELL-041, in the order in which projects take them (THEMEDARK-290).
const TAB_COLORS: [(&str, ThemeColor); 13] = [
    ("lavender", ThemeColor::rgb(0x91, 0x83, 0xEE)),
    ("gold", ThemeColor::rgb(0xD0, 0xB1, 0x32)),
    ("cyan", ThemeColor::rgb(0x31, 0xB0, 0xCD)),
    ("burgundy", ThemeColor::rgb(0xCE, 0x64, 0x69)),
    ("green", ThemeColor::rgb(0x6B, 0xA0, 0x2B)),
    ("brown", ThemeColor::rgb(0xBC, 0x8F, 0x6F)),
    ("royal-blue", ThemeColor::rgb(0x5B, 0xB2, 0xFA)),
    ("pumpkin", ThemeColor::rgb(0xD6, 0x75, 0x40)),
    ("gray", ThemeColor::rgb(0xBD, 0xBD, 0xBD)),
    ("volt", ThemeColor::rgb(0xCA, 0xCD, 0x38)),
    ("teal", ThemeColor::rgb(0x2A, 0xA0, 0xA4)),
    ("magenta", ThemeColor::rgb(0xD9, 0x57, 0xA7)),
    ("pink", ThemeColor::rgb(0xE0, 0xA2, 0xA4)),
];

/// The fill of an active or highlighted tab without a color (THEMEDARK-182).
const UNCOLORED_FILL: ThemeColor = ThemeColor::rgb(0x3D, 0x3D, 0x3D);

/// The fill of an inactive tab and of a row of the tab list under the pointer (THEMEDARK-038, THEMEDARK-064).
const POINTED_FILL: ThemeColor = ThemeColor::rgb(0x3D, 0x3D, 0x3D);

/// The frame of the marked row of the tab list (THEMEDARK-064).
const MARK_FRAME: ThemeColor = ThemeColor::rgb(0x70, 0x70, 0x70);

/// A name whose tab needs less room than the default maximum, and more than the default minimum.
const SHORT: &str = "a.txt";

/// Where the icon of an upright pin is drawn: every icon can be found by `icon-` and its name.
const PIN: &str = "icon-pin";

/// Where the icon of a pin that lies on its side is drawn.
const PIN_LYING: &str = "icon-pin-lying";

/// Returns a name that needs more room than any tab may have.
fn long_name() -> String {
    format!("{}.txt", "Customer".repeat(25))
}

/// Returns how far it is from the left edge of the tab of the document called `name` to the left edge of the next one, called `next`. It is no number when one
/// of them is not drawn, which is neither equal to a width nor more or less than it.
fn pitch(window: &mut VisualTestContext, name: &str, next: &str) -> f32 {
    let mut left = |tab: &str| tab_bounds(window, tab).map_or(f32::NAN, |bounds| f32::from(bounds.left()));
    left(next) - left(name)
}

/// Returns the widths, each with the gap after it, of a tab with the name [`SHORT`] and one with a [`long_name`].
fn short_and_long(window: &mut VisualTestContext) -> (f32, f32) {
    let long = long_name();
    (pitch(window, SHORT, &long), pitch(window, &long, "z.txt"))
}

/// Opens [`SHORT`], a [`long_name`] and `z.txt`, in this order, in a window that has room for tabs of every width.
///
/// # Errors
///
/// Returns why the shell's commands could not be registered.
fn open_short_and_long(context: &mut TestAppContext) -> Result<VisualTestContext, CommandError> {
    let (_solution, documents, _created) = shell(context, |_| true)?;
    choose(context, NEW_TABS_TO_THE_RIGHT, json!(true));
    for name in [SHORT, &long_name(), "z.txt"] {
        run(context, OPEN_FILE, Some(&file(name)));
    }
    let window = open_window(context, &documents);
    window.simulate_resize(size(px(1800.0), px(600.0)));
    window.run_until_parked();
    Ok(window)
}

/// Makes the font of the user interface so small that a tab with a short name needs less than 60 px, and draws the window again.
fn use_a_small_font(window: &mut VisualTestContext) {
    let mut theme = Theme::dark();
    theme.fonts.user_interface_size = LogicalPixels::new(1.0);
    window.update(|drawn, app| {
        app.set_global(ActiveTheme(theme));
        drawn.refresh();
    });
    window.run_until_parked();
}

/// Returns whether `width` is `expected`, but for the rounding to whole pixels.
fn is_about(width: f32, expected: f32) -> bool {
    (width - expected).abs() < 1.0
}

/// Returns whether `width` is the width of a tab whose name was shortened to fit in `limit`: one more character would not fit.
fn fills(width: f32, limit: f32) -> bool {
    let letter = Theme::dark().fonts.user_interface_size.get();
    width <= limit && width > limit - letter
}

/// Covers DOCWELL-004, DOCWELL-008, DOCWELL-013, DOCWELL-027 and ADR 0004.
#[test]
fn register_shell_commands_when_called_should_register_the_settings_of_the_document_well() {
    // Arrange
    let context = TestAppContext::single();
    let names = [MINIMUM_TAB_WIDTH, MAXIMUM_TAB_WIDTH, COLOR_TABS_BY, "document-well.pinned-tabs-have-their-own-row", NEW_TABS_TO_THE_RIGHT];

    // Act
    shell(&context, |_| true).expect("the commands are new");

    // Assert
    assert_eq!(not_registered(&context, &names), Vec::<&str>::new());
}

/// Covers DOCWELL-008 with its defaults: a tab is as wide as its label needs, but at most 215 px with the gap after it.
#[test]
fn render_when_no_tab_width_was_chosen_should_keep_tabs_within_the_default_maximum() {
    // Arrange
    let mut context = TestAppContext::single();

    // Act
    let mut window = open_short_and_long(&mut context).expect("the commands are new");

    // Assert
    let (short, long) = short_and_long(&mut window);
    assert!((60.0..150.0).contains(&short), "a short name needs less than the maximum: {short}");
    assert!(fills(long, 215.0), "a shortened name keeps as many characters as fit, and the gap after the tab counts: {long}");
}

/// Covers DOCWELL-008 with its defaults: a tab whose label needs less is 60 px wide with the gap after it, whether it is active or not.
#[test]
fn render_when_a_label_needs_less_than_the_default_minimum_should_widen_the_tab_to_it() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut window = open_short_and_long(&mut context).expect("the commands are new");

    // Act
    use_a_small_font(&mut window);
    let inactive = short_and_long(&mut window).0;
    run(&context, ACTIVATE_DOCUMENT, Some(&file(SHORT)));
    window.run_until_parked();
    let active = short_and_long(&mut window).0;

    // Assert
    assert!(is_about(inactive, 60.0), "an inactive tab: {inactive}");
    assert!(is_about(active, 60.0), "the active tab: {active}");
}

/// Covers DOCWELL-008: both limits take effect at once, and when the minimum is above the maximum the maximum counts for both.
#[test]
fn render_when_the_tab_widths_change_should_follow_them_at_once() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut window = open_short_and_long(&mut context).expect("the commands are new");
    let needed = short_and_long(&mut window).0;
    let steps = [
        ("a smaller maximum", MAXIMUM_TAB_WIDTH, 120, (needed, 120.0)),
        ("a minimum above the maximum", MINIMUM_TAB_WIDTH, 300, (120.0, 120.0)),
        ("a maximum above the minimum again", MAXIMUM_TAB_WIDTH, 400, (300.0, 400.0)),
        ("the largest minimum, above the maximum", MINIMUM_TAB_WIDTH, 500, (400.0, 400.0)),
        ("the largest maximum", MAXIMUM_TAB_WIDTH, 500, (500.0, 500.0)),
        ("the smallest minimum", MINIMUM_TAB_WIDTH, 40, (needed, 500.0)),
        ("the smallest maximum", MAXIMUM_TAB_WIDTH, 40, (40.0, 40.0)),
        ("the default maximum", MAXIMUM_TAB_WIDTH, 215, (needed, 215.0)),
    ];

    for (case, setting, value, (short, long)) in steps {
        // Act
        choose(&context, setting, json!(value));

        // Assert
        let widths = short_and_long(&mut window);
        assert!(is_about(widths.0, short), "{case}: the short name's tab is {} wide, not {short}", widths.0);
        assert!(fills(widths.1, long), "{case}: the long name's tab is {} wide, not {long}", widths.1);
    }
}

/// Covers DOCWELL-008 and ADR 0004, point 3: a width in the settings file counts from 40 to 500; anything else is as if the user had chosen nothing.
#[test]
fn render_when_the_settings_file_has_tab_widths_should_use_those_that_are_allowed() {
    // Arrange: the first number is the width of a tab that needs less than 60 px, the second that of one that needs more than 500 px.
    let cases = [
        ("the default", json!({}), (60.0, 215.0)),
        ("the largest", json!({ MINIMUM_TAB_WIDTH: 500, MAXIMUM_TAB_WIDTH: 500 }), (500.0, 500.0)),
        ("the smallest", json!({ MINIMUM_TAB_WIDTH: 40, MAXIMUM_TAB_WIDTH: 40 }), (40.0, 40.0)),
        ("a minimum above the maximum", json!({ MINIMUM_TAB_WIDTH: 300, MAXIMUM_TAB_WIDTH: 100 }), (100.0, 100.0)),
        ("too large", json!({ MINIMUM_TAB_WIDTH: 501, MAXIMUM_TAB_WIDTH: 501 }), (60.0, 215.0)),
        ("too small", json!({ MINIMUM_TAB_WIDTH: 39, MAXIMUM_TAB_WIDTH: 39 }), (60.0, 215.0)),
        ("zero and less", json!({ MINIMUM_TAB_WIDTH: -1, MAXIMUM_TAB_WIDTH: 0 }), (60.0, 215.0)),
        ("far too large", json!({ MINIMUM_TAB_WIDTH: 1e300, MAXIMUM_TAB_WIDTH: u64::MAX }), (60.0, 215.0)),
        ("other types", json!({ MINIMUM_TAB_WIDTH: "300", MAXIMUM_TAB_WIDTH: [100] }), (60.0, 215.0)),
        ("nothing", json!({ MINIMUM_TAB_WIDTH: null, MAXIMUM_TAB_WIDTH: null }), (60.0, 215.0)),
        ("one wrong, one right", json!({ MINIMUM_TAB_WIDTH: true, MAXIMUM_TAB_WIDTH: 300 }), (60.0, 300.0)),
    ];

    for (case, values, (short, long)) in cases {
        let mut context = TestAppContext::single();
        let _folder = start_with_file(&context, &values).expect("the settings file can be written");

        // Act
        let mut window = open_short_and_long(&mut context).expect("the commands are new");

        // Assert
        let long_now = short_and_long(&mut window).1;
        use_a_small_font(&mut window);
        let short_now = short_and_long(&mut window).0;
        assert!(fills(long_now, long), "{case}: the long name's tab is {long_now} wide, not {long}");
        assert!(is_about(short_now, short), "{case}: the short name's tab is {short_now} wide, not {short}");
    }
}

/// Covers DOCWELL-008: the maximum decides how many tabs fit in one row, and in several rows tabs are not stretched to fill a row.
#[test]
fn render_when_the_maximum_tab_width_changes_should_show_as_many_tabs_as_fit_and_stretch_none() {
    // Arrange
    let mut context = TestAppContext::single();
    let (_solution, documents, _created) = shell(&context, |_| true).expect("the commands are new");
    let names: Vec<String> = (10..40).map(|index| format!("{}{index}.txt", "Customer".repeat(6))).collect();
    for name in &names {
        run(&context, OPEN_FILE, Some(&file(name)));
    }
    let mut window = open_window(&mut context, &documents);
    let hidden = |shown: &mut VisualTestContext| paths_in(&window_state(shown)["hidden"]).len();

    // Act
    let by_default = hidden(&mut window);
    choose(&context, MAXIMUM_TAB_WIDTH, json!(100));
    let narrower = hidden(&mut window);
    choose(&context, MAXIMUM_TAB_WIDTH, json!(400));
    let wider = hidden(&mut window);
    run_with(&context, SET_TAB_LAYOUT, &[("layout", "multiple-rows")]);
    window.run_until_parked();

    // Assert
    assert!(narrower < by_default && by_default < wider, "hidden tabs: {narrower} at 100 px, {by_default} at 215 px, {wider} at 400 px");
    assert_eq!(hidden(&mut window), 0, "DOCWELL-034");
    let bounds: Vec<Bounds<Pixels>> = names.iter().map(|name| tab_bounds(&mut window, name).expect("every tab is drawn in rows")).collect();
    let widths: Vec<f32> = bounds.iter().map(|tab| f32::from(tab.size.width)).collect();
    assert!(widths.windows(2).all(|pair| is_about(pair[0], pair[1])), "names of the same length give tabs of the same width in every row: {widths:?}");
    assert!(bounds.iter().any(|tab| tab.top() != bounds[0].top()), "there are several rows");
}

/// Covers DOCWELL-008: a tab grows when its document gets unsaved changes, so a width measured before does not count any more.
#[test]
fn render_when_a_document_changes_should_give_its_label_the_room_it_needs_now() {
    // Arrange
    let mut context = TestAppContext::single();
    let (_solution, documents, created) = shell(&context, |_| true).expect("the commands are new");
    choose(&context, NEW_TABS_TO_THE_RIGHT, json!(true));
    for name in ["notes.txt", "other.txt"] {
        run(&context, OPEN_FILE, Some(&file(name)));
    }
    let mut window = open_window(&mut context, &documents);
    let clean = pitch(&mut window, "notes.txt", "other.txt");
    let view = created.borrow().first().cloned().expect("the first document has a view");

    // Act
    context.update(|app| {
        view.update(app, |fake, view_context| {
            fake.is_dirty = true;
            view_context.notify();
        });
    });
    window.run_until_parked();

    // Assert
    let dirty = pitch(&mut window, "notes.txt", "other.txt");
    assert!(dirty > clean, "the label has a star more: {clean}, then {dirty}");
}

/// Covers RENAME-011: a document with a change that is only drawn has the star in its tab, and is no changed document.
#[test]
fn render_when_a_document_shows_a_preview_should_have_the_star_without_unsaved_changes() {
    // Arrange
    let mut context = TestAppContext::single();
    let (_solution, documents, created) = shell(&context, |_| true).expect("the commands are new");
    choose(&context, NEW_TABS_TO_THE_RIGHT, json!(true));
    for name in ["notes.txt", "other.txt"] {
        run(&context, OPEN_FILE, Some(&file(name)));
    }
    let mut window = open_window(&mut context, &documents);
    let clean = pitch(&mut window, "notes.txt", "other.txt");
    let view = created.borrow().first().cloned().expect("the first document has a view");

    // Act
    context.update(|app| {
        view.update(app, |fake, view_context| {
            fake.has_preview = true;
            view_context.notify();
        });
    });
    window.run_until_parked();

    // Assert
    assert!(pitch(&mut window, "notes.txt", "other.txt") > clean, "the label has a star more");
    let is_dirty = context.read(|app| documents.read(app).find(&file("notes.txt")).map(|entry| entry.is_dirty(app)));
    assert_eq!(is_dirty, Some(false));
}

/// Returns the color's name in the state of the open document called `name`; `None` when the document or its color is missing from the state.
fn color_of(context: &TestAppContext, name: &str) -> Option<Value> {
    color_at_path(context, &file(name))
}

/// Returns the color's name in the state of the open document at `path`; `None` when the document or its color is missing from the state.
fn color_at_path(context: &TestAppContext, path: &Path) -> Option<Value> {
    let state = state(context);
    let documents = state.get("documents")?.as_array()?;
    documents.iter().find(|document| document.get("path") == Some(&json!(path.to_string_lossy())))?.get("tabColor").cloned()
}

/// Returns the names of the colors a tab can have.
fn color_names() -> Vec<Value> {
    TAB_COLORS.iter().map(|(name, _)| json!(name)).collect()
}

/// Covers DOCWELL-013, DOCWELL-039 and DOCWELL-041: by default, the last extension of the file decides the color.
#[test]
fn state_when_files_of_known_kinds_are_open_should_name_the_color_of_each_kind() {
    // Arrange
    let context = TestAppContext::single();
    shell(&context, |_| true).expect("the commands are new");
    let table: [(&str, &[&str]); 13] = [
        ("teal", &["cs", "csx"]),
        ("lavender", &["sln", "slnx", "slnf", "csproj", "fsproj", "vbproj", "props", "targets", "nuspec"]),
        ("royal-blue", &["ts", "tsx", "mts", "cts"]),
        ("gold", &["js", "jsx", "mjs", "cjs"]),
        ("volt", &["json", "jsonc"]),
        ("cyan", &["razor", "cshtml"]),
        ("pumpkin", &["html", "htm", "svg"]),
        ("magenta", &["css", "scss", "less"]),
        ("green", &["xaml", "axaml"]),
        ("brown", &["xml", "config", "resx", "xsd", "xslt"]),
        ("burgundy", &["yml", "yaml", "toml", "ini", "editorconfig"]),
        ("pink", &["sql"]),
        ("gray", &["txt", "md", "log"]),
    ];
    let by_extension = table.iter().flat_map(|(color, extensions)| extensions.iter().map(|extension| (format!("Customer.{extension}"), *color)));
    let special = [
        ("UPPER.CS", "teal"),
        ("Order.Json", "volt"),
        ("Customer.razor.cs", "teal"),
        ("Customer.cs.razor", "cyan"),
        ("Customer.min.js", "gold"),
        (".editorconfig", "burgundy"),
        ("Dockerfile", "gray"),
        ("cs", "gray"),
    ];
    let cases: Vec<(String, &str)> = by_extension.chain(special.iter().map(|(name, color)| ((*name).to_owned(), *color))).collect();

    // Act
    for (name, _) in &cases {
        run(&context, OPEN_FILE, Some(&file(name)));
    }

    // Assert
    for (name, color) in &cases {
        assert_eq!(color_of(&context, name), Some(json!(color)), "DOCWELL-039: {name}");
    }
}

/// Covers DOCWELL-039: an extension that is not in the table has one of the colors, always the same, and not every such extension has the same one.
#[test]
fn state_when_files_of_unknown_kinds_are_open_should_give_each_kind_the_same_color_after_every_start() {
    // Arrange
    let extensions = ["gitignore", "proto", "rs", "go", "py", "java", "kt", "bat", "ps1", "sh", "lua", "zig", "7z", "\u{f6}\u{e4}", "unusually-long-extension"];
    let colors_after_a_start = |name_of: &dyn Fn(&str) -> String| -> Vec<Option<Value>> {
        let context = TestAppContext::single();
        shell(&context, |_| true).expect("the commands are new");
        let names: Vec<String> = extensions.iter().map(|extension| name_of(extension)).collect();
        for name in &names {
            run(&context, OPEN_FILE, Some(&file(name)));
        }
        names.iter().map(|name| color_of(&context, name)).collect()
    };

    // Act
    let first = colors_after_a_start(&|extension| format!("Customer.{extension}"));
    let second = colors_after_a_start(&|extension| format!("other.file.{extension}"));
    let upper_case = colors_after_a_start(&|extension| format!("Customer.{}", extension.to_uppercase()));
    let only_dot = colors_after_a_start(&|extension| format!(".{extension}"));

    // Assert
    for (extension, color) in extensions.iter().zip(&first) {
        assert!(color.as_ref().is_some_and(|color| color_names().contains(color)), "{extension} has one of the colors: {color:?}");
    }
    assert_eq!(second, first, "the name before the extension and the start do not matter");
    assert_eq!(upper_case, first, "the case does not matter");
    assert_eq!(only_dot, first, "what follows the only dot is the extension");
    let different: BTreeSet<String> = first.iter().flatten().map(Value::to_string).collect();
    assert!(different.len() > 3, "the letters decide: {different:?}");
}

/// Covers DOCWELL-013: the choices take effect at once, and one that is not implemented or does not exist is as if the user had chosen nothing.
#[test]
fn state_when_what_colors_the_tabs_changes_should_name_the_new_color_at_once() {
    // Arrange
    let context = TestAppContext::single();
    shell(&context, |_| true).expect("the commands are new");
    for name in ["Customer.cs", "readme.md"] {
        run(&context, OPEN_FILE, Some(&file(name)));
    }
    let by_kind = (Some(json!("teal")), Some(json!("gray")));
    let none = (Some(Value::Null), Some(Value::Null));
    let by_default = (color_of(&context, "Customer.cs"), color_of(&context, "readme.md"));
    let steps = [
        ("none", json!("none"), &none),
        ("the default", json!("file-extension"), &by_kind),
        ("by project, without a solution", json!("project"), &none),
        ("not implemented", json!("regular-expression"), &by_kind),
        ("none again", json!("none"), &none),
        ("an unknown choice", json!("rainbow"), &by_kind),
        ("another case", json!("None"), &by_kind),
        ("another type", json!(0), &by_kind),
    ];

    for (case, value, expected) in steps {
        // Act
        choose(&context, COLOR_TABS_BY, value);

        // Assert
        let colors = (color_of(&context, "Customer.cs"), color_of(&context, "readme.md"));
        assert_eq!(&colors, expected, "case: {case}");
    }
    assert_eq!(by_default, by_kind, "DOCWELL-013: by file extension by default");
}

/// Covers DOCWELL-013 and ADR 0004: what the settings file says counts, unless it is no choice.
#[test]
fn state_when_the_settings_file_says_what_colors_the_tabs_should_follow_it() {
    // Arrange
    let cases = [
        ("none", json!("none"), Value::Null),
        ("by project", json!("project"), Value::Null),
        ("the default", json!("file-extension"), json!("teal")),
        ("not implemented", json!("regular-expression"), json!("teal")),
        ("an unknown choice", json!("by-mood"), json!("teal")),
        ("empty", json!(""), json!("teal")),
        ("another type", json!({ "by": "project" }), json!("teal")),
    ];

    for (case, value, expected) in cases {
        let context = TestAppContext::single();
        let _folder = start_with_file(&context, &json!({ COLOR_TABS_BY: value })).expect("the settings file can be written");
        shell(&context, |_| true).expect("the commands are new");

        // Act
        run(&context, OPEN_FILE, Some(&file("Customer.cs")));

        // Assert
        assert_eq!(color_of(&context, "Customer.cs"), Some(expected), "case: {case}");
    }
}

/// A solution with more projects than there are colors. Its file lists the projects from the last name to the first, and each holds one file.
struct ManyProjects {
    /// The solution.
    solution: SolutionFile,
    /// Where the events of its load go.
    sender: Sender<SolutionLoadEvent>,
    /// Where the load takes them from.
    events: Receiver<SolutionLoadEvent>,
}

impl ManyProjects {
    /// How many projects the solution has.
    const COUNT: usize = TAB_COLORS.len() + 2;

    /// Creates the solution, of which nothing has loaded yet.
    ///
    /// # Errors
    ///
    /// Returns why the solution file is not valid.
    fn new() -> Result<Self, WorkspaceError> {
        let projects: Vec<String> = (0..Self::COUNT).rev().map(|index| format!("<Project Path=\"Project{index:02}/Project{index:02}.csproj\" />")).collect();
        let solution = SolutionFile::parse(&file("Many.slnx"), &format!("<Solution>{}</Solution>", projects.concat()))?;
        let (sender, events) = async_channel::unbounded();
        Ok(Self { solution, sender, events })
    }

    /// Returns the folder of the project `index`, in the order of the names.
    fn project_folder(&self, index: usize) -> PathBuf {
        self.solution.folder().join(format!("Project{index:02}"))
    }

    /// Returns the file that the project `index` holds.
    fn project_file(&self, index: usize) -> PathBuf {
        self.project_folder(index).join("Customer.cs")
    }

    /// Reports the project `index` as evaluated.
    fn evaluate_project(&self, index: usize) {
        let path = self.project_file(index).to_string_lossy().into_owned();
        let project = EvaluatedProject {
            is_web_project: false,
            is_test_project: false,
            is_sdk_style: true,
            properties_folder: None,
            target_frameworks: vec!["net10.0".to_owned()],
            root_namespace: None,
            language_version: None,
            items: vec![ProjectItem { item_type: "Compile".to_owned(), path, link: None, dependent_upon: None }],
            item_patterns: Vec::new(),
            package_references: Vec::new(),
            project_references: Vec::new(),
            framework_references: Vec::new(),
            analyzers: Vec::new(),
            start_target: None,
            restore: None,
            input_files: None,
            assembly_name: None,
        };
        let project_path = self.project_folder(index).join(format!("Project{index:02}.csproj"));
        self.send(SolutionLoadEvent::ProjectEvaluated { project_path, outcome: ProjectEvaluationOutcome::Evaluated { project: Box::new(project) } });
    }

    /// Sends `event` to the load.
    fn send(&self, event: SolutionLoadEvent) {
        assert!(self.sender.try_send(event).is_ok(), "the receiver stays open");
    }
}

/// Covers DOCWELL-013 and THEMEDARK-290: with `project`, the projects take the colors in the order of their names, starting again after the last one.
#[test]
fn state_when_tabs_are_colored_by_project_should_give_the_projects_the_colors_in_the_order_of_their_names() {
    // Arrange
    let context = TestAppContext::single();
    let (solution, _documents, _created) = shell(&context, |_| true).expect("the commands are new");
    choose(&context, COLOR_TABS_BY, json!("project"));
    let projects = ManyProjects::new().expect("the solution file is valid");
    let files: Vec<PathBuf> = (0..ManyProjects::COUNT).map(|index| projects.project_file(index)).collect();
    let outside = projects.project_folder(0).join("Outside.cs");
    for path in files.iter().chain([&outside]) {
        run(&context, OPEN_FILE, Some(path));
    }
    let colors = || files.iter().map(|path| color_at_path(&context, path)).collect::<Vec<_>>();
    let load = SolutionLoad::with_events(projects.events.clone());

    // Act
    let without_a_solution = colors();
    context.update(|app| solution.update(app, |service, service_context| service.open_load(load, service_context)));
    projects.send(SolutionLoadEvent::SolutionRead(projects.solution.clone()));
    projects.evaluate_project(1);
    context.run_until_parked();
    let while_loading = colors();
    for index in (0..ManyProjects::COUNT).filter(|index| *index != 1) {
        projects.evaluate_project(index);
    }
    projects.send(SolutionLoadEvent::Finished);
    context.run_until_parked();
    let loaded = colors();
    let outside_color = color_at_path(&context, &outside);
    context.update(|app| solution.update(app, SolutionService::close));
    context.run_until_parked();
    let closed = colors();

    // Assert
    let none = vec![Some(Value::Null); ManyProjects::COUNT];
    let expected: Vec<Option<Value>> = color_names().into_iter().cycle().take(ManyProjects::COUNT).map(Some).collect();
    let mut only_the_second = none.clone();
    only_the_second[1].clone_from(&expected[1]);
    assert_eq!(without_a_solution, none, "no file is in a project");
    assert_eq!(while_loading, only_the_second, "a project's place among all the projects counts, also while the others load");
    assert_eq!(loaded, expected);
    assert_eq!(outside_color, Some(Value::Null), "a file of no project has no color, even in a project's folder");
    assert_eq!(closed, none, "the solution is closed");
}

/// Covers DOCWELL-040 and NUGET-002: a document about one project has the color of that project while the tabs are colored by project, and no color otherwise.
#[test]
fn state_when_a_document_is_about_one_project_should_give_it_the_color_of_that_project_alone() {
    // Arrange
    let context = TestAppContext::single();
    let (solution, documents, _created) = shell(&context, |_| true).expect("the commands are new");
    choose(&context, COLOR_TABS_BY, json!("project"));
    let projects = ManyProjects::new().expect("the solution file is valid");
    let load = SolutionLoad::with_events(projects.events.clone());
    context.update(|app| solution.update(app, |service, service_context| service.open_load(load, service_context)));
    projects.send(SolutionLoadEvent::SolutionRead(projects.solution.clone()));
    (0..ManyProjects::COUNT).for_each(|index| projects.evaluate_project(index));
    projects.send(SolutionLoadEvent::Finished);
    context.run_until_parked();
    let (project, tab) = (projects.project_folder(1).join("Project01.csproj"), Path::new("nuget:1"));
    let view = context.update(|app| {
        app.new(|view_context| {
            let mut view = FakeDocumentView::new(tab, view_context);
            view.is_file = false;
            view.colored_project = Some(project);
            view
        })
    });

    // Act
    context.update(|app| {
        let entry = DocumentEntry::new(&view, app);
        documents.update(app, |well, well_context| well.open(entry, well_context));
    });
    let by_project = color_at_path(&context, tab);
    choose(&context, COLOR_TABS_BY, json!("file-extension"));
    let by_extension = color_at_path(&context, tab);
    choose(&context, COLOR_TABS_BY, json!("project"));
    context.run_until_parked();
    let by_project_again = color_at_path(&context, tab);

    // Assert
    let second = color_names().into_iter().nth(1);
    assert_eq!(by_project, second);
    assert_eq!(by_extension, Some(Value::Null), "it has no file whose kind could count");
    assert_eq!(by_project_again, second);
}

/// Covers DOCWELL-013 and DOCWELL-041 with hundreds of open documents.
#[test]
fn state_when_hundreds_of_documents_are_open_should_name_the_color_of_each_and_follow_the_setting() {
    // Arrange
    let mut context = TestAppContext::single();
    let (_solution, documents, _created) = shell(&context, |_| true).expect("the commands are new");
    let kinds = [("cs", "teal"), ("json", "volt"), ("md", "gray")];
    let names: Vec<(String, &str)> = kinds.iter().cycle().take(300).enumerate().map(|(index, (kind, color))| (format!("f{index}.{kind}"), *color)).collect();
    for (name, _) in &names {
        run(&context, OPEN_FILE, Some(&file(name)));
    }
    let mut window = open_window(&mut context, &documents);
    let colors = |shown: &mut VisualTestContext| -> Vec<Option<Value>> {
        window_state(shown)["documents"].as_array().map_or_else(Vec::new, |all| all.iter().map(|document| document.get("tabColor").cloned()).collect())
    };

    // Act
    let mut by_kind = colors(&mut window);
    choose(&context, COLOR_TABS_BY, json!("none"));
    let without = colors(&mut window);

    // Assert: the active document was brought into the strip, so the order is not the one in which they were opened.
    let mut expected: Vec<Option<Value>> = names.iter().map(|(_, color)| Some(json!(color))).collect();
    by_kind.sort_by_key(|color| format!("{color:?}"));
    expected.sort_by_key(|color| format!("{color:?}"));
    assert_eq!(by_kind, expected);
    assert_eq!(without, vec![Some(Value::Null); names.len()], "no tab has a color any more");
}

/// Returns the color of the box painted last at `position`, or `None` when none is.
fn painted_at(window: &mut VisualTestContext, position: Point<Pixels>) -> Option<Hsla> {
    let (quads, scale_factor) = window.update(|drawn, _| (drawn.painted_quads(), drawn.scale_factor()));
    let position = position.scale(scale_factor);
    let shown = quads.iter().filter(|quad| quad.bounds.contains(&position) && quad.content_mask.bounds.contains(&position));
    shown.filter_map(|quad| quad.background.as_solid()).rfind(|color| color.a > 0.0)
}

/// The colors a tab is painted in; none when it is not drawn.
#[derive(Debug, Default, PartialEq)]
struct TabLook {
    /// At its left edge, where an inactive tab has its stripe.
    left: Option<Hsla>,
    /// Inside, right of what the tab holds.
    fill: Option<Hsla>,
    /// At its top edge, right of the stripe.
    top: Option<Hsla>,
}

/// Returns how the tab of the document called `name` is painted.
fn tab_look(window: &mut VisualTestContext, name: &str) -> TabLook {
    let Some(bounds) = tab_bounds(window, name) else { return TabLook::default() };
    let middle = bounds.center().y;
    TabLook {
        left: painted_at(window, point(bounds.left() + px(2.0), middle)),
        fill: painted_at(window, point(bounds.right() - px(2.0), middle)),
        top: painted_at(window, point(bounds.center().x, bounds.top() + px(1.5))),
    }
}

/// Returns the color of the line under the strip, where no tab is.
fn line_under_the_strip(window: &mut VisualTestContext) -> Option<Hsla> {
    let strip = tab_bounds(window, "Customer.cs")?;
    let buttons = bounds_of(window, "document-tab-list".to_owned())?;
    painted_at(window, point(buttons.left() - px(20.0), strip.bottom() - px(1.0)))
}

/// Returns the color named `name` in THEMEDARK-290.
fn tab_color(name: &str) -> Option<Hsla> {
    TAB_COLORS.iter().find(|(color_name, _)| *color_name == name).map(|(_, color)| to_color(*color))
}

/// Opens `Customer.cs`, `order.json` and `readme.md`, of which the first is active, in a window.
///
/// # Errors
///
/// Returns why the shell's commands could not be registered.
fn open_three_kinds(context: &mut TestAppContext) -> Result<VisualTestContext, CommandError> {
    let (_solution, documents, _created) = shell(context, |_| true)?;
    for name in ["Customer.cs", "order.json", "readme.md"] {
        run(context, OPEN_FILE, Some(&file(name)));
    }
    run(context, ACTIVATE_DOCUMENT, Some(&file("Customer.cs")));
    Ok(open_window(context, &documents))
}

/// Covers DOCWELL-005, DOCWELL-006, DOCWELL-013 and THEMEDARK-290: the active tab and the line are in the active tab's color, an inactive tab has a stripe in
/// its own.
#[test]
fn render_when_tabs_have_colors_should_paint_each_in_its_own_and_the_line_in_the_active_ones() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut window = open_three_kinds(&mut context).expect("the commands are new");

    // Act
    let (active, inactive, line) = (tab_look(&mut window, "Customer.cs"), tab_look(&mut window, "order.json"), line_under_the_strip(&mut window));
    run(&context, ACTIVATE_DOCUMENT, Some(&file("order.json")));
    window.run_until_parked();
    let (left, entered, line_after) = (tab_look(&mut window, "Customer.cs"), tab_look(&mut window, "order.json"), line_under_the_strip(&mut window));

    // Assert
    let (teal, volt) = (tab_color("teal"), tab_color("volt"));
    let inactive_fill = Some(to_color(Theme::dark().colors.document_tab_inactive));
    assert_eq!((active.left, active.fill, active.top, line), (teal, teal, teal, teal), "DOCWELL-005: Customer.cs is active");
    assert_eq!((inactive.left, inactive.fill), (volt, inactive_fill), "DOCWELL-006: order.json is not");
    assert_eq!((entered.left, entered.fill, entered.top, line_after), (volt, volt, volt, volt), "DOCWELL-005: order.json is active");
    assert_eq!((left.left, left.fill), (teal, inactive_fill), "DOCWELL-006: Customer.cs is not");
}

/// Covers DOCWELL-040 and THEMEDARK-182: without colors the active tab has the accent line above it and along the strip, and no tab has a stripe or moves.
#[test]
fn render_when_tabs_have_no_colors_should_paint_the_accent_lines_and_no_stripe_and_move_nothing() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut window = open_three_kinds(&mut context).expect("the commands are new");
    let places = |shown: &mut VisualTestContext| -> Vec<Option<Bounds<Pixels>>> {
        let selectors = ["document-tab-Customer.cs", "document-tab-order.json", "document-tab-pin-order.json", "document-tab-close-Customer.cs"];
        selectors.iter().map(|selector| bounds_of(shown, (*selector).to_owned())).collect()
    };
    let colored = places(&mut window);

    // Act
    choose(&context, COLOR_TABS_BY, json!("none"));

    // Assert
    let (active, inactive) = (tab_look(&mut window, "Customer.cs"), tab_look(&mut window, "order.json"));
    let (accent, fill) = (Some(to_color(Theme::dark().colors.accent)), Some(to_color(UNCOLORED_FILL)));
    assert_eq!((active.left, active.fill, active.top), (fill, fill, accent), "the active tab");
    assert_eq!(line_under_the_strip(&mut window), accent, "the line along the bottom of the strip");
    assert_eq!(inactive.fill, Some(to_color(Theme::dark().colors.document_tab_inactive)), "the inactive tab");
    let is_stripe = |color: Option<Hsla>| color == accent || TAB_COLORS.iter().any(|(_, tab_color)| color == Some(to_color(*tab_color)));
    assert!(!is_stripe(inactive.left), "an inactive tab has no stripe: {inactive:?}");
    assert_eq!(places(&mut window), colored, "the tabs, their labels and their buttons stay where they are");
    choose(&context, COLOR_TABS_BY, json!("file-extension"));
    assert_eq!(tab_look(&mut window, "Customer.cs").fill, tab_color("teal"), "the colors are back at once");
}

/// Covers DOCWELL-013, DOCWELL-030 and DOCWELL-040: the rows of the tab list are painted in the colors of their tabs, or without any.
#[test]
fn render_when_the_tab_list_is_open_should_paint_its_rows_in_the_colors_of_the_tabs() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut window = open_three_kinds(&mut context).expect("the commands are new");
    run(&context, TAB_LIST, None);
    window.run_until_parked();
    let look = |shown: &mut VisualTestContext, name: &str| {
        let row = bounds_of(shown, format!("document-tab-list-row-{name}")).expect("every document has a row");
        let inset = px(Theme::dark().metrics.document_tab_list_inset.get());
        let stripe = painted_at(shown, point(row.left() + inset + px(2.0), row.center().y));
        (stripe, painted_at(shown, point(row.right() - inset - px(4.0), row.center().y)))
    };
    let pointed = bounds_of(&mut window, "document-tab-list-row-order.json".to_owned()).expect("every document has a row");

    // Act
    window.simulate_mouse_move(pointed.center(), None, Modifiers::none());
    window.run_until_parked();
    let (highlighted, other) = (look(&mut window, "order.json"), look(&mut window, "readme.md"));
    choose(&context, COLOR_TABS_BY, json!("none"));
    let (highlighted_without, other_without) = (look(&mut window, "order.json"), look(&mut window, "readme.md"));

    // Assert
    let list_fill = Some(to_color(Theme::dark().colors.document_tab_list_fill));
    assert_eq!(highlighted, (tab_color("volt"), Some(to_color(POINTED_FILL))), "the row under the pointer");
    assert_eq!(other, (tab_color("gray"), list_fill), "another row");
    assert_eq!(highlighted_without.1, Some(to_color(UNCOLORED_FILL)), "the row under the pointer, without a color");
    assert_ne!(highlighted_without.0, tab_color("volt"), "it has no stripe");
    assert_eq!(other_without, (list_fill, list_fill), "another row, without a color");
}

/// Covers DOCWELL-041 for documents whose tabs do not fit in the strip: they have a color too.
#[test]
fn state_when_tabs_are_hidden_should_name_their_colors_too() {
    // Arrange
    let mut context = TestAppContext::single();
    let (_solution, documents, _created) = shell(&context, |_| true).expect("the commands are new");
    for name in many_names(40) {
        run(&context, OPEN_FILE, Some(&file(&name)));
    }

    // Act
    let mut window = open_window(&mut context, &documents);

    // Assert
    let state = window_state(&mut window);
    let hidden: Vec<&Value> = state["documents"].as_array().map_or_else(Vec::new, |all| all.iter().filter(|document| document["isHidden"] == true).collect());
    assert!(!hidden.is_empty(), "some tabs are hidden");
    assert!(hidden.iter().all(|document| document["tabColor"] == "gray"), "{hidden:?}");
}

/// Returns the pins drawn in the pin button of the document called `name`, which only the active tab shows.
fn pins_of(window: &mut VisualTestContext, name: &str) -> Vec<&'static str> {
    let Some(button) = bounds_of(window, format!("document-tab-pin-{name}")) else { return Vec::new() };
    [PIN, PIN_LYING].into_iter().filter(|icon| window.debug_bounds(icon).is_some_and(|bounds| button.contains(&bounds.center()))).collect()
}

/// Returns whether the document called `name` is pinned, as agents read it.
fn is_pinned(window: &mut VisualTestContext, name: &str) -> Option<Value> {
    let state = window_state(window);
    let documents = state.get("documents")?.as_array()?;
    documents.iter().find(|document| document.get("title") == Some(&json!(name)))?.get("isPinned").cloned()
}

/// Covers DOCWELL-011 and DOCK-002: the pin lies while the document is not pinned and stands upright while it is, from the moment it is clicked or its command
/// runs, and agents read the same in the state.
#[test]
fn render_when_a_document_is_pinned_and_unpinned_should_show_it_with_the_pin() {
    for is_clicked in [false, true] {
        // Arrange
        let mut context = TestAppContext::single();
        let mut window = open_three_kinds(&mut context).expect("the commands are new");
        let name = "Customer.cs";
        let mut seen = vec![(pins_of(&mut window, name), is_pinned(&mut window, name))];

        for _ in 0..2 {
            // Act
            if is_clicked {
                let button = bounds_of(&mut window, format!("document-tab-pin-{name}")).expect("the active tab has a pin button");
                window.simulate_click(button.center(), Modifiers::none());
            } else {
                run(&context, PIN_TAB, Some(&file(name)));
            }
            window.run_until_parked();
            seen.push((pins_of(&mut window, name), is_pinned(&mut window, name)));
        }

        // Assert
        let (pinned, not_pinned) = ((vec![PIN], Some(json!(true))), (vec![PIN_LYING], Some(json!(false))));
        assert_eq!(seen, [not_pinned.clone(), pinned, not_pinned], "with the mouse: {is_clicked}");
    }
}

/// Covers DOCWELL-011: each document has its own pin, so going from a pinned one to one that is not shows the other pin, also in a window that opens later.
#[test]
fn render_when_another_document_becomes_active_should_show_the_pin_of_that_one() {
    // Arrange
    let mut context = TestAppContext::single();
    let (_solution, documents, _created) = shell(&context, |_| true).expect("the commands are new");
    for name in ["Customer.cs", "order.json"] {
        run(&context, OPEN_FILE, Some(&file(name)));
    }
    run(&context, PIN_TAB, Some(&file("Customer.cs")));
    let mut window = open_window(&mut context, &documents);

    for (name, expected) in [("Customer.cs", PIN), ("order.json", PIN_LYING), ("Customer.cs", PIN)] {
        // Act
        run(&context, ACTIVATE_DOCUMENT, Some(&file(name)));
        window.run_until_parked();

        // Assert
        assert_eq!(pins_of(&mut window, name), [expected], "{name}");
    }
}

/// Covers DOCWELL-011 and MAINWIN-042: a press on the pin takes its tooltip away, which names what the press has just done, also when it was still waiting. No
/// other one takes its place. Once the pointer has left and rests on the pin again, the tooltip names what a press does now.
#[test]
fn render_when_the_pin_was_pressed_should_not_show_its_old_tooltip() {
    for is_shown_before in [false, true] {
        // Arrange
        let mut context = TestAppContext::single();
        let (_solution, documents, _created) = shell(&context, |_| true).expect("the commands are new");
        run(&context, OPEN_FILE, Some(&file(SHORT)));
        let mut window = open_window(&mut context, &documents);
        let pin = bounds_of(&mut window, format!("document-tab-pin-{SHORT}")).expect("the active tab has a pin button").center();
        let away = pin + point(px(0.0), px(300.0));
        let to_pin = tooltip_after_resting_at(&mut window, pin).expect("the pin has a tooltip");
        if !is_shown_before {
            assert_eq!(tooltip_after_resting_at(&mut window, away), None, "no tooltip shows away from the tab");
            window.simulate_mouse_move(pin, None, Modifiers::none());
        }

        // Act
        window.simulate_click(pin, Modifiers::none());
        window.executor().advance_clock(Duration::from_secs(1));
        window.run_until_parked();

        // Assert
        let case = format!("shown before the press: {is_shown_before}, to pin: {to_pin:?}");
        assert_eq!(pins_of(&mut window, SHORT), [PIN], "{case}");
        assert_eq!(window.debug_bounds("tooltip"), None, "{case}: after the press");
        assert_eq!(tooltip_after_resting_at(&mut window, pin + point(px(1.0), px(0.0))), None, "{case}: the pointer moved on the pin");
        assert_eq!(tooltip_after_resting_at(&mut window, away), None, "{case}: the pointer left");
        let to_unpin = tooltip_after_resting_at(&mut window, pin).expect("the pin has a tooltip");
        assert!(to_unpin.size.width > to_pin.size.width, "{case}: the longer text to unpin, {to_unpin:?}");
    }
}

/// Returns whether the tab of the document called `name` shows its pin, and whether it shows its close cross.
fn shown_buttons(window: &mut VisualTestContext, name: &str) -> (bool, bool) {
    let mut is_shown = |button: &str| bounds_of(window, format!("document-tab-{button}-{name}-shown")).is_some();
    (is_shown("pin"), is_shown("close"))
}

/// Moves the pointer to `position`, with no button pressed, and lets the window draw.
fn point_at(window: &mut VisualTestContext, position: Point<Pixels>) {
    window.simulate_mouse_move(position, None, Modifiers::none());
    window.run_until_parked();
}

/// Covers DOCWELL-010 and DOCWELL-011: the active tab has no buttons while the user works in a tool window, unless the pointer is over it. Its width stays.
#[test]
fn render_when_a_tool_window_has_the_focus_should_show_no_buttons_on_the_active_tab() {
    // Arrange
    let mut focus_shell = FocusShell::new().expect("the shell can be set up");
    focus_shell.shell.open("first.txt");
    let active = focus_shell.shell.open("second.txt");
    let in_the_document = shown_buttons(&mut focus_shell.window, "second.txt");
    let place = tab_bounds(&mut focus_shell.window, "second.txt").expect("the active tab is drawn");

    // Act
    focus_shell.shell.show(EXPLORER);
    let in_the_tool_window = shown_buttons(&mut focus_shell.window, "second.txt");
    let place_then = tab_bounds(&mut focus_shell.window, "second.txt");
    point_at(&mut focus_shell.window, place.center());
    let under_the_pointer = shown_buttons(&mut focus_shell.window, "second.txt");
    point_at(&mut focus_shell.window, place.center() + point(px(0.0), px(200.0)));
    let pointer_elsewhere = shown_buttons(&mut focus_shell.window, "second.txt");
    focus_shell.shell.run(ACTIVATE_DOCUMENT.as_str(), &[("path", &active.to_string_lossy())]);
    let back_in_the_document = shown_buttons(&mut focus_shell.window, "second.txt");

    // Assert
    assert_eq!(in_the_document, (true, true), "the document has the focus");
    assert_eq!(in_the_tool_window, (false, false), "the tool window has the focus");
    assert_eq!(place_then, Some(place), "the tab keeps its place and its width");
    assert_eq!(under_the_pointer, (true, true), "the pointer is over the tab");
    assert_eq!(pointer_elsewhere, (false, false), "the pointer has left the tab");
    assert_eq!(back_in_the_document, (true, true), "the document has the focus again");
}

/// Covers DOCWELL-010: the close button that comes with the pointer works, also from a tool window.
#[test]
fn render_when_the_close_button_comes_with_the_pointer_should_close_the_document_with_it() {
    // Arrange
    let mut focus_shell = FocusShell::new().expect("the shell can be set up");
    let inactive = focus_shell.shell.open("first.txt");
    focus_shell.shell.open("second.txt");
    focus_shell.shell.show(EXPLORER);
    let cross = bounds_of(&mut focus_shell.window, "document-tab-close-second.txt".to_owned()).expect("the button has its place").center();

    // Act
    point_at(&mut focus_shell.window, cross);
    focus_shell.window.simulate_click(cross, Modifiers::none());
    focus_shell.window.run_until_parked();

    // Assert
    assert_eq!(focus_shell.shell.tabs().0, vec![inactive]);
}

/// Covers DOCWELL-011: an inactive tab that is pinned shows its upright pin, and no close cross with it.
#[test]
fn render_when_an_inactive_tab_is_pinned_should_show_its_upright_pin() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut window = open_three_kinds(&mut context).expect("the commands are new");
    let before = shown_buttons(&mut window, "order.json");

    // Act
    run(&context, PIN_TAB, Some(&file("order.json")));
    window.run_until_parked();

    // Assert
    assert_eq!(before, (false, false), "not pinned");
    assert_eq!((shown_buttons(&mut window, "order.json"), pins_of(&mut window, "order.json")), ((true, false), vec![PIN]), "pinned");
    assert_eq!(shown_buttons(&mut window, "Customer.cs"), (true, true), "the active tab");
}

/// Covers DOCWELL-011: a pinned tab keeps its pin while it is the active one and a tool window has the focus.
#[test]
fn render_when_a_tool_window_has_the_focus_should_keep_the_pin_of_a_pinned_active_tab() {
    // Arrange
    let mut focus_shell = FocusShell::new().expect("the shell can be set up");
    let pinned = focus_shell.shell.open("first.txt");
    focus_shell.shell.run(PIN_TAB.as_str(), &[("path", &pinned.to_string_lossy())]);

    // Act
    focus_shell.shell.show(EXPLORER);

    // Assert
    assert_eq!(shown_buttons(&mut focus_shell.window, "first.txt"), (true, false));
}
/// Covers DOCWELL-006 and THEMEDARK-038: an inactive tab under the pointer is lighter and shows its buttons, which work without making it the active tab.
#[test]
fn render_when_the_pointer_is_over_an_inactive_tab_should_light_it_up_with_its_buttons() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut window = open_three_kinds(&mut context).expect("the commands are new");
    let name = "order.json";
    let tab = tab_bounds(&mut window, name).expect("the tab is drawn");
    let pin = bounds_of(&mut window, format!("document-tab-pin-{name}")).expect("the button has its place");
    let at_rest = (shown_buttons(&mut window, name), tab_look(&mut window, name).fill);

    // Act
    point_at(&mut window, tab.center());
    let pointed = (shown_buttons(&mut window, name), tab_look(&mut window, name));
    let other = shown_buttons(&mut window, "readme.md");
    let place = tab_bounds(&mut window, name);
    window.simulate_click(pin.center(), Modifiers::none());
    window.run_until_parked();

    // Assert
    assert_eq!(at_rest, ((false, false), Some(to_color(Theme::dark().colors.document_tab_inactive))), "at rest");
    assert_eq!(pointed.0, (true, true), "under the pointer");
    assert_eq!((pointed.1.left, pointed.1.fill), (tab_color("volt"), Some(to_color(POINTED_FILL))), "the stripe stays, the fill is lighter");
    assert_eq!(other, (false, false), "the pointer is not over the other tab");
    assert_eq!(place, Some(tab), "nothing moves");
    assert_eq!(is_pinned(&mut window, name), Some(json!(true)), "its pin works");
    assert_eq!(window_state(&mut window)["active"], file("Customer.cs").to_string_lossy().as_ref(), "the active tab stays the active one");
}

/// Opens the tab list over the tabs of [`open_three_kinds`], of which `Customer.cs` is active, and moves the pointer onto the row of `order.json`.
///
/// # Errors
///
/// Returns why the shell's commands could not be registered.
fn open_list_and_point(context: &mut TestAppContext) -> Result<VisualTestContext, CommandError> {
    let mut window = open_three_kinds(context)?;
    run(context, TAB_LIST, None);
    window.run_until_parked();
    if let Some(row) = list_row(&mut window, "order.json") {
        point_at(&mut window, row.center());
    }
    Ok(window)
}

/// Returns where the row of the document called `name` is drawn in the open tab list.
fn list_row(window: &mut VisualTestContext, name: &str) -> Option<Bounds<Pixels>> {
    bounds_of(window, format!("document-tab-list-row-{name}"))
}

/// Returns the frame of the marked row of the tab list, or `None` when no row has one.
fn frame_of_the_mark(window: &mut VisualTestContext) -> Option<Bounds<Pixels>> {
    let (quads, scale_factor) = window.update(|drawn, _| (drawn.painted_quads(), drawn.scale_factor()));
    let frame = quads.iter().find(|quad| quad.border_color == to_color(MARK_FRAME))?.bounds;
    Some(frame.map(|side| px(side.0 / scale_factor)))
}

/// Returns the names of the documents whose rows show a close cross.
fn rows_with_a_cross(window: &mut VisualTestContext) -> Vec<&'static str> {
    let names = ["Customer.cs", "order.json", "readme.md"];
    names.into_iter().filter(|name| bounds_of(window, format!("document-tab-list-close-{name}")).is_some()).collect()
}

/// Covers DOCWELL-032 and THEMEDARK-064: the row under the pointer has a frame, a lighter fill and a close cross, and the active document's row keeps its look.
#[test]
fn render_when_the_pointer_is_on_a_row_of_the_tab_list_should_frame_it_and_keep_the_active_row() {
    // Arrange
    let mut context = TestAppContext::single();

    // Act
    let mut window = open_list_and_point(&mut context).expect("the commands are new");

    // Assert
    let row = list_row(&mut window, "order.json").expect("every document has a row");
    let active = list_row(&mut window, "Customer.cs").expect("every document has a row");
    let frame = frame_of_the_mark(&mut window).expect("the row under the pointer has a frame");
    let cross = bounds_of(&mut window, "document-tab-list-close-order.json".to_owned()).expect("the row under the pointer has a cross");
    let inset = px(Theme::dark().metrics.document_tab_list_inset.get());
    let stripe = px(Theme::dark().metrics.document_tab_stripe.get());
    assert_eq!((frame.top(), frame.bottom()), (row.top(), row.bottom()), "the frame is as tall as the row");
    assert_eq!((frame.left(), frame.right()), (row.left() + inset + stripe, row.right() - inset), "from the stripe to the inset before the border");
    assert_eq!(painted_at(&mut window, point(frame.left() + px(3.0), frame.center().y)), Some(to_color(POINTED_FILL)), "the fill inside the frame");
    assert_eq!(painted_at(&mut window, point(row.left() + inset + px(2.0), row.center().y)), tab_color("volt"), "the stripe stays");
    assert!(cross.center().x > row.center().x && cross.right() < frame.right(), "the cross is near the right end: {cross:?} in {frame:?}");
    assert_eq!(rows_with_a_cross(&mut window), ["order.json"]);
    assert_eq!(painted_at(&mut window, point(active.right() - inset - px(4.0), active.center().y)), tab_color("teal"), "the active document's row");
}

/// Covers DOCWELL-032: the mark is on the active document's row at first, where only the cross shows it, and the keys move it as the pointer does.
#[test]
fn render_when_the_keys_move_the_mark_of_the_tab_list_should_show_it_as_under_the_pointer() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut window = open_three_kinds(&mut context).expect("the commands are new");
    run(&context, TAB_LIST, None);
    window.run_until_parked();
    let at_first = (rows_with_a_cross(&mut window), frame_of_the_mark(&mut window));

    // Act
    window.simulate_keystrokes("down");
    window.run_until_parked();

    // Assert
    let row = list_row(&mut window, "order.json").expect("every document has a row");
    assert_eq!(at_first, (vec!["Customer.cs"], None));
    assert_eq!(rows_with_a_cross(&mut window), ["order.json"]);
    assert!(frame_of_the_mark(&mut window).is_some_and(|frame| row.contains(&frame.center())), "the frame is on the row below the active one");
}

/// Covers DOCWELL-032: the cross of a row closes its document and the list, and the click does not choose the document.
#[test]
fn render_when_the_cross_of_a_row_is_clicked_should_close_the_document_and_the_list() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut window = open_list_and_point(&mut context).expect("the commands are new");
    let cross = bounds_of(&mut window, "document-tab-list-close-order.json".to_owned()).expect("the row under the pointer has a cross");

    // Act
    window.simulate_click(cross.center(), Modifiers::none());
    window.run_until_parked();

    // Assert
    let state = window_state(&mut window);
    let titles: Vec<&Value> = state["documents"].as_array().map_or_else(Vec::new, |all| all.iter().map(|document| &document["title"]).collect());
    assert_eq!(titles, ["readme.md", "Customer.cs"]);
    assert_eq!(state["active"], file("Customer.cs").to_string_lossy().as_ref());
    assert_eq!(state["tabList"]["isOpen"], false);
}

/// Covers DOCWELL-032: the cross of a row asks before unsaved changes are lost, as the close button of the tab does, with the list out of the way.
#[test]
fn render_when_the_cross_of_a_changed_document_is_clicked_should_ask_and_keep_it_open() {
    // Arrange
    let mut focus_shell = FocusShell::new().expect("the shell can be set up");
    let changed = focus_shell.shell.open("first.txt");
    let active = focus_shell.shell.open("second.txt");
    focus_shell.shell.change(&changed);
    focus_shell.shell.run(TAB_LIST.as_str(), &[]);
    let row = list_row(&mut focus_shell.window, "first.txt").expect("every document has a row");
    point_at(&mut focus_shell.window, row.center());
    let cross = bounds_of(&mut focus_shell.window, "document-tab-list-close-first.txt".to_owned()).expect("the row under the pointer has a cross");

    // Act
    focus_shell.window.simulate_click(cross.center(), Modifiers::none());
    focus_shell.window.run_until_parked();

    // Assert
    assert_eq!(focus_shell.shell.tabs().0, vec![active, changed], "nothing is closed before the answer");
    assert!(!focus_shell.shell.state("shell.question")["id"].is_null(), "the question is open");
    assert_eq!(focus_shell.shell.state("shell.documents")["tabList"]["isOpen"], false);
}
