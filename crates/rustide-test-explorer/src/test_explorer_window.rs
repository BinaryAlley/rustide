//! The [`TestExplorerWindow`] type and the registration of the Test Explorer (specs/test/test-explorer.md).

use std::{
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
};

use gpui::{
    App, AppContext as _, ClipboardItem, Context, Div, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement as _, Pixels, Point, Render, SharedString, Stateful, StatefulInteractiveElement as _,
    Styled as _, Subscription, Window, div, px, relative,
};
use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, ColumnList, ColumnListEvent, CommandDispatcher, CommandHandler, DefaultPlace, DockingService, FileAccess, GroupPlace, ListRows as _,
    MenuPopup, MenuPopupEvent, NavigationService, RegistrationError, RememberedWindow, RowExpansion, ScrollArea, SelectionChange, SettingsRegistry,
    SolutionService, SplitAxis, StateRegistry, ToolWindowEntry, ToolWindowId, ToolWindowNavigation, ToolbarItem, ToolbarOverflow, ViewSplit, ViewSplitBorder,
    ViewSplitLayout, ViewSplitStyle, copy_to_clipboard, follow_column_setting, icon, menu_rows_state, moving_line, open_main_at_place, overflowing_toolbar,
    pointer_capture, register_column_commands, register_remembered_window, register_tool_window, severity_icon, share_argument, share_number, to_color,
    to_pixels, tool_window, tool_window_toolbar, toolbar_state,
};
use rustide_workspace::{Severity, SourcePosition};
use serde_json::{Value, json};

use crate::{
    TestExplorerOptions, TestExplorerService,
    detail_line::DetailLine,
    details_selection::{DetailsSelection, ShownTexts},
    folded_groups::FoldedGroups,
    open_menu::OpenMenu,
    stack_trace::{ShownStackTrace, is_solution_file},
    test_box::TestBoxService,
    test_columns::{ARRANGED_COLUMNS, COLUMNS_SETTING, test_content},
    test_commands::{
        CLOSE_MENU, CLOSE_TOOLBAR_OVERFLOW, COLLAPSE, COPY_DETAILS, EXPAND, FILTER_BY_STATE, GO_TO_STACK_ENTRY, GO_TO_TEST, MOVE_DETAILS_BORDER,
        OPEN_CONTEXT_MENU, OPEN_OPTIONS_MENU, OPEN_PLAYLIST_MENU, OPEN_RUN_MENU, SELECT, SELECT_ALL_DETAILS, SHOW_OUTPUT, SORT, TEST_EXPLORER_KEY_CONTEXT,
        TOOLBAR_OVERFLOW, options_handler, register_implemented, register_test_menu, show_command,
    },
    test_counter::TestCounter,
    test_details::TestDetails,
    test_explorer_service::solution_folder,
    test_rows::{TestRow, TestRows},
    test_run_service::{RunProgress, TestRunService},
    test_toolbar::{MenuButtons, details_items, run_items, view_items},
};

/// The Test Explorer's tool window identifier.
pub const TEST_EXPLORER_WINDOW: ToolWindowId = ToolWindowId::new("test-explorer");

/// Where the Test Explorer's tab stands below the documents: after the windows that are there already (TESTEXP-001).
const PLACE: DefaultPlace = DefaultPlace::BelowDocuments(GroupPlace::new(500));

/// How the list and the details of the selected row divide the window: side by side, or one below the other while the window is narrow (TESTEXP-001,
/// TESTEXP-006).
const DETAILS_SPLIT: ViewSplitStyle = ViewSplitStyle {
    selector: "test-explorer-details-border",
    command: MOVE_DETAILS_BORDER,
    layout: ViewSplitLayout::SideBySideFrom(|metrics| metrics.test_explorer_narrow_width),
    border: |theme| ViewSplitBorder { thickness: theme.metrics.test_explorer_details_border, color: theme.colors.pane_border, upper_line: None },
};

/// The state of the window.
const WINDOW_STATE: &str = "test-explorer.window";

/// The window's own commands for the rows of the Edit menu that act on the text of the details (TESTEXP-050).
const EDIT_COMMANDS: &[(CommandId, CommandId)] = &[(CommandId::new("edit.copy"), COPY_DETAILS), (CommandId::new("edit.select-all"), SELECT_ALL_DETAILS)];

/// What stands in place of the rows while the open solution has no tests (TESTEXP-013).
const NO_TESTS: &str = "No tests were found: add a test project to the solution, or build the solution.";

/// What Go To Stack Trace Entry says when its argument `entry` is missing or is no number.
const NO_ENTRY: &str = "The command needs entry: the place of a line among the lines of the stack trace, the first being 0, in digits.";

