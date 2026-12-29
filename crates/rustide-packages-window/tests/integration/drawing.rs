//! Behavior tests for the drawn NuGet window, in the main window.

use gpui::{AppContext as _, Bounds, Modifiers, Pixels, VisualTestContext, px, size};
use rustide_commands::{CommandId, CommandOrigin, CommandOutcome};
use rustide_host_protocol::MessageToHost;
use rustide_user_interface::{CommandDispatcher, DockingService, MainWindow, Setting, SettingsRegistry, is_options_page_implemented};

use crate::{
    packages_shell::{PackagesShell, failure_of},
    shop_host::ShopHost,
};

/// Returns the shell with the NuGet window of Sample.App, drawn in the main window. The rows are a heading, Alpha, Sdk.Tools, a heading and Gamma.
fn drawn(answers: ShopHost) -> Result<(PackagesShell, VisualTestContext), String> {
    let mut shell = PackagesShell::with_window(answers)?;
    let docking = shell.context.update(|app| app.new(|_| DockingService::new(0.25)));
    let (solution, documents) = (shell.solution.clone(), shell.documents.clone());
    let (_, opened) = shell.context.add_window_view(move |window, context| MainWindow::new(solution, docking, documents, window, context));
    opened.simulate_resize(size(px(1_600.0), px(1_000.0)));
    let mut window = opened.clone();
    window.update(|activated, _| activated.activate_window());
    draw(&shell, &mut window);
    Ok((shell, window))
}

/// Lets everything that waits happen, and draws `window`.
fn draw(shell: &PackagesShell, window: &mut VisualTestContext) {
    for _ in 0..3 {
        shell.settle();
        window.update(|drawn, _| drawn.refresh());
        window.run_until_parked();
    }
}

/// Returns where the part `selector` is drawn.
fn part(window: &mut VisualTestContext, selector: &'static str) -> Option<Bounds<Pixels>> {
    window.debug_bounds(selector)
}

/// Clicks on the part `selector`.
fn click(shell: &PackagesShell, window: &mut VisualTestContext, selector: &'static str) {
    let position = part(window, selector).map_or_default(|bounds| bounds.center());
    window.simulate_click(position, Modifiers::none());
    draw(shell, window);
}

/// Covers NUGET-003, NUGET-005, NUGET-009, NUGET-010 and NUGET-012: the parts stand where they belong.
#[test]
fn render_when_a_window_opens_should_put_the_parts_in_their_places() {
    // Arrange
    let (_shell, mut window) = drawn(ShopHost::default()).expect("the window opens");

    // Act
    let parts = ["packages-page-browse", "packages-page-updates", "packages.search-button", "packages-row-1", "packages-row-2", "packages-license-note"];
    let [browse, updates, search, first, second, note] = parts.map(|selector| part(&mut window, selector).expect(selector));

    // Assert
    assert!(browse.right() < updates.left());
    assert!(browse.bottom() <= search.top() && search.bottom() < first.top());
    assert_eq!(first.bottom(), second.top());
    assert!(second.bottom() < note.top());
}

/// Covers NUGET-005 and NUGET-009: the list has the height of the window, however many rows it has, and the note stands at its bottom.
#[test]
fn render_when_the_rows_need_less_or_more_than_the_window_should_give_the_list_its_height() {
    for height in [1_000.0, 420.0] {
        // Arrange
        let (shell, mut window) = drawn(ShopHost::default()).expect("the window opens");

        // Act
        window.simulate_resize(size(px(1_600.0), px(height)));
        draw(&shell, &mut window);

        // Assert
        let [whole, list, note] = ["packages", "packages-list", "packages-license-note"].map(|selector| part(&mut window, selector).expect(selector));
        assert!((f32::from(list.bottom()) - f32::from(whole.bottom())).abs() < 1.0, "the list ends with the window of height {height}: {list:?} in {whole:?}");
        assert!((f32::from(note.bottom()) - f32::from(list.bottom())).abs() < 1.0, "the note ends with the list at height {height}: {note:?} in {list:?}");
    }
}

/// Covers NUGET-004 and NUGET-013: what is wrong with a package shows at its row and at the page name, and the updates are counted.
#[test]
fn render_when_a_package_is_deprecated_should_mark_the_row_and_the_page() {
    // Arrange
    let (_shell, mut window) = drawn(ShopHost::default()).expect("the window opens");

    // Act
    let marks = ["packages-installed-warning", "packages-update-count", "packages-row-4-warning", "packages-row-1-warning"];
    let is_drawn = marks.map(|selector| part(&mut window, selector).is_some());

    // Assert
    assert_eq!(is_drawn, [true, true, true, false]);
}

