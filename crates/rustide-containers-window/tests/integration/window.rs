//! Tests of the Containers window as it is drawn, and as the mouse and the keys use it (CONTAINERS-003, CONTAINERS-004, CONTAINERS-024, CONTAINERS-053).

use rustide_containers_window::fixtures::{image_id, image_line};
use serde_json::{Map, Value, json};

use crate::containers_shell::{ContainersShell, DETAILS_STATE, WINDOW_STATE, bounds_of, click, double_click, press, right_click, rows_of};

/// The row of the group `shop`, the first of the sample containers' list.
const GROUP_ROW: &str = "containers-list-row-0";

/// The chevron of that group.
const GROUP_CHEVRON: &str = "containers-list-row-0-chevron";

/// The row of the container `shop-database`, the first in its group.
const DATABASE_ROW: &str = "containers-list-row-1";

/// The row of the container `web-shop`, the second in its group.
const WEB_SHOP_ROW: &str = "containers-list-row-2";

/// Covers CONTAINERS-003: the list at the left with its tabs, its toolbar and its rows from top to bottom, and the details in what is left.
#[test]
fn window_when_shown_should_draw_the_list_at_the_left_and_the_details_at_its_right() {
    // Arrange
    let mut shell = ContainersShell::with_samples().expect("the shell can be set up");

    // Act
    let mut window = shell.open_window();

    // Assert
    let list = bounds_of(&mut window, "containers-list-pane").expect("the list pane is drawn");
    let details = bounds_of(&mut window, "containers-details-pane").expect("the details pane is drawn");
    let tab = bounds_of(&mut window, "containers.show-containers-tab").expect("the tab of the containers is drawn");
    let other_tab = bounds_of(&mut window, "containers.show-images-tab").expect("the tab of the images is drawn");
    let button = bounds_of(&mut window, "containers.refresh-button").expect("the Refresh button is drawn");
    let row = bounds_of(&mut window, GROUP_ROW).expect("the first row is drawn");
    let detail_tab = bounds_of(&mut window, "containers.show-environment-tab").expect("the first detail tab is drawn");
    assert!(list.right() <= details.left(), "the list is left of the details");
    assert!(details.size.width > list.size.width, "the details take what is left");
    assert!(tab.right() <= other_tab.left() && tab.bottom() <= button.top() && button.bottom() <= row.top(), "tabs, toolbar and rows from top to bottom");
    assert!(row.left() >= list.left() && row.right() <= list.right(), "the rows are inside the list pane");
    assert!(detail_tab.left() >= details.left(), "the detail tabs are in the details pane");
}

/// Covers CONTAINERS-004 and CONTAINERS-005: a click selects a tab, and each list has its own detail tabs.
#[test]
fn click_when_on_a_tab_should_select_it_by_its_command() {
    // Arrange
    let mut shell = ContainersShell::with_samples().expect("the shell can be set up");
    let mut window = shell.open_window();
    let before = bounds_of(&mut window, "containers.show-layers-tab");

    // Act
    let was_clicked = click(&mut window, "containers.show-images-tab");
    assert!(shell.wait_for(WINDOW_STATE), "the images are read in time");

    // Assert
    assert!(was_clicked, "the tab of the images is drawn");
    assert_eq!(shell.state(WINDOW_STATE)["listTab"], json!("images"));
    assert_eq!(before, None, "the Layers tab is not there for containers");
    assert!(bounds_of(&mut window, "containers.show-layers-tab").is_some(), "the Layers tab is there for images");
    assert_eq!(bounds_of(&mut window, "containers.show-environment-tab"), None, "the Environment tab is not there for images");
    assert!(bounds_of(&mut window, "containers.pull-image-button").is_some(), "the toolbar is that of the images");
}

/// Covers CONTAINERS-013 and CONTAINERS-046: a click on a row selects it, and its details show as a table with headings.
#[test]
fn click_when_on_the_row_of_a_container_should_select_it_and_show_its_details() {
    // Arrange
    let mut shell = ContainersShell::with_samples().expect("the shell can be set up");
    let mut window = shell.open_window();
    let message_before = bounds_of(&mut window, "containers-details-message").is_some();

    // Act
    let was_clicked = click(&mut window, WEB_SHOP_ROW);
    assert!(shell.wait_for(DETAILS_STATE), "the details are read in time");

    // Assert
    assert!(was_clicked, "the row is drawn");
    assert_eq!(shell.state(WINDOW_STATE)["selected"]["name"], json!("web-shop"));
    assert!(message_before, "a sentence stands in place of the details while nothing is selected");
    assert_eq!(bounds_of(&mut window, "containers-details-message"), None, "the sentence is gone");
    let heading = bounds_of(&mut window, "containers-details-heading-name").expect("the heading of the names is drawn");
    let cell = bounds_of(&mut window, "containers-details-row-0-name").expect("the first variable is drawn");
    assert!(heading.bottom() <= cell.top(), "the headings are above the rows");
}