/// Adds the Test Explorer to `app`: its commands, the rows of the Test menu, the tool window in `docking`, which View > Test Explorer shows, and the
/// states `test-explorer.window`, `test-explorer.tests` and `test-explorer.run`. The tests of the solution that is open in `solution` are found and run as
/// `options` say, and what that writes goes to the output "Tests", which is there from the moment when tests are first looked for or run. One of the
/// commands is Run Tests of the text editor's context menu, `editor.run-tests`, which the editor lists as not implemented until this is called
/// (TESTEXP-031). The setting `test-explorer.columns` keeps how the user arranged the columns of the list (TESTEXP-049).
///
/// # Errors
///
/// Returns a [`RegistrationError`] when something with the same name is registered already, so also when this is called twice.
pub fn register_test_explorer(
    app: &mut App,
    solution: &Entity<SolutionService>,
    docking: &Entity<DockingService>,
    options: TestExplorerOptions,
) -> Result<(), RegistrationError> {
    register_test_menu(app)?;
    SettingsRegistry::register(app, &COLUMNS_SETTING).map_err(|name| RegistrationError::DuplicateSetting { name })?;
    register_column_commands(app, ARRANGED_COLUMNS, |_| {})?;
    let service = TestExplorerService::global(app);
    let run = TestRunService::register(app, solution, &service, options)?;
    let show_output = TestRunService::show_output_handler(&run);
    let hinted = TestBoxService::register(app, &service, &run)?;
    let window = app.new(|context| TestExplorerWindow::new((service.clone(), run), solution, docking, context));
    let mut handlers = TestExplorerService::handlers(&service, solution);
    handlers.extend(TestExplorerWindow::handlers(&window));
    handlers.extend([options_handler(), show_output]);
    handlers.extend(TestBoxService::handlers(&hinted, solution));
    register_implemented(app, &handlers)?;
    TestBoxService::enable_commands(&hinted, app);
    TestExplorerService::register_state(app, &service, solution)?;
    let shown = window.clone();
    StateRegistry::register(
        app,
        WINDOW_STATE,
        "The Test Explorer's window: its toolbar with each control's command, tooltip, whether it is enabled and whether it is implemented; toolbarOverflow, the commands of the controls that do not fit into it and whether the bar with those is open; the status line with the numbers of warnings and errors at its right end, which test.show-output shows the output of, and its progress line (moving, growing or null); the counters, each with its name (all, passed, failed, skipped or notRun), its number, its tooltip and whether a click on it is implemented; the columns in the order shown, each with whether a click on its heading is implemented, and their widths in pixels (columnWidths, null for the one that takes the rest); the rows on the screen with the text of each column; the text in place of rows; how many rows are selected; the details of the one selected row, where a text is given as far as it is kept and a field beside it says whether it was cut, and stackTraceLines lists the lines of a test's stack trace that are shown, each with its text, the file and the line it names and whether it is a link, which test.go-to-stack-entry opens by its place in that list, and selectedText is what is selected of the text of the details, or null, which test.copy-details copies; detailsPlace, which says whether the details stand right of the list or below it; listShare, the part of their room that the list has, which test.move-details-border changes; and the open menu with its rows. The state test-explorer.tests holds all rows.",
        Rc::new(move |reader_app| shown.read(reader_app).state(reader_app)),
    )
    .map_err(|id| RegistrationError::DuplicateState { id })?;
    let entry = ToolWindowEntry::new("Test Explorer", &window, app);
    let registered = tool_window(entry, PLACE).with_navigation(navigation(&window)).with_edit_commands(EDIT_COMMANDS).closed_at_first();
    register_tool_window(app, docking, TEST_EXPLORER_WINDOW, registered, show_command())?;
    register_remembered_window(app, &service, remembered(&service))
}

/// Returns how the groups that are folded in the list of `service` come back with a solution (SOLSTATE-043).
fn remembered(service: &Entity<TestExplorerService>) -> RememberedWindow<FoldedGroups> {
    let (shown, returning) = (service.clone(), service.clone());
    RememberedWindow {
        name: "test-explorer",
        setting: None,
        place: Rc::new(move |app| shown.read(app).rows().folded().clone()),
        put_back: Rc::new(move |folded, app| returning.update(app, |this, _| this.put_back(folded))),
    }
}