/// Covers NUGET-003 and NUGET-014.
#[test]
fn click_when_the_name_of_a_page_is_clicked_should_show_the_page() {
    // Arrange
    let (shell, mut window) = drawn(ShopHost::default()).expect("the window opens");

    // Act
    click(&shell, &mut window, "packages-page-updates");

    // Assert
    assert_eq!(shell.state("/page"), "updates");
    assert!(part(&mut window, "packages-strip").is_some());
    assert!(part(&mut window, "packages-row-0-check-box").is_some());
}

/// Covers NUGET-020, NUGET-021, NUGET-026 and NUGET-085: a click selects a package, and the keys go on from there.
#[test]
fn key_down_when_a_row_was_clicked_should_select_the_next_package() {
    // Arrange
    let (shell, mut window) = drawn(ShopHost::default()).expect("the window opens");
    click(&shell, &mut window, "packages-row-1");
    let clicked = shell.state("/selected/name");
    let parts = ["packages-details-heading", "packages-installed-version", "packages-uninstall", "packages-update", "packages-text"];
    let is_drawn = parts.map(|selector| part(&mut window, selector).is_some());

    // Act
    window.simulate_keystrokes("down");
    draw(&shell, &mut window);

    // Assert
    assert_eq!((clicked, is_drawn), ("Alpha".into(), [true; 5]));
    assert_eq!(shell.state("/selected/name"), "Sdk.Tools");
}

/// Covers NUGET-036 and NUGET-086: a package of the SDK says so, and has no buttons.
#[test]
fn render_when_the_sdk_brings_the_package_should_offer_no_change() {
    // Arrange
    let (shell, mut window) = drawn(ShopHost::default()).expect("the window opens");

    // Act
    click(&shell, &mut window, "packages-row-2");

    // Assert
    let parts = ["packages-obstacle", "packages-row-2-warning", "packages-uninstall", "packages-update", "packages-install", "packages-row-2-uninstall"];
    assert_eq!(parts.map(|selector| part(&mut window, selector).is_some()), [true, true, false, false, false, false]);
}

/// Covers NUGET-030 and AGENTS.md rule 30: a button is marked exactly as long as its command does nothing.
#[test]
fn render_when_a_command_is_not_implemented_should_mark_its_button() {
    // Arrange
    let (shell, mut window) = drawn(ShopHost::default()).expect("the window opens");
    click(&shell, &mut window, "packages-row-1");

    // Act
    let is_marked = part(&mut window, "packages-row-1-uninstall-not-implemented").is_some();

    // Assert
    let is_implemented = shell.context.read(|app| CommandDispatcher::is_implemented(app, CommandId::new("packages.uninstall")));
    assert_eq!(is_marked, !is_implemented);
    assert!(part(&mut window, "packages-cover").is_none(), "nothing is being changed");
}

/// Covers NUGET-025 and NUGET-034: the check box in the options switches the preview on and off.
#[test]
fn click_when_the_preview_is_wanted_should_change_its_setting() {
    // Arrange
    let (shell, mut window) = drawn(ShopHost::default()).expect("the window opens");
    let setting = Setting { name: "packages.show-preview", default: false, description: "" };
    let is_on = || shell.context.read(|app| SettingsRegistry::get(app, &setting));
    click(&shell, &mut window, "packages-row-1");
    click(&shell, &mut window, "packages-options");
    let before = is_on();

    // Act
    click(&shell, &mut window, "packages-preview");
    let clicked = is_on();
    click(&shell, &mut window, "packages-preview");

    // Assert
    assert_eq!([before, clicked, is_on()], [false, true, false]);
}

/// Covers NUGET-005 and AGENTS.md rule 30: the gear is marked exactly as long as its page of the options window does nothing.
#[test]
fn render_when_the_options_page_does_nothing_should_mark_the_gear() {
    // Arrange
    let (shell, mut window) = drawn(ShopHost::default()).expect("the window opens");

    // Act
    let is_marked = part(&mut window, "packages-options-page-not-implemented").is_some();

    // Assert
    let is_implemented = |page| shell.context.read(|app| is_options_page_implemented(app, page));
    assert_eq!(is_marked, !is_implemented("nuget-package-manager.package-sources"));
    assert!(!is_implemented("there-is-no-such-page"));
}

/// Covers NUGET-038 and NUGET-084: a source that does not answer is named, and the list stays usable.
#[test]
fn render_when_a_source_cannot_be_reached_should_say_so_above_the_list() {
    // Arrange
    let answers = ShopHost { unreachable_source: Some("Lake"), ..ShopHost::default() };

    // Act
    let (_shell, mut window) = drawn(answers).expect("the window opens");

    // Assert
    let trouble = part(&mut window, "packages-source-trouble-0").expect("the source is named");
    let row = part(&mut window, "packages-row-1").expect("the packages are there");
    assert!(trouble.bottom() <= row.top());
}

