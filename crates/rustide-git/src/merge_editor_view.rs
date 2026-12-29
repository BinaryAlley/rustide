//! What the merge editor draws around its three texts and in them: the toolbar, the counts, the headings, the splitters and the marks of the blocks
//! (MERGEEDITOR-010 to MERGEEDITOR-037).

use std::{ops::Range, rc::Rc};

use gpui::{
    AnyElement, App, Context, CursorStyle, Div, Entity, FontWeight, InteractiveElement as _, IntoElement as _, MouseButton, MouseDownEvent, ParentElement as _,
    Pixels, Point, SharedString, Styled as _, Subscription, WeakEntity, Window, canvas, div, point, px, relative,
};
use rustide_commands::{CommandArguments, CommandId, MenuCommandRow, MenuItem};
use rustide_editor_view::{BlockBox, BlockSource, BoxStrip, MarkedBlock, TextInTabLook};
use rustide_text::{ComparedSide, LineIndex, MergeBlock, MergeBlockKind, MergeSide};
use rustide_theme::{LogicalPixels, Theme, ThemeColor};
use rustide_user_interface::{
    ActiveTheme, CommandDispatcher, MenuPopup, MenuPopupEvent, ToolbarButton, ToolbarButtonBounds, command_tooltip, mixed_check_box, outlined_check_box,
    pointer_capture, share_number, to_color, to_pixels, toolbar_separator,
};

use crate::{
    HeadingBox, SegmentState,
    compare_conflict::{COMPARE_CONFLICT, ConflictSides},
    merge_block_colors::MergeBlockColors,
    merge_commands::{
        ACCEPT_MERGE, FOCUS_COMMANDS, HORIZONTAL_VIEW, MIXED_VIEW, MOVE_SPLITTER, NEXT_CONFLICT, NEXT_DIFFERENCE, PREVIOUS_CONFLICT, PREVIOUS_DIFFERENCE,
        SHOW_COMPARISONS, SHOW_CONFLICTS_ONLY, SHOW_OPTIONS, SHOW_WORD_DIFFERENCES, VERTICAL_VIEW, active_merge_tab, take_all_command, take_command,
    },
    merge_editor_tab::{LoadedMerge, MergeEditorTab, counts_text},
    merge_look::{MergeLayout, MergeSplitter},
    merge_part::MergePart,
    merge_rows::PlacedLines,
};

/// A menu of the toolbar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MergeMenu {
    /// That of the gear.
    Options,
    /// That of "Compare".
    Comparisons,
}

/// What the parts around the texts remember between two frames.
#[derive(Default)]
pub(crate) struct MergeControls {
    /// Where the texts were drawn, with their headings.
    area: ToolbarButtonBounds,
    /// Where the gear was drawn.
    gear: ToolbarButtonBounds,
    /// Where "Compare" was drawn.
    compare: ToolbarButtonBounds,
    /// The splitter that is dragged, with how far from it the pointer took it, as a share of the room.
    drag: Option<(MergeSplitter, f32)>,
    /// The menu that opens with the next frame.
    wanted: Option<MergeMenu>,
    /// The open menu.
    menu: Option<(Entity<MenuPopup>, Subscription)>,
}

impl MergeEditorTab {
    /// Opens `menu` once the tab is drawn.
    pub(crate) fn want_menu(&mut self, menu: MergeMenu, context: &mut Context<'_, Self>) {
        self.controls.wanted = Some(menu);
        context.notify();
    }