/// Returns how `window` takes part in the navigation history: with the row selected last, by its key (TESTEXP-027).
fn navigation(window: &Entity<TestExplorerWindow>) -> ToolWindowNavigation {
    let (selected, selecting) = (window.clone(), window.clone());
    ToolWindowNavigation {
        selected_item: Rc::new(move |reader_app| selected.read(reader_app).current_row(reader_app).map(|(_, row)| row.key.to_string())),
        select_item: Rc::new(move |item, select_app| {
            let key = item.parse::<u64>().map_err(|_| format!("{item} is not the key of a row"))?;
            run_on_row(SELECT, key, &[("selection", SelectionChange::Only.name())], select_app);
            let list = selecting.read(select_app).list.clone();
            list.update(select_app, |shown, context| shown.scroll_to(key, context));
            Ok(())
        }),
    }
}

/// The window of the Test Explorer: the toolbar with the counters, the status line, the list and the details of the selected row. The tests, what is
/// selected and what is folded belong to the [`TestExplorerService`].
struct TestExplorerWindow {
    /// The tests.
    service: Entity<TestExplorerService>,
    /// What finds and runs the tests.
    run: Entity<TestRunService>,
    /// The open solution.
    solution: Entity<SolutionService>,
    /// The tool windows, which know whether this one can be seen.
    docking: Entity<DockingService>,
    /// The list control.
    list: Entity<ColumnList<TestRows>>,
    /// How the window is divided between the list and the details.
    split: ViewSplit,
    /// The menu that is open, as the commands left it. It is open also while the window is not drawn.
    open_menu: Option<OpenMenu>,
    /// The open menu as it is drawn, with the subscription to its events. It follows `open_menu` when the window is drawn.
    popup: Option<(OpenMenu, Entity<MenuPopup>, Subscription)>,
    /// Where a right click asked for the context menu.
    context_menu_position: Option<Point<Pixels>>,
    /// Whether one more frame was asked for because the button of the open menu had not been drawn yet.
    has_asked_for_frame: bool,
    /// What does not fit into the toolbar, and the bar with it (SETOOL-022).
    toolbar_overflow: Entity<ToolbarOverflow>,
    /// Where the buttons that menus hang from were drawn.
    buttons: MenuButtons,
    /// The lines of the stack trace that the details show, which are the same in the window, in its state and for the command that opens one.
    stack_trace: Arc<ShownStackTrace>,
    /// Whether a background thread is asking the solution which of the lines are links. One does at a time.
    is_finding_links: bool,
    /// What is selected of the text of the details.
    details_selection: DetailsSelection,
    /// The focus handle of the whole window.
    focus_handle: FocusHandle,
    /// The subscriptions to the tests, the solution and the list control.
    _subscriptions: Vec<Subscription>,
}

impl TestExplorerWindow {
    /// Creates the window that shows the tests of `service` and how far `run` is with finding and running them.
    fn new(
        (service, run): (Entity<TestExplorerService>, Entity<TestRunService>),
        solution: &Entity<SolutionService>,
        docking: &Entity<DockingService>,
        context: &mut Context<'_, Self>,
    ) -> Self {
        let focus_handle = context.focus_handle();
        let metrics = ActiveTheme::of(context).metrics;
        let columns = test_content(&metrics);
        let rows = service.read(context).rows().clone();
        let (selecting, list_focus) = (service.clone(), focus_handle.clone());
        let list =
            context.new(|_| ColumnList::new("test-explorer", columns, rows, move |app| selecting.read(app).selection(), list_focus).with_heading_command(SORT));
        let mut subscriptions = vec![
            context.observe(&service, |this, _, context| this.refresh(context)),
            context.observe(solution, |this, _, context| this.refresh(context)),
            context.observe(&run, |_, _, context| context.notify()),
            context.subscribe(&list, |this, _, event: &ColumnListEvent<u64>, context| this.handle_list_event(*event, context)),
        ];
        subscriptions.extend(follow_column_setting(&list, COLUMNS_SETTING, context));
        let mut window = Self {
            service,
            run,
            solution: solution.clone(),
            docking: docking.clone(),
            list,
            split: ViewSplit::new(DETAILS_SPLIT, metrics.test_explorer_list_fraction),
            open_menu: None,
            popup: None,
            context_menu_position: None,
            has_asked_for_frame: false,
            toolbar_overflow: ToolbarOverflow::create(TOOLBAR_OVERFLOW, CLOSE_TOOLBAR_OVERFLOW, context),
            buttons: MenuButtons::default(),
            stack_trace: Arc::default(),
            is_finding_links: false,
            details_selection: DetailsSelection::default(),
            focus_handle,
            _subscriptions: subscriptions,
        };
        window.refresh(context);
        window
    }