/// Covers CONTAINERS-044 and CONTAINERS-081: Details and Logs show lines of text, and Logs has its toolbar.
#[test]
fn click_when_on_the_logs_tab_should_show_the_lines_of_the_log_below_its_toolbar() {
    // Arrange
    let mut shell = ContainersShell::with_samples().expect("the shell can be set up");
    let mut window = shell.open_window();
    click(&mut window, WEB_SHOP_ROW);
    assert!(shell.wait_for(DETAILS_STATE), "the details are read in time");
    let toolbar_before = bounds_of(&mut window, "containers.clear-logs-button");

    // Act
    let was_clicked = click(&mut window, "containers.show-logs-tab");
    assert!(shell.wait_for(DETAILS_STATE), "the log is read in time");

    // Assert
    assert!(was_clicked, "the Logs tab is drawn");
    assert_eq!(shell.state(DETAILS_STATE)["detailTab"], json!("logs"));
    assert_eq!(toolbar_before, None, "the other tabs have no toolbar");
    let button = bounds_of(&mut window, "containers.clear-logs-button").expect("the Clear button is drawn");
    let line = bounds_of(&mut window, "containers-details-row-0-text").expect("the first line of the log is drawn");
    assert!(button.bottom() <= line.top(), "the toolbar is above the lines");
    assert_eq!(bounds_of(&mut window, "containers-details-heading-name"), None, "lines of text have no headings");
}

/// Covers CONTAINERS-024: a click on the row of a group selects the group, and its chevron or a double click closes and opens it.
#[test]
fn click_when_on_a_group_should_select_it_and_its_chevron_should_close_it() {
    // Arrange
    let mut shell = ContainersShell::with_samples().expect("the shell can be set up");
    let mut window = shell.open_window();
    let row_count = |current: &ContainersShell| rows_of(&current.state(WINDOW_STATE)).len();
    let open = row_count(&shell);

    // Act
    let was_clicked = click(&mut window, GROUP_ROW);
    let selected = shell.state(WINDOW_STATE)["selected"].clone();
    let chevron_was_clicked = click(&mut window, GROUP_CHEVRON);
    let closed = row_count(&shell);
    let was_double_clicked = double_click(&mut window, GROUP_ROW);
    let opened_again = row_count(&shell);

    // Assert
    assert!(was_clicked && chevron_was_clicked && was_double_clicked, "the row and its chevron are drawn");
    assert_eq!(selected, json!({ "kind": "group", "name": "shop" }));
    assert_eq!((open, closed, opened_again), (5, 3, 5));
}

/// Covers CONTAINERS-024: the arrow keys move through the rows, and Left and Right close and open a group.
#[test]
fn keys_when_the_list_has_the_keyboard_should_move_the_selection_and_close_and_open_groups() {
    // Arrange
    let mut shell = ContainersShell::with_samples().expect("the shell can be set up");
    let mut window = shell.open_window();
    click(&mut window, GROUP_ROW);
    let selected = |current: &ContainersShell| {
        let state = current.state(WINDOW_STATE);
        state["selected"]["name"].as_str().map(str::to_owned)
    };
    let row_count = |current: &ContainersShell| rows_of(&current.state(WINDOW_STATE)).len();

    // Act
    press(&mut window, "down");
    let after_down = selected(&shell);
    press(&mut window, "up");
    let after_up = selected(&shell);
    press(&mut window, "left");
    let after_left = row_count(&shell);
    press(&mut window, "right");
    let after_right = row_count(&shell);

    // Assert
    assert_eq!((after_down.as_deref(), after_up.as_deref()), (Some("shop-database"), Some("shop")));
    assert_eq!((after_left, after_right), (3, 5));
}