    /// Opens the menu that somebody asked for below its button. It is made after this update, because its rows can ask for the active tab.
    fn open_wanted_menu(&mut self, window: &Window, context: &mut Context<'_, Self>) {
        let Some(menu) = self.controls.wanted.take() else { return };
        let bounds = match menu {
            MergeMenu::Options => self.controls.gear.get(),
            MergeMenu::Comparisons => self.controls.compare.get(),
        };
        let origin = bounds.map_or_else(|| point(px(0.0), px(0.0)), |button| point(button.left(), button.bottom()));
        let rows = match menu {
            MergeMenu::Options => self.options_menu(),
            MergeMenu::Comparisons => self.comparisons_menu(),
        };
        let view = context.weak_entity();
        window.defer(context, move |deferred_window, app| {
            let popup = gpui::AppContext::new(app, |popup_context| MenuPopup::new(rows, origin, deferred_window, popup_context));
            let opened = view.update(app, |tab, tab_context| {
                let closing = tab_context.subscribe(&popup, |this, _, event: &MenuPopupEvent, event_context| match event {
                    MenuPopupEvent::Dismissed => {
                        this.controls.menu = None;
                        event_context.notify();
                    }
                });
                tab.controls.menu = Some((popup, closing));
                tab_context.notify();
            });
            tracing::trace!(is_there = opened.is_ok(), "a menu of the merge editor was opened");
        });
    }

    /// Returns the menu of the gear (MERGEEDITOR-020).
    pub(crate) fn options_menu(&self) -> Vec<MenuItem> {
        let layouts = [(VERTICAL_VIEW, MergeLayout::Vertical), (HORIZONTAL_VIEW, MergeLayout::Horizontal), (MIXED_VIEW, MergeLayout::Mixed)];
        let layouts = layouts.map(|(id, layout)| MenuItem::CommandRow(MenuCommandRow::new(id).with_check_mark(layout == self.look.layout)));
        layouts.into_iter().chain([MenuItem::Separator]).chain(FOCUS_COMMANDS.map(MenuItem::Command)).collect()
    }

    /// Returns the row or the button that compares `sides` of the file.
    fn comparison_arguments(&self, sides: ConflictSides) -> CommandArguments {
        CommandArguments::default().with("path", self.file().to_string_lossy()).with("sides", sides.name())
    }

    /// Returns the menu of "Compare" (MERGEEDITOR-020).
    pub(crate) fn comparisons_menu(&self) -> Vec<MenuItem> {
        let path = self.file().to_string_lossy().into_owned();
        let rows = [
            (ConflictSides::CurrentAndIncoming, "Compare Current with Incoming"),
            (ConflictSides::Current, "Compare Current with Base"),
            (ConflictSides::Incoming, "Compare Incoming with Base"),
        ];
        let row = |(sides, label): (ConflictSides, &'static str)| {
            let row = MenuCommandRow::new(COMPARE_CONFLICT).with_argument("path", &path).with_argument("sides", sides.name());
            MenuItem::CommandRow(row.with_label(label))
        };
        rows.map(row).into()
    }