/// Covers NUGET-009 and NUGET-083.
#[test]
fn click_when_the_note_is_not_wanted_should_hide_it() {
    // Arrange
    let (shell, mut window) = drawn(ShopHost::default()).expect("the window opens");

    // Act
    click(&shell, &mut window, "packages-hide-note");

    // Assert
    assert!(part(&mut window, "packages-license-note").is_none());
}

/// Covers NUGET-006.
#[test]
fn move_splitter_when_a_share_is_given_should_divide_the_width() {
    // Arrange
    let (shell, mut window) = drawn(ShopHost::default()).expect("the window opens");
    let before = part(&mut window, "packages-list").expect("the list is drawn").size.width;

    // Act
    shell.run("packages.move-splitter", &[("share", "0.3")]);
    draw(&shell, &mut window);

    // Assert
    let after = part(&mut window, "packages-list").expect("the list is drawn").size.width;
    assert!(after < before, "{after:?} is not less than {before:?}");
}

/// Covers NUGET-010 and NUGET-089: the pictures of the rows in view are asked for because the window is drawn.
#[test]
fn render_when_rows_are_in_view_should_ask_for_their_pictures() {
    // Act
    let (shell, _window) = drawn(ShopHost::default()).expect("the window opens");

    // Assert
    let asked = |observed: &PackagesShell| {
        observed.asked(|message| if let MessageToHost::ReadPackageIconRequest(request) = message { Some(request.package.name.clone()) } else { None })
    };
    shell.wait_until(|observed| !asked(observed).is_empty());
    assert!(asked(&shell).contains(&"Alpha".to_owned()), "{:?}", asked(&shell));
}

/// Covers NUGET-005 and NUGET-071: the command goes to the search box, and what is typed there is searched for.
#[test]
fn focus_search_when_a_person_asks_should_give_the_box_the_keyboard() {
    // Arrange
    let (shell, mut window) = drawn(ShopHost::default()).expect("the window opens");

    // Act
    shell.run("packages.focus-search", &[]);
    draw(&shell, &mut window);
    window.simulate_input("alp");
    draw(&shell, &mut window);

    // Assert
    assert_eq!(shell.state("/search"), "alp");
}

/// Covers NUGET-027 and NUGET-080: nothing but a page of the web is opened, whatever a package says.
#[test]
fn open_link_when_the_address_is_none_of_the_web_should_refuse() {
    // Arrange
    let shell = PackagesShell::new(ShopHost::default()).expect("the shell starts");
    for address in ["", "file:///c:/windows/system32/calc.exe", "javascript:alert(1)", "docs/readme.md", "https://a.example/\u{202e} x"] {
        // Act
        let outcome = shell.run("packages.open-link", &[("address", address)]);

        // Assert
        assert!(!failure_of(outcome).is_empty(), "{address}");
    }
}

/// Covers NUGET-071: a page is opened in a program, so an agent needs the permission for that.
#[test]
fn open_link_when_an_agent_has_no_permission_should_refuse() {
    // Arrange
    let shell = PackagesShell::new(ShopHost::default()).expect("the shell starts");
    shell.allow_agents(&[]);

    // Act
    let outcome = shell.run_for(CommandOrigin::Agent(None), "packages.open-link", &[("address", "https://a.example/")]);

    // Assert
    assert!(!matches!(outcome, CommandOutcome::Completed), "{outcome:?}");
}

/// Covers NUGET-093, NUGET-095 and NUGET-096: the window of the solution has a fourth page and the table, whose rows check their project. The rows of the list
/// have no buttons.
#[test]
fn render_when_the_window_of_the_solution_is_open_should_draw_the_table_of_projects() {
    // Arrange
    let (shell, mut window) = drawn(ShopHost::default()).expect("the window opens");
    let is_drawn_for_a_project = ["packages-page-consolidate", "packages-projects"].map(|selector| part(&mut window, selector).is_some());
    shell.run("packages.manage-solution", &[]);
    shell.settle();
    shell.run("packages.select-package", &[("package", "Alpha")]);
    draw(&shell, &mut window);

    // Act
    click(&shell, &mut window, "packages-project-1");
    let after_a_row = shell.state("/checkedProjectCount");
    click(&shell, &mut window, "packages-all-projects");
    let after_the_heading = shell.state("/checkedProjectCount");

    // Assert
    assert_eq!(is_drawn_for_a_project, [false, false]);
    assert_eq!(after_a_row, 1);
    assert!(after_the_heading.as_u64() > Some(1), "{after_the_heading}");
    let parts = ["packages-projects", "packages-project-0", "packages-installed-version", "packages-uninstall", "packages-page-consolidate"];
    let [table, first, installed, uninstall, page] = parts.map(|selector| part(&mut window, selector).expect(selector));
    assert!(page.bottom() < table.top() && first.top() > table.top() && first.bottom() < table.bottom());
    assert!(table.bottom() < installed.top() && installed.right() < uninstall.left());
    assert!(part(&mut window, "packages-row-1-uninstall").is_none());
}