/// Covers CONTAINERS-053: a right click selects the row and opens the menu of a container, and a group has none.
#[test]
fn right_click_when_on_the_row_of_a_container_should_select_it_and_open_its_menu() {
    // Arrange
    let mut shell = ContainersShell::with_samples().expect("the shell can be set up");
    let mut window = shell.open_window();

    // Act
    let group_was_clicked = right_click(&mut window, GROUP_ROW);
    let menu_of_group = bounds_of(&mut window, "menu-0");
    let was_clicked = right_click(&mut window, DATABASE_ROW);
    let menu = bounds_of(&mut window, "menu-0");
    let state = shell.state(WINDOW_STATE);
    press(&mut window, "escape");
    let menu_after_escape = bounds_of(&mut window, "menu-0");

    // Assert
    assert!(group_was_clicked && was_clicked, "the rows are drawn");
    assert_eq!(menu_of_group, None, "a group has no menu");
    assert!(menu.is_some(), "the menu of the container is open");
    assert_eq!(state["selected"]["name"], json!("shop-database"));
    let commands: Vec<&str> = state["contextMenu"].as_array().into_iter().flatten().filter_map(|row| row["command"].as_str()).collect();
    assert_eq!(commands, ["containers.start", "containers.stop", "containers.open-terminal", "containers.attach-to-process", "containers.remove"]);
    assert_eq!(menu_after_escape, None, "Escape closes the menu");
}

/// Covers CONTAINERS-053: the menu of an image, and a row of it runs its command on the image under the pointer.
#[test]
fn right_click_when_on_the_row_of_an_image_should_open_the_menu_of_images() {
    // Arrange
    let mut shell = ContainersShell::with_samples().expect("the shell can be set up");
    let mut window = shell.open_window();
    click(&mut window, "containers.show-images-tab");
    assert!(shell.wait_for(WINDOW_STATE), "the images are read in time");

    // Act: the first image of the first group, and the first row of its menu, Copy Full Tag.
    let was_clicked = right_click(&mut window, "containers-list-row-1");
    let state = shell.state(WINDOW_STATE);
    let row_was_clicked = click(&mut window, "menu-0-row-0");

    // Assert
    assert!(was_clicked && row_was_clicked, "the row and the menu are drawn");
    let commands: Vec<&str> = state["contextMenu"].as_array().into_iter().flatten().filter_map(|row| row["command"].as_str()).collect();
    assert_eq!(commands, ["containers.copy-full-tag", "containers.remove-image"]);
    let copied = shell.context.read_from_clipboard().and_then(|item| item.text());
    assert_eq!(copied.as_deref(), Some("sample/web-shop:1.0"));
    assert_eq!(bounds_of(&mut window, "menu-0"), None, "the menu closes when a row is chosen");
}

/// Covers CONTAINERS-016: what the window says in place of the list, with what the client wrote below it.
#[test]
fn window_when_the_list_could_not_be_read_should_draw_the_message_in_place_of_the_rows() {
    // Arrange
    let mut shell = ContainersShell::new().expect("the shell can be set up");
    shell.fail("container ls", "the sample engine is not running");

    // Act
    let mut window = shell.open_window();

    // Assert
    let message = bounds_of(&mut window, "containers-list-message").expect("the message is drawn");
    let list = bounds_of(&mut window, "containers-list-pane").expect("the list pane is drawn");
    assert!(message.left() >= list.left() && message.right() <= list.right(), "the message stays inside the list pane");
    assert_eq!(bounds_of(&mut window, GROUP_ROW), None, "no row is drawn");
    assert_eq!(shell.state(WINDOW_STATE)["clientError"], json!("the sample engine is not running"));
    assert_ne!(shell.state(WINDOW_STATE)["message"], Value::Null);
}

/// Covers CONTAINERS-050: a click on a button of the toolbar runs its command.
#[test]
fn click_when_on_the_refresh_button_should_read_the_list_again() {
    // Arrange
    let mut shell = ContainersShell::with_samples().expect("the shell can be set up");
    let mut window = shell.open_window();
    let before = shell.calls_of("container ls").len();

    // Act
    let was_clicked = click(&mut window, "containers.refresh-button");
    assert!(shell.wait_until(|waiting| waiting.calls_of("container ls").len() > before), "the client runs again in time");

    // Assert
    assert!(was_clicked, "the Refresh button is drawn");
    assert!(shell.wait_for(WINDOW_STATE), "the list is read in time");
}