    /// Returns the buttons of the toolbar: those from the left on, and those at the right end (MERGEEDITOR-020).
    pub(crate) fn toolbar_buttons(&self, app: &App) -> [Vec<ToolbarButton>; 2] {
        let with_icon = |command: CommandId, icon: &'static str| ToolbarButton::new(command, icon, command_tooltip(command, app));
        let with_text = |command: CommandId, text: &'static str| ToolbarButton::without_icon(command, text, command_tooltip(command, app));
        let current = self.current_block(app).and_then(|index| self.loaded()?.block(index));
        let take = |side: MergeSide, text: &'static str| {
            let is_offered = current.is_some_and(|(block, _)| block.offers(side));
            with_text(take_command(side), text).checked(current.is_some_and(|(_, state)| state.taken.has(side))).available_when(is_offered)
        };
        let compare = ToolbarButton::new(COMPARE_CONFLICT, "compare", "Compare Current with Incoming")
            .with_text("Compare")
            .with_arguments(self.comparison_arguments(ConflictSides::CurrentAndIncoming))
            .with_drop_down_menu(SHOW_COMPARISONS, self.comparisons_menu())
            .recording_bounds(Rc::clone(&self.controls.compare));
        let left = vec![
            with_icon(PREVIOUS_DIFFERENCE, "previous-difference"),
            with_icon(NEXT_DIFFERENCE, "next-difference"),
            with_text(SHOW_CONFLICTS_ONLY, "Show Conflicts Only").checked(self.look.shows_conflicts_only),
            take(MergeSide::Incoming, "Take Incoming"),
            take(MergeSide::Current, "Take Current"),
            compare,
            with_text(ACCEPT_MERGE, "Accept Merge"),
        ];
        let gear = with_icon(SHOW_OPTIONS, "gear").with_drop_down_arrow_menu(self.options_menu()).recording_bounds(Rc::clone(&self.controls.gear));
        [left, vec![with_text(SHOW_WORD_DIFFERENCES, "Show Word Diffs").checked(self.look.marks_words), gear]]
    }

    /// Returns the toolbar.
    pub(crate) fn render_toolbar(&self, theme: &Theme, app: &App) -> Div {
        let [left, right] = self.toolbar_buttons(app);
        line_of(theme, theme.metrics.merge_toolbar_height)
            .debug_selector(|| "merge-toolbar".to_owned())
            .children(left)
            .child(div().flex_1())
            .child(toolbar_separator(app))
            .children(right)
    }

    /// Returns the line with the buttons for conflicts and the counts of `merge` (MERGEEDITOR-021, MERGEEDITOR-052).
    pub(crate) fn render_counts(merge: &LoadedMerge, theme: &Theme, app: &App) -> Div {
        let button = |command: CommandId, icon: &'static str| {
            div()
                .flex_none()
                .w(to_pixels(theme.metrics.merge_counts_button_width))
                .flex()
                .justify_center()
                .bg(to_color(theme.colors.merge_counts_button))
                .child(ToolbarButton::new(command, icon, command_tooltip(command, app)))
        };
        line_of(theme, theme.metrics.merge_counts_height)
            .gap(to_pixels(theme.metrics.merge_inset))
            .child(button(PREVIOUS_CONFLICT, "previous-message"))
            .child(button(NEXT_CONFLICT, "next-message"))
            .child(div().debug_selector(|| "merge-counts".to_owned()).flex_none().child(counts_text(&merge.result)))
    }

    /// Returns the texts of `merge` with their headings and the splitters, arranged as the layout says (MERGEEDITOR-010, MERGEEDITOR-014).
    pub(crate) fn render_texts(&self, merge: &LoadedMerge, theme: &Theme, context: &Context<'_, Self>) -> Div {
        let [first, second] = MergeSplitter::ALL.map(|splitter| self.look.share(splitter));
        let part = |part: MergePart| self.render_part(part, merge, theme, context);
        let splitter = |splitter: MergeSplitter| self.render_splitter(splitter, theme, context);
        let texts = match self.look.layout {
            MergeLayout::Mixed => {
                let sides = div().size_full().flex().child(sized(part(MergePart::Incoming), first, true)).child(splitter(MergeSplitter::First));
                let sides = sides.child(sized(part(MergePart::Current), 1.0 - first, true));
                let above = div().size_full().flex().flex_col().child(sized(sides, second, false)).child(splitter(MergeSplitter::Second));
                above.child(sized(part(MergePart::Result), 1.0 - second, false))
            }
            MergeLayout::Vertical | MergeLayout::Horizontal => {
                let is_upright = self.look.layout == MergeLayout::Vertical;
                let row = if is_upright { div().size_full().flex() } else { div().size_full().flex().flex_col() };
                row.child(sized(part(MergePart::Incoming), first, is_upright))
                    .child(splitter(MergeSplitter::First))
                    .child(sized(part(MergePart::Result), second - first, is_upright))
                    .child(splitter(MergeSplitter::Second))
                    .child(sized(part(MergePart::Current), 1.0 - second, is_upright))
            }
        };
        let area = Rc::clone(&self.controls.area);
        div().relative().flex_1().min_h_0().child(canvas(move |bounds, _, _| area.set(Some(bounds)), |_, (), _, _| {}).absolute().size_full()).child(texts)
    }

    /// Returns `part` of `merge` with its heading above the text.
    fn render_part(&self, part: MergePart, merge: &LoadedMerge, theme: &Theme, context: &Context<'_, Self>) -> Div {
        div()
            .debug_selector(move || format!("merge-{}", part.name()))
            .size_full()
            .flex()
            .flex_col()
            .child(self.render_heading(part, merge, theme, context))
            .child(div().flex_1().min_h_0().child(merge.editor(part).clone()))
    }

    /// Returns the heading of `part`: "Incoming:" and "Current:" with a check box and the name of the side, or "Result:" with the path (MERGEEDITOR-010,
    /// MERGEEDITOR-037).
    fn render_heading(&self, part: MergePart, merge: &LoadedMerge, theme: &Theme, context: &Context<'_, Self>) -> Div {
        let (title, name) = match part {
            MergePart::Incoming => ("Incoming:", self.name_of(MergeSide::Incoming).to_owned()),
            MergePart::Current => ("Current:", self.name_of(MergeSide::Current).to_owned()),
            MergePart::Result => ("Result:", self.shown_path()),
        };
        let texts = [div().flex_none().font_weight(FontWeight::BOLD).child(title), div().flex_1().min_w_0().truncate().child(name)];
        let line = line_of(theme, theme.metrics.merge_heading_height).gap(to_pixels(theme.metrics.merge_inset));
        let heading_box = part.side().map(|side| heading_box(side, merge.result.heading(side), theme, context));
        if self.box_strip(part) == BoxStrip::AtRightEdge { line.children(texts).children(heading_box) } else { line.children(heading_box).children(texts) }
    }

    /// Returns `splitter`, which can be dragged. A double click puts its first place back (MERGEEDITOR-015).
    fn render_splitter(&self, splitter: MergeSplitter, theme: &Theme, context: &Context<'_, Self>) -> Div {
        let width = to_pixels(theme.metrics.merge_splitter_width);
        let line = div().debug_selector(move || format!("merge-splitter-{}", splitter.name())).flex_none().bg(to_color(theme.colors.merge_box_fill));
        let line = if self.look.is_upright(splitter) {
            line.w(width).h_full().cursor(CursorStyle::ResizeLeftRight)
        } else {
            line.h(width).w_full().cursor(CursorStyle::ResizeUpDown)
        };
        line.on_mouse_down(
            MouseButton::Left,
            context.listener(move |tab, event: &MouseDownEvent, _, press_context| {
                press_context.stop_propagation();
                if event.click_count == 2 {
                    tab.controls.drag = None;
                    let (view, share) = (press_context.weak_entity(), tab.look.first_share(splitter));
                    press_context.defer(move |app| move_splitter(&view, splitter, share, app));
                } else if let Some(pointed) = tab.share_at(splitter, event.position) {
                    tab.controls.drag = Some((splitter, pointed - tab.look.share(splitter)));
                }
                press_context.notify();
            }),
        )
    }

    /// Returns which share of the room is before `position`, as `splitter` divides it, once the texts were drawn.
    fn share_at(&self, splitter: MergeSplitter, position: Point<Pixels>) -> Option<f32> {
        let area = self.controls.area.get()?;
        let (before, room) =
            if self.look.is_upright(splitter) { (position.x - area.left(), area.size.width) } else { (position.y - area.top(), area.size.height) };
        (room > px(0.0)).then(|| before / room)
    }

    /// Returns what lies over the tab: what follows the pointer while a splitter is dragged, and the open menu.
    pub(crate) fn render_over(&mut self, window: &Window, context: &mut Context<'_, Self>) -> Vec<AnyElement> {
        self.open_wanted_menu(window, context);
        let drag = self.controls.drag.map(|(splitter, grab)| {
            let (moved, released) = (context.weak_entity(), context.weak_entity());
            pointer_capture(
                move |event, _, app| {
                    let share = moved.upgrade().and_then(|tab| tab.read(app).share_at(splitter, event.position));
                    if let Some(share) = share {
                        move_splitter(&moved, splitter, share - grab, app);
                    }
                },
                move |_, _, app| {
                    let ended = released.update(app, |tab, release_context| {
                        tab.controls.drag = None;
                        release_context.notify();
                    });
                    tracing::trace!(is_there = ended.is_ok(), "a splitter of the merge editor was let go");
                },
            )
        });
        drag.into_iter().chain(self.controls.menu.as_ref().map(|(popup, _)| popup.clone().into_any_element())).collect()
    }

    /// Returns where the check boxes of `part` are (MERGEEDITOR-014, MERGEEDITOR-030).
    fn box_strip(&self, part: MergePart) -> BoxStrip {
        match (part, self.look.layout) {
            (MergePart::Result, _) => BoxStrip::None,
            (MergePart::Incoming, MergeLayout::Vertical) => BoxStrip::AtRightEdge,
            (MergePart::Incoming | MergePart::Current, _) => BoxStrip::BesideNumbers,
        }
    }

    /// Returns what the text of `part` gets from the merge editor (MERGEEDITOR-011).
    pub(crate) fn text_look(&self, part: MergePart, context: &Context<'_, Self>) -> TextInTabLook {
        let view = context.weak_entity();
        let blocks: BlockSource = Rc::new(move |lines: Range<LineIndex>, app: &App| {
            let tab = view.upgrade();
            tab.map_or_default(|known| known.read(app).marked_blocks(part, &lines, &view, app))
        });
        TextInTabLook {
            blocks,
            box_strip: self.box_strip(part),
            // The two upper texts have one together.
            has_scroll_bar: part != MergePart::Incoming || self.look.layout != MergeLayout::Mixed,
            has_zoom_box: part == MergePart::Result,
        }
    }

    /// Returns the blocks and the lines written by hand among `lines` of `part`, each with its marks. It runs while the editor of `part` is drawn, so it reads
    /// none of the editors (MERGEEDITOR-075).
    fn marked_blocks(&self, part: MergePart, lines: &Range<LineIndex>, view: &WeakEntity<Self>, app: &App) -> Vec<MarkedBlock> {
        let (Some(merge), theme) = (self.loaded(), ActiveTheme::of(app)) else { return Vec::new() };
        let blocks = merge.rows.blocks_in(part, lines).filter_map(|(index, placed)| {
            let (block, state) = merge.block(index)?;
            if self.look.shows_conflicts_only && block.kind != MergeBlockKind::Conflict {
                return None;
            }
            let colors = MergeBlockColors::new(part, block, state, &theme.colors);
            let words = part.side().filter(|_| self.look.marks_words).map_or_default(|side| changed_words(merge, side, placed, lines));
            let check_box = part.side().filter(|side| block.offers(*side)).map(|side| block_box(index, side, state, (view, &theme)));
            let outline = (self.shown_block() == Some(index)).then_some(theme.colors.merge_block_border);
            Some(MarkedBlock { words, outline, check_box, ..marked(placed, &colors, theme.colors.merge_taken_word) })
        });
        let written_colors = MergeBlockColors::of_written_lines(part, &theme.colors);
        let written = merge.rows.written_in(part, lines).map(|placed| marked(placed, &written_colors, theme.colors.merge_taken_word));
        let mut found: Vec<MarkedBlock> = blocks.chain(written).collect();
        found.sort_by_key(|block| (block.lines.start, block.rows_before));
        found
    }
}