    /// Returns the handlers of the commands that copy and select the text of the details of `window`.
    fn details_handlers(window: &Entity<Self>) -> [(CommandId, CommandHandler); 2] {
        let (copied, selected) = (window.clone(), window.clone());
        let copy_details: CommandHandler = Rc::new(move |_, handler_app| {
            let shown = copied.read(handler_app);
            let text = shown.details_selection.text(&shown.shown_details(handler_app).1).ok_or("No text of the details is selected.")?;
            copy_to_clipboard(ClipboardItem::new_string(text), handler_app);
            Ok(())
        });
        let select_all_details: CommandHandler = Rc::new(move |_, handler_app| {
            selected.update(handler_app, |this, context| {
                let (_, texts) = this.shown_details(context);
                context.notify();
                if this.details_selection.select_all(texts) {
                    Ok(())
                } else {
                    Err("The details show no text, because not exactly one row is selected.".to_owned())
                }
            })
        });
        [(COPY_DETAILS, copy_details), (SELECT_ALL_DETAILS, select_all_details)]
    }

    /// Returns the handlers of the commands that open and close the menus of `window` and the bar with what does not fit into its toolbar, go to a line of the
    /// stack trace and move the border before the details (TESTEXP-113).
    fn handlers(window: &Entity<Self>) -> Vec<(CommandId, CommandHandler)> {
        let opening = |menu: Option<OpenMenu>| -> CommandHandler {
            let opened = window.clone();
            Rc::new(move |_, handler_app| opened.update(handler_app, |this, context| this.set_open_menu(menu, context)))
        };
        let with_context_menu = window.clone();
        let open_context_menu: CommandHandler = Rc::new(move |_, handler_app| {
            with_context_menu.update(handler_app, |this, context| {
                let (_, row) = this.current_row(context).ok_or("No row is selected.")?;
                let menu = OpenMenu::Context { is_for_group: row.test.is_none() };
                this.set_open_menu(Some(menu), context)
            })
        });
        let with_stack_trace = window.clone();
        let go_to_stack_entry: CommandHandler = Rc::new(move |arguments, handler_app| {
            let (path, position) = with_stack_trace.read(handler_app).stack_entry_place(arguments, handler_app)?;
            FileAccess::now(handler_app).check(&path, None)?;
            open_main_at_place(&path, Some(position..position), handler_app)
        });
        let with_split = window.clone();
        let move_details_border: CommandHandler = Rc::new(move |arguments, handler_app| {
            let share = share_argument(arguments)?;
            with_split.update(handler_app, |this, context| {
                this.split.set_share(share);
                context.notify();
            });
            Ok(())
        });
        let [copy_details, select_all_details] = Self::details_handlers(window);
        let (with_overflow, with_open_bar) = (window.clone(), window.clone());
        let open_bar: CommandHandler = Rc::new(move |_, handler_app| {
            let overflow = with_overflow.read(handler_app).toolbar_overflow.clone();
            overflow.update(handler_app, ToolbarOverflow::open)
        });
        let close_bar: CommandHandler = Rc::new(move |_, handler_app| {
            let overflow = with_open_bar.read(handler_app).toolbar_overflow.clone();
            overflow.update(handler_app, ToolbarOverflow::close);
            Ok(())
        });
        vec![
            copy_details,
            select_all_details,
            (TOOLBAR_OVERFLOW, open_bar),
            (CLOSE_TOOLBAR_OVERFLOW, close_bar),
            (OPEN_RUN_MENU, opening(Some(OpenMenu::Run))),
            (OPEN_PLAYLIST_MENU, opening(Some(OpenMenu::Playlist))),
            (OPEN_OPTIONS_MENU, opening(Some(OpenMenu::Options))),
            (OPEN_CONTEXT_MENU, open_context_menu),
            (CLOSE_MENU, opening(None)),
            (GO_TO_STACK_ENTRY, go_to_stack_entry),
            (MOVE_DETAILS_BORDER, move_details_border),
        ]
    }

    /// Finds out on a background thread which lines of the stack trace that the details show are links, unless that is known: those whose file belongs to the
    /// open solution (TESTEXP-052). Afterwards it looks again, because another result or another solution may be shown by then.
    fn find_links(&mut self, context: &mut Context<'_, Self>) {
        if self.is_finding_links {
            return;
        }
        let details = TestDetails::of(self.service.read(context));
        let Some(texts) = details.texts().map(Arc::clone) else { return };
        let tree = self.solution.read(context).tree();
        if self.stack_trace.is_found(&texts, tree.as_ref()) {
            return;
        }
        self.is_finding_links = true;
        let stack_trace = Arc::clone(&self.stack_trace);
        let finding = context.background_spawn(async move { drop(stack_trace.lines(Some(&texts), tree.as_ref())) });
        let showing = context.spawn(async move |window, task_context| {
            finding.await;
            let shown = window.update(task_context, |this, update_context| {
                this.is_finding_links = false;
                this.find_links(update_context);
                update_context.notify();
            });
            if shown.is_err() {
                tracing::debug!("the Test Explorer was gone before the links of a stack trace were found");
            }
        });
        showing.detach();
    }