/// Covers CONTAINERS-103: the window on the screen is drawn from what the client printed and not from the state, so it shows the user the lines of a log
/// of which every state gives none while Read Container Contents is off.
#[test]
fn click_when_on_the_logs_tab_should_draw_the_lines_that_the_state_withholds() {
    // Arrange
    let mut shell = ContainersShell::with_samples().expect("the shell can be set up");
    let mut window = shell.open_window();
    click(&mut window, WEB_SHOP_ROW);
    assert!(shell.wait_for(DETAILS_STATE), "the details are read in time");

    // Act
    let was_clicked = click(&mut window, "containers.show-logs-tab");
    assert!(shell.wait_for(DETAILS_STATE), "the log is read in time");

    // Assert
    let state = shell.state_as_user(DETAILS_STATE);
    assert!(was_clicked, "the Logs tab is drawn");
    assert_eq!((state["status"].clone(), state["rows"].clone()), (json!("read"), json!([])), "the state gives no line of the log: {state}");
    assert!(state["withheld"].is_string(), "the state says that the lines are withheld: {state}");
    assert!(bounds_of(&mut window, "containers-details-row-0-text").is_some(), "the first line of the log is drawn for the user");
}

/// Covers CONTAINERS-104 and CONTAINERS-034: a click selects the row that was clicked, also when another row has the same identifier and looks the same.
#[test]
fn click_when_two_images_without_a_name_share_an_identifier_should_select_the_one_that_was_clicked() {
    // Arrange
    let mut shell = ContainersShell::with_samples().expect("the shell can be set up");
    let lines = [image_line(&image_id('1'), "sample/web-shop", "<none>"), image_line(&image_id('1'), "sample/api", "<none>")];
    shell.answer("image ls", lines.concat());
    let mut window = shell.open_window();
    click(&mut window, "containers.show-images-tab");
    assert!(shell.wait_for(WINDOW_STATE), "the images are read in time");
    let selected_rows =
        |current: &ContainersShell| -> Vec<bool> { rows_of(&current.state(WINDOW_STATE)).iter().map(|row| row["isSelected"] == true).collect() };

    // Act
    let was_second_clicked = click(&mut window, "containers-list-row-2");
    let with_second = selected_rows(&shell);
    let was_first_clicked = click(&mut window, "containers-list-row-1");
    let with_first = selected_rows(&shell);

    // Assert
    assert!(was_first_clicked && was_second_clicked, "both rows are drawn");
    assert_eq!((with_second, with_first), (vec![false, false, true], vec![false, true, false]));
}

/// Covers CONTAINERS-114: below a table of a detail tab that was cut the window says so, and below one that was not it says nothing.
#[test]
fn details_when_a_table_was_cut_should_say_so_below_it() {
    // Arrange
    let mut shell = ContainersShell::with_samples().expect("the shell can be set up");
    let labels: Map<String, Value> = (0..10_001).map(|index| (format!("label-{index:05}"), json!("sample"))).collect();
    let described = json!([{ "Id": "a", "Config": { "Env": ["SHOP_NAME=Sample Shop"], "Labels": labels } }]);
    shell.answer("container inspect", described.to_string());
    let mut window = shell.open_window();
    click(&mut window, WEB_SHOP_ROW);
    assert!(shell.wait_for(DETAILS_STATE), "the details are read in time");
    let notice_of_the_whole_table = (shell.state(DETAILS_STATE)["notice"].clone(), bounds_of(&mut window, "containers-details-notice"));

    // Act
    click(&mut window, "containers.show-labels-tab");

    // Assert
    assert_eq!(notice_of_the_whole_table, (Value::Null, None));
    assert_eq!(shell.state(DETAILS_STATE)["notice"], json!("Rustide shows only the first 10,000 rows."));
    let notice = bounds_of(&mut window, "containers-details-notice").expect("the sentence is drawn");
    let row = bounds_of(&mut window, "containers-details-row-0-name").expect("the first row is drawn");
    assert!(notice.top() >= row.bottom(), "the sentence stands below the rows");
}

/// Covers CONTAINERS-053 and CTXMENU-010: Shift+F10 and the menu key open the menu of the selected container, and none for a group.
#[test]
fn context_menu_when_opened_with_the_keyboard_should_be_that_of_the_selected_container() {
    for key in ["shift-f10", "menu"] {
        // Arrange
        let mut shell = ContainersShell::with_samples().expect("the shell can be set up");
        let mut window = shell.open_window();

        // Act
        let group_was_clicked = click(&mut window, GROUP_ROW);
        press(&mut window, key);
        let menu_of_group = bounds_of(&mut window, "menu-0");
        let was_clicked = click(&mut window, DATABASE_ROW);
        press(&mut window, key);

        // Assert
        assert!(group_was_clicked && was_clicked, "the rows are drawn");
        assert_eq!(menu_of_group, None, "a group has no menu, case: {key}");
        assert!(bounds_of(&mut window, "menu-0").is_some(), "the menu of the container is open, case: {key}");
        assert_eq!(shell.state(WINDOW_STATE)["selected"]["name"], json!("shop-database"), "case: {key}");
    }
}