impl LoadedMerge {
    /// Returns the block `index` with what is known of it.
    pub(crate) fn block(&self, index: usize) -> Option<(&MergeBlock, SegmentState)> {
        self.result.merge().blocks().get(index).zip(self.result.state(index))
    }
}

/// Returns the lines `placed` with `colors`, without words, a border or a box. `word` fills the words when `colors` has no color for them.
fn marked(placed: &PlacedLines, colors: &MergeBlockColors, word: ThemeColor) -> MarkedBlock {
    MarkedBlock {
        lines: placed.lines.clone(),
        rows_before: placed.before,
        rows_above: placed.above,
        rows_below: placed.below,
        fill: colors.fill,
        text: colors.text,
        words: Vec::new(),
        word_fill: colors.word.unwrap_or(word),
        hatch: Some(colors.hatch),
        outline: None,
        check_box: None,
    }
}

/// Returns the changed words of `side` in those of the lines `placed` that are among `shown`. A block without a color for them has none that differ, or shows
/// none.
fn changed_words(
    merge: &LoadedMerge,
    side: MergeSide,
    placed: &PlacedLines,
    shown: &Range<LineIndex>,
) -> Vec<(LineIndex, Vec<Range<rustide_text::ByteOffset>>)> {
    let compared = match side {
        MergeSide::Incoming => ComparedSide::Left,
        MergeSide::Current => ComparedSide::Right,
    };
    let lines = placed.lines.start.max(shown.start).get()..placed.lines.end.min(shown.end).get();
    lines.map(LineIndex::new).map(|line| (line, merge.comparison.changed_words(compared, line))).collect()
}