    /// Returns the file and the place that `test.go-to-stack-entry` goes to: those of the line that the argument `entry` names among the lines of the
    /// stack trace that the details show of the test the command acts on.
    ///
    /// # Errors
    ///
    /// Returns what to tell whoever ran the command when `entry` names no line, or the line is no link.
    fn stack_entry_place(&self, arguments: &CommandArguments, app: &App) -> Result<(PathBuf, SourcePosition), String> {
        let entry = arguments.get("entry").filter(|text| text.bytes().all(|byte| byte.is_ascii_digit())).and_then(|text| text.parse::<usize>().ok());
        let entry = entry.ok_or_else(|| NO_ENTRY.to_owned())?;
        let lines = self.stack_trace.shown(self.service.read(app).result_texts_of(arguments)?);
        let line = lines.get(entry).ok_or_else(|| format!("The stack trace has no line {entry}: it shows {} lines.", lines.len()))?;
        // What is shown may not know yet whether this is a link, so the solution is asked about this one file.
        let tree = self.solution.read(app).tree();
        let is_in_solution = |file: &Path| tree.as_ref().is_some_and(|solution| is_solution_file(file, solution));
        let (file, number) = line
            .place
            .clone()
            .filter(|(file, _)| is_in_solution(file))
            .ok_or_else(|| "That line of the stack trace names no file of the solution, so it is no link.".to_owned())?;
        Ok((file, SourcePosition { line: number, column: None }))
    }

    /// Opens `menu` in place of the open one, or closes the open one. The menu is drawn when the window is.
    #[expect(clippy::unnecessary_wraps, reason = "it is the last step of the handlers of commands, which return a result")]
    fn set_open_menu(&mut self, menu: Option<OpenMenu>, context: &mut Context<'_, Self>) -> Result<(), String> {
        if menu.is_none_or(|opened| !matches!(opened, OpenMenu::Context { .. })) {
            self.context_menu_position = None;
        }
        self.open_menu = menu;
        self.has_asked_for_frame = false;
        context.notify();
        Ok(())
    }

    /// Shows the tests as they are now.
    fn refresh(&mut self, context: &mut Context<'_, Self>) {
        let rows = self.service.read(context).rows().clone();
        let message = self.message(&rows, context).map(SharedString::from);
        self.list.update(context, |list, list_context| list.set_rows(rows, message, list_context));
        if let Some(key) = self.service.update(context, |service, _| service.take_revealed()) {
            self.list.update(context, |list, list_context| list.scroll_to(key, list_context));
        }
        self.find_links(context);
        if !self.details_selection.is_empty() {
            let (_, texts) = self.shown_details(context);
            self.details_selection.keep_only_for(&texts);
        }
        context.notify();
    }

    /// Returns the lines that the details show, and their texts, which can be selected (TESTEXP-050).
    fn shown_details(&self, app: &App) -> (Vec<DetailLine>, ShownTexts) {
        let details = TestDetails::of(self.service.read(app));
        let lines = details.lines(&self.stack_trace.shown(details.texts()), solution_folder(&self.solution, app));
        let texts = details.shown_texts(&lines);
        (lines, texts)
    }

