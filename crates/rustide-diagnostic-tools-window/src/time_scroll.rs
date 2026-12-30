//! The [`ScrolledTime`] type: the session as the scroll bar below the graphs scrolls it (DIAGTOOLS-025).

use gpui::{App, Axis, Context, Entity, Pixels};
use rustide_commands::CommandArguments;
use rustide_user_interface::{ActiveTheme, ScrollExtent, ScrollMovement, ScrollSource};

use crate::{
    diagnostic_tools::DiagnosticTools,
    time_area::TimeArea,
    window_commands::{SCROLL_TO, run},
};

/// The time of a session, of which a part is in view.
#[derive(Clone)]
pub(crate) struct ScrolledTime(pub(crate) Entity<DiagnosticTools>);

impl ScrollSource<TimeArea> for ScrolledTime {
    fn extent(&self, _: Axis, app: &App) -> Option<ScrollExtent> {
        let tools = self.0.read(app);
        let (view, now) = (tools.view(), tools.now());
        let last = view.last_start(now);
        let position = if last > 0.0 { view.start().milliseconds() / last } else { 1.0 };
        let visible_share = view.length() / now.later_of(view.end()).milliseconds();
        view.is_longer_session(now).then(|| ScrollExtent { position: to_single(position), visible_share: to_single(visible_share) })
    }

    fn scroll(&self, _: Axis, movement: ScrollMovement, _: &mut TimeArea, context: &mut Context<'_, TimeArea>) -> bool {
        let step = f64::from(ActiveTheme::of(context).metrics.scroll_arrow_side_step.get());
        let tools = self.0.read(context);
        let view = tools.view();
        let (start, last) = (view.start().milliseconds(), view.last_start(tools.now()).max(0.0));
        let wanted = match movement {
            ScrollMovement::Step(direction) => f64::from(direction.sign()).mul_add(step * view.length() / view.width(), start),
            ScrollMovement::Page(direction) => f64::from(direction.sign()).mul_add(view.length(), start),
            ScrollMovement::To(position) => f64::from(position) * last,
        };
        let reached = wanted.clamp(0.0, last);
        if (reached - start).abs() < f64::EPSILON {
            return false;
        }
        let arguments = CommandArguments::default().with("start", reached.to_string());
        context.defer(move |app| run(SCROLL_TO, &arguments, app));
        true
    }
}

/// Returns `number` as the user interface calculates with it.
fn to_single(number: f64) -> f32 {
    Pixels::from(number).into()
}