/// Returns the box of `side` at the block `index`, of which `state` is known. A press on it runs the command with the number of the block (MERGEEDITOR-030).
fn block_box(index: usize, side: MergeSide, state: SegmentState, (view, theme): (&WeakEntity<MergeEditorTab>, &Theme)) -> BlockBox {
    let number = index.saturating_add(1);
    let (tab, command) = (view.clone(), take_command(side));
    BlockBox {
        name: format!("merge-box-{}-{number}", crate::side_name(side)).into(),
        is_checked: state.taken.has(side),
        bracket: if state.is_open { theme.colors.merge_open_bracket } else { theme.colors.merge_decided_hatch },
        on_press: Rc::new(move |app: &mut App| run_in_tab(&tab, command, CommandArguments::default().with("block", number.to_string()), app)),
    }
}

/// Returns the box in the heading of `side`, which looks as `state` says (MERGEEDITOR-037).
fn heading_box(side: MergeSide, state: HeadingBox, theme: &Theme, context: &Context<'_, MergeEditorTab>) -> Div {
    let name = SharedString::from(format!("merge-box-all-{}", crate::side_name(side)));
    let (box_length, color) = (theme.metrics.merge_heading_box, theme.colors.merge_box_border);
    let selector = name.to_string();
    let drawn = match state {
        HeadingBox::Empty | HeadingBox::Ticked => outlined_check_box(state == HeadingBox::Ticked, name, (box_length, box_length), color, color),
        HeadingBox::Partial => mixed_check_box(name, (box_length, box_length), color, color),
    };
    let tab = context.weak_entity();
    drawn
        .debug_selector(move || selector)
        .flex_none()
        .bg(to_color(theme.colors.merge_box_fill))
        .cursor_pointer()
        .on_mouse_down(MouseButton::Left, move |_, _, app| run_in_tab(&tab, take_all_command(side), CommandArguments::default(), app))
}