    /// Returns the text that stands in place of `rows` when the open solution has no tests (TESTEXP-013), or `None` without a solution (TESTEXP-014).
    fn message(&self, rows: &TestRows, app: &App) -> Option<&'static str> {
        self.solution.read(app).session()?;
        (rows.test_count() == 0).then_some(NO_TESTS)
    }

    /// Returns the row that was selected last, when it still is and is shown, with its position from the top.
    fn current_row<'app>(&self, app: &'app App) -> Option<(usize, &'app TestRow)> {
        let service = self.service.read(app);
        service.rows().position_and_row(service.selection().current_selected(service.rows())?)
    }

    /// Reacts to the mouse and the keys in the list by running the commands that these stand for (AGENTS.md rule 22). They run after the current update.
    fn handle_list_event(&mut self, event: ColumnListEvent<u64>, context: &mut Context<'_, Self>) {
        match event {
            ColumnListEvent::Selected { key, change } => context.defer(move |app| run_on_row(SELECT, key, &[("selection", change.name())], app)),
            ColumnListEvent::Activated(key) => {
                let Some(expansion) = self.service.read(context).rows().row(key).map(|row| row.expansion) else { return };
                context.defer(move |app| match expansion {
                    // A group folds or unfolds alone, and nothing is selected (TESTEXP-027).
                    RowExpansion::Collapsed => run_on_row(EXPAND, key, &[("deep", "false")], app),
                    RowExpansion::Expanded => run_on_row(COLLAPSE, key, &[("deep", "false")], app),
                    RowExpansion::None => {
                        // The place that the user leaves is the window with this test selected.
                        run_on_row(SELECT, key, &[("selection", SelectionChange::Only.name())], app);
                        NavigationService::record_tool_window_activation(app, TEST_EXPLORER_WINDOW);
                        run_on_row(GO_TO_TEST, key, &[], app);
                    }
                });
            }
            ColumnListEvent::ContextMenuRequested { key, position } => {
                let unselected = key.filter(|row| !self.service.read(context).selection().contains(*row));
                self.context_menu_position = Some(position);
                let window = context.entity();
                context.defer(move |app| {
                    if let Some(row) = unselected {
                        run_on_row(SELECT, row, &[("selection", SelectionChange::Only.name())], app);
                    }
                    if CommandDispatcher::run(OPEN_CONTEXT_MENU, &CommandArguments::default(), app) != CommandOutcome::Completed {
                        window.update(app, |this, _| this.context_menu_position = None);
                    }
                });
            }
            ColumnListEvent::HeadingClicked(column) => context.defer(move |app| {
                let outcome = CommandDispatcher::run(SORT, &CommandArguments::default(), app);
                tracing::debug!(column, ?outcome, "a heading of the Test Explorer clicked");
            }),
            // Its rows have no check boxes, and its columns no filters yet (TESTEXP-046). What the user does with the columns goes into their setting.
            ColumnListEvent::CheckClicked(_) | ColumnListEvent::FilterRequested(_) | ColumnListEvent::WidthsChanged | ColumnListEvent::ColumnMoved => {}
        }
    }

    /// Handles the arrow keys to the sides as a tree does (TESTEXP-026): Right unfolds a folded group, and goes to the first row in an unfolded one; Left
    /// folds an unfolded group, and goes from any other row to the group it is in. Returns whether the key has done its work.
    fn side_arrow(&self, event: &KeyDownEvent, context: &mut Context<'_, Self>) -> bool {
        let keystroke = &event.keystroke;
        let is_right = match keystroke.key.as_str() {
            "right" => true,
            "left" => false,
            _ => return false,
        };
        if keystroke.modifiers.modified() {
            return false;
        }
        let Some((position, row)) = self.current_row(context) else { return false };
        let rows = self.service.read(context).rows();
        let target = match (is_right, row.expansion) {
            (true, RowExpansion::Collapsed) => Some((EXPAND, row.key, &[("deep", "false")][..])),
            (false, RowExpansion::Expanded) => Some((COLLAPSE, row.key, &[("deep", "false")][..])),
            (true, RowExpansion::Expanded) => rows.key_at(position.saturating_add(1)).map(|next| (SELECT, next, &[][..])),
            (true, RowExpansion::None) => None,
            (false, RowExpansion::Collapsed | RowExpansion::None) => {
                let above = rows.rows().get(..position).into_iter().flatten().rev().find(|candidate| candidate.level < row.level);
                above.map(|group| (SELECT, group.key, &[][..]))
            }
        };
        if let Some((command, key, arguments)) = target {
            context.defer(move |app| run_on_row(command, key, arguments, app));
        }
        true
    }

    /// Passes a key pressed in the window, but not in a control of its toolbar, on to the list, after the keys that only a tree has.
    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        if !self.focus_handle.is_focused(window) {
            return;
        }
        if self.side_arrow(event, context) || self.list.update(context, |list, list_context| list.key_down(event, list_context)) {
            context.stop_propagation();
        }
    }

    /// Draws the open menu when it is not drawn yet, and takes away the drawn one when it is not the open menu any more.
    fn show_open_menu(&mut self, window: &mut Window, context: &mut Context<'_, Self>) {
        if self.popup.as_ref().map(|(shown, _, _)| *shown) == self.open_menu {
            return;
        }
        if let Some((_, popup, _)) = self.popup.take() {
            // The subscription is gone, so that the menu that takes its place stays open.
            popup.update(context, |menu, menu_context| menu.dismiss(window, menu_context));
            self.list.update(context, |list, list_context| list.set_context_menu_open(false, list_context));
        }
        let Some(menu) = self.open_menu else { return };
        let origin = match menu {
            // Shift+F10 is the shortcut of the command, so it does not come through the list as the menu key does (CTXMENU-010).
            OpenMenu::Context { .. } => self.context_menu_position.or_else(|| {
                let list = self.list.read(context);
                list.heading_bounds("test")?;
                let service = self.service.read(context);
                Some(list.show_for_menu(service.selection().current_selected(service.rows()), context))
            }),
            OpenMenu::Run | OpenMenu::Playlist | OpenMenu::Options => self.buttons.origin(menu),
        };
        let Some(origin) = origin else {
            // The button is drawn in this frame for the first time: the menu is drawn in the next one.
            if !self.has_asked_for_frame {
                self.has_asked_for_frame = true;
                context.notify();
            }
            return;
        };
        let popup = context.new(|popup_context| MenuPopup::new(menu.rows(), origin, window, popup_context));
        let subscription = context.subscribe(&popup, |this, _, event: &MenuPopupEvent, context| match event {
            MenuPopupEvent::Dismissed => {
                this.popup = None;
                this.open_menu = None;
                this.context_menu_position = None;
                this.list.update(context, |list, list_context| list.set_context_menu_open(false, list_context));
                context.notify();
            }
        });
        if matches!(menu, OpenMenu::Context { .. }) {
            self.list.update(context, |list, list_context| list.set_context_menu_open(true, list_context));
        }
        self.popup = Some((menu, popup, subscription));
    }

    /// Returns the controls of the toolbar, left to right (TESTEXP-002).
    fn toolbar_items(&self, app: &App) -> Vec<ToolbarItem> {
        let mut items = run_items((self.open_menu, self.run.read(app).is_cancel_shown()), &self.buttons, app);
        items.push(TestCounter::control(TestCounter::all(self.service.read(app).rows())));
        items.extend(view_items(self.open_menu, &self.buttons, &ActiveTheme::of(app).metrics, app));
        items
    }

    /// Returns what a person sees of the window (TESTEXP-112). Rows are on the screen only while the window is.
    fn state(&self, app: &App) -> Value {
        let service = self.service.read(app);
        let list = self.list.read(app);
        let rows = if self.docking.read(app).is_shown(TEST_EXPLORER_WINDOW) { list.rows_state(app) } else { json!([]) };
        let run = self.run.read(app);
        let counters = with_mark(TestCounter::all(service.rows()).into_iter().map(TestCounter::state).collect(), FILTER_BY_STATE, app);
        let open_menu = self.open_menu.map(|menu| json!({ "kind": menu.name(), "rows": menu_rows_state(&menu.rows(), app) }));
        let details = TestDetails::of(service);
        let stack_trace = self.stack_trace.shown(details.texts());
        let details_place = match self.split.axis(&ActiveTheme::of(app).metrics) {
            SplitAxis::Row => "right",
            SplitAxis::Column => "below",
        };
        let mut details_state = details.state(&toolbar_state(&details_items(app), app), &stack_trace, solution_folder(&self.solution, app));
        if let Some(fields) = details_state.as_object_mut() {
            fields.insert("selectedText".to_owned(), json!(self.details_selection.text(&self.shown_details(app).1)));
        }
        json!({
            "toolbar": toolbar_state(&self.toolbar_items(app), app),
            "toolbarOverflow": self.toolbar_overflow.read(app).state(),
            "statusLine": run.status_line(app),
            "statusCounts": run.count_texts(),
            "progressLine": run.progress(app).map(RunProgress::name),
            "counters": counters,
            "columns": with_mark(list.columns_state(), SORT, app),
            "columnWidths": list.column_widths_state(app),
            "rows": rows,
            "message": list.message().map(SharedString::as_ref),
            "selectedCount": service.selection().count(),
            "details": details_state,
            "detailsPlace": details_place,
            "listShare": share_number(self.split.share()),
            "openMenu": open_menu,
        })
    }
}

