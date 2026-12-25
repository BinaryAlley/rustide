//! The line spacing of the text editor (specs/editor/line-spacing.md): its setting, and how open editors follow it.

use gpui::App;
use rustide_editor::{EditorModel, LineSpacing};
use rustide_user_interface::{ActiveTheme, OptionsChoice, Setting};
use serde_json::Value;

use crate::EditorView;

/// How much higher the rows are than the text needs (LINESPACE-001).
pub(crate) const LINE_SPACING: Setting<LineSpacing> = Setting {
    name: "editor.line-spacing",
    default: LineSpacing::Single,
    description: "How high the rows of the text editor are, as a multiple of the height that the text needs: 1.0, 1.15, 1.5, 2.0, 2.5 or 3.0.",
};

/// What the list on the page of the options window shows for each value.
pub(crate) const LINE_SPACING_NAMES: &[OptionsChoice] = &[
    OptionsChoice { value: "1.0", name: "1.0" },
    OptionsChoice { value: "1.15", name: "1.15" },
    OptionsChoice { value: "1.5", name: "1.5" },
    OptionsChoice { value: "2.0", name: "2.0" },
    OptionsChoice { value: "2.5", name: "2.5" },
    OptionsChoice { value: "3.0", name: "3.0" },
];

impl EditorView {
    /// Makes the rows as high as the setting says, with the row at the top of each pane where it is, and the room of an embedded editor as many of them as
    /// hold its height (LINESPACE-004, LINESPACE-005).
    pub(crate) fn take_over_line_spacing(&mut self, app: &App) {
        let spacing = self.followed_settings.line_spacing;
        let Ok(model) = self.model_mut() else { return };
        if model.settings().line_spacing == spacing {
            return;
        }
        model.set_line_spacing(spacing);
        let metrics = ActiveTheme::of(app).metrics;
        // A hint is as high as before, so it is another part of a row.
        self.follow_hint_height(&metrics);
        self.exchange_panes();
        self.follow_hint_height(&metrics);
        self.exchange_panes();
        self.fit_embedded(&metrics);
    }

    /// Returns the spacing for automation, as the factor that it is (LINESPACE-006).
    pub(crate) fn line_spacing_state(&self) -> Value {
        self.model().map(EditorModel::settings).map_or(Value::Null, |settings| (f64::from(settings.line_spacing.percent()) / 100.0).into())
    }
}