/// Runs `command` with `arguments` in the merge editor `tab` once the event at hand is over. The tab becomes the active one first, because its commands act on
/// that.
fn run_in_tab(tab: &WeakEntity<MergeEditorTab>, command: CommandId, arguments: CommandArguments, app: &mut App) {
    let view = tab.clone();
    app.defer(move |later| {
        let Some(merging) = view.upgrade() else { return };
        if active_merge_tab(later).as_ref() != Some(&merging) {
            MergeEditorTab::activate(&merging, later);
        }
        let outcome = CommandDispatcher::run(command, &arguments, later);
        tracing::debug!(%command, ?outcome, "merge editor command");
    });
}

/// Gives what is before `splitter` of `tab` the share `share`, with the command.
fn move_splitter(tab: &WeakEntity<MergeEditorTab>, splitter: MergeSplitter, share: f32, app: &mut App) {
    let arguments = CommandArguments::default().with("splitter", splitter.name()).with("share", share_number(share).to_string());
    run_in_tab(tab, MOVE_SPLITTER, arguments, app);
}

/// Returns `child` with the share `share` of the width when `is_upright`, and otherwise of the height. The splitters take their room from all.
fn sized(child: Div, share: f32, is_upright: bool) -> Div {
    let part = div().min_w_0().min_h_0().overflow_hidden().child(child);
    if is_upright { part.h_full().w(relative(share)) } else { part.w_full().h(relative(share)) }
}

/// Returns an empty line of the tool window's color that is `height` high.
fn line_of(theme: &Theme, height: LogicalPixels) -> Div {
    div()
        .flex_none()
        .h(to_pixels(height))
        .px(to_pixels(theme.metrics.merge_inset))
        .flex()
        .items_center()
        .overflow_hidden()
        .bg(to_color(theme.colors.tool_window_background))
        .text_color(to_color(theme.colors.text_primary))
}