impl TestExplorerWindow {
    /// Returns the status line: what goes on or how the last run ended, at its right end the warnings and the errors (TESTEXP-004), and along its lower
    /// edge the progress line, of which a part moves until the number of tests is known and which grows from then on (TESTEXP-005).
    fn render_status_line(&self, theme: &Theme, window: &Window, app: &App) -> Div {
        let metrics = &theme.metrics;
        let run = self.run.read(app);
        let progress_line = run.progress(app).map(|progress| {
            let line = match progress {
                RunProgress::Unknown => moving_line("test-explorer-progress", app),
                RunProgress::Share(share) => div()
                    .debug_selector(|| "test-explorer-progress".to_owned())
                    .w(relative(share))
                    .h(to_pixels(metrics.search_progress_height))
                    .bg(to_color(theme.colors.accent))
                    .into_any_element(),
            };
            div().absolute().bottom_0().left_0().right_0().child(line)
        });
        let counts = [Severity::Warning, Severity::Error].into_iter().zip(run.count_texts()).map(|(severity, text)| {
            let glyph = icon(severity_icon(severity), window);
            div().flex().flex_row().items_center().gap(px(metrics.list_leading_icon_gap.get())).child(glyph).child(text)
        });
        let status_counts = div()
            .id("test-explorer-status-counts")
            .flex()
            .flex_row()
            .flex_none()
            .h_full()
            .gap(px(metrics.list_cell_inset.get()))
            .cursor_pointer()
            .on_click(|_, _, click_app| click_app.defer(|clicked_app| drop(CommandDispatcher::run(SHOW_OUTPUT, &CommandArguments::default(), clicked_app))))
            .children(counts);
        div()
            .debug_selector(|| "test-explorer-status-line".to_owned())
            .relative()
            .flex()
            .flex_row()
            .flex_none()
            .items_center()
            .gap(px(metrics.list_cell_inset.get()))
            .h(px(metrics.test_explorer_status_height.get()))
            .px(px(metrics.list_cell_inset.get()))
            .text_color(to_color(theme.colors.text_primary))
            .child(div().flex_1().min_w_0().truncate().child(run.status_line(app)))
            .child(status_counts)
            .children(progress_line)
    }

    /// Returns the details of the selected row below their buttons. The mouse selects their text (TESTEXP-050).
    fn render_details(&mut self, theme: &Theme, window: &Window, context: &mut Context<'_, Self>) -> Stateful<Div> {
        let (lines, texts) = self.shown_details(context);
        let (drawn, layouts) = DetailLine::render_all(&lines, self.details_selection.of(&texts), theme, window, context);
        self.details_selection.set_drawn(layouts, &texts);
        let place = div().flex_1().min_h_0().cursor_text().on_mouse_down(
            MouseButton::Left,
            context.listener(|this, event: &MouseDownEvent, _, press_context| {
                let (_, shown) = this.shown_details(press_context);
                this.details_selection.begin(shown, event.position);
                press_context.notify();
            }),
        );
        let text = ScrollArea::new("test-explorer-details-text", place, div().child(drawn)).track_scroll(&self.details_selection.scroll);
        let dragging = self.details_selection.is_dragging().then(|| {
            pointer_capture(
                context.listener(|this, event: &MouseMoveEvent, _, move_context| {
                    // The button may have been released outside of the window.
                    if event.pressed_button == Some(MouseButton::Left) {
                        this.details_selection.drag_to(event.position, px(ActiveTheme::of(move_context).metrics.list_row_height.get()));
                    } else {
                        this.details_selection.end_drag();
                    }
                    move_context.notify();
                }),
                context.listener(|this, _: &MouseUpEvent, _, release_context| {
                    this.details_selection.end_drag();
                    release_context.notify();
                }),
            )
        });
        div()
            .id("test-explorer-details")
            .flex()
            .flex_col()
            .size_full()
            .child(div().id("test-explorer-details-toolbar").flex_none().child(tool_window_toolbar(details_items(context), context)))
            .child(text)
            .children(dragging)
    }
}

impl Focusable for TestExplorerWindow {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for TestExplorerWindow {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        self.show_open_menu(window, context);
        let theme = ActiveTheme::of(context);
        let toolbar = overflowing_toolbar(self.toolbar_items(context), self.toolbar_overflow.clone());
        let status_line = self.render_status_line(&theme, window, context);
        let details_pane = self.render_details(&theme, window, context);
        div()
            .id("test-explorer-window")
            .key_context(TEST_EXPLORER_KEY_CONTEXT)
            .track_focus(&self.focus_handle)
            .flex()
            .flex_col()
            .size_full()
            .on_key_down(context.listener(Self::key_down))
            .child(toolbar)
            .child(status_line)
            .child(self.split.render((self.list.clone().into_any_element(), details_pane.into_any_element()), |this| &mut this.split, &theme, context))
            .children(self.popup.as_ref().map(|(_, popup, _)| popup.clone()))
    }
}

/// Returns `controls`, a list of what the window's state says of controls that all run `command`, each with whether that is implemented (NOTDONE-006).
fn with_mark(mut controls: Value, command: CommandId, app: &App) -> Value {
    let is_implemented = CommandDispatcher::is_implemented(app, command);
    for fields in controls.as_array_mut().into_iter().flatten().filter_map(Value::as_object_mut) {
        fields.insert("isImplemented".to_owned(), json!(is_implemented));
    }
    controls
}

/// Runs `command` on the row `key`, with `arguments` beside it.
fn run_on_row(command: CommandId, key: u64, arguments: &[(&'static str, &'static str)], app: &mut App) {
    let named = arguments.iter().fold(CommandArguments::default().with("row", key.to_string()), |all, (name, value)| all.with(*name, *value));
    let outcome = CommandDispatcher::run(command, &named, app);
    tracing::debug!(%command, key, ?outcome, "Test Explorer");
}
