//! The [`TimeView`] type: which part of the session the graphs show, and at which scale (DIAGTOOLS-021 to DIAGTOOLS-028).

use crate::{session_time::SessionTime, time_span::TimeSpan};

/// The milliseconds in a pixel at first: 10 seconds are 140 pixels (DIAGTOOLS-021).
const FIRST_SCALE: f64 = 10_000.0 / 140.0;

/// How many pixels wide the graphs are taken for until they are drawn, as observed.
const FIRST_WIDTH: f64 = 387.0;

/// The milliseconds of the shortest stretch that can fill the view (DIAGTOOLS-131).
const SHORTEST: f64 = 10.0;

/// The milliseconds of the longest one: seven days (DIAGTOOLS-131).
const LONGEST: f64 = 7.0 * 86_400_000.0;

/// Whether the view moves by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ViewMode {
    /// It goes along with the session (DIAGTOOLS-024).
    Following,
    /// The whole session fills it (DIAGTOOLS-100).
    Whole,
    /// It stays where it is.
    Standing,
}

/// The part of the session that is in view.
#[derive(Debug, Clone, PartialEq)]
pub struct TimeView {
    /// The time at its left edge, in milliseconds.
    start: f64,
    /// The milliseconds in a pixel.
    scale: f64,
    /// How many pixels wide it is.
    width: f64,
    /// Whether it moves by itself.
    mode: ViewMode,
}

impl TimeView {
    /// How many pixels wide it is at least, also where nothing has room.
    pub const LEAST_WIDTH: f64 = 1.0;

    /// Makes it `width` pixels wide, at the same scale, for a session that has come to `now`.
    pub fn set_width(&mut self, width: f64, now: SessionTime) {
        self.width = width.max(Self::LEAST_WIDTH);
        match self.mode {
            ViewMode::Following => {
                self.start = 0.0;
                self.advance(now);
            }
            ViewMode::Whole => self.show_whole(now),
            ViewMode::Standing => (),
        }
    }

    /// Goes along with a session that has come to `now`: when that is at the right edge, the view moves on by thirds of its length (DIAGTOOLS-024).
    pub fn advance(&mut self, now: SessionTime) {
        let beyond = now.milliseconds() - self.end().milliseconds();
        if self.mode == ViewMode::Following && beyond >= 0.0 {
            let third = self.length() / 3.0;
            self.start += ((beyond / third).floor() + 1.0) * third;
        }
    }

    /// Halves the time in the view, around its middle, and stops following (DIAGTOOLS-026).
    pub fn zoom_in(&mut self) {
        self.zoom_to_length(self.length() / 2.0);
    }

    /// Doubles the time in the view, around its middle, and follows a session that has come to `now` when that is in it and nothing is selected
    /// (DIAGTOOLS-026).
    pub fn zoom_out(&mut self, now: SessionTime, has_selection: bool) {
        self.zoom_to_length(self.length() * 2.0);
        if !has_selection && now >= self.start() && now < self.end() {
            self.mode = ViewMode::Following;
        }
    }

    /// Returns whether less time than now can fill it (DIAGTOOLS-131).
    pub fn can_zoom_in(&self) -> bool {
        self.length() > SHORTEST * 1.000_001
    }

    /// Returns whether more time than now can fill it (DIAGTOOLS-131).
    pub fn can_zoom_out(&self) -> bool {
        self.length() < LONGEST * 0.999_999
    }

    /// Puts `time` at the left edge. At the end of a session that has come to `now` it follows again, unless something is selected (DIAGTOOLS-025).
    pub fn scroll_to(&mut self, time: SessionTime, now: SessionTime, has_selection: bool) {
        let last = self.last_start(now);
        if time.milliseconds() < last {
            self.start = time.milliseconds();
            self.mode = ViewMode::Standing;
            return;
        }
        self.start = last;
        self.mode = if has_selection { ViewMode::Standing } else { ViewMode::Following };
        self.advance(now);
    }

    /// Returns whether a session that has come to `now` does not fit, so that there is something to scroll (DIAGTOOLS-025).
    pub fn is_longer_session(&self, now: SessionTime) -> bool {
        self.start > 0.0 || now > self.end()
    }

    /// Goes back to the first scale and follows a session that has come to `now` (DIAGTOOLS-027).
    pub fn reset(&mut self, now: SessionTime) {
        *self = Self { width: self.width, ..Self::default() };
        self.advance(now);
    }

    /// Follows a session that has come to `now`, at the present scale (DIAGTOOLS-133).
    pub fn follow(&mut self, now: SessionTime) {
        self.start = self.start.min(now.milliseconds());
        self.mode = ViewMode::Following;
        self.advance(now);
    }

    /// Makes the view `factor` times as long, within its limits, so that `time` stays where it is on the screen. A view that would begin before the session
    /// begins with it.
    pub fn zoom_around(&mut self, time: SessionTime, factor: f64) {
        let share = (time.milliseconds() - self.start) / self.length();
        let limited = (self.length() * factor).clamp(SHORTEST, LONGEST);
        self.start = share.mul_add(-limited, time.milliseconds()).max(0.0);
        self.scale = limited / self.width;
        self.mode = ViewMode::Standing;
    }

    /// Stays where it is from now on (DIAGTOOLS-032).
    pub const fn stand_still(&mut self) {
        self.mode = ViewMode::Standing;
    }

    /// Fills it with `stretch` (DIAGTOOLS-028).
    pub fn show(&mut self, stretch: TimeSpan) {
        self.start = stretch.start().milliseconds();
        self.scale = stretch.length().clamp(SHORTEST, LONGEST) / self.width;
        self.mode = ViewMode::Standing;
    }

    /// Fills it with a whole session that ended at `now` (DIAGTOOLS-100).
    pub fn show_whole(&mut self, now: SessionTime) {
        self.show(TimeSpan::new(SessionTime::default(), now));
        self.mode = ViewMode::Whole;
    }

    /// Stops following and brings `stretch` into view, at a coarser scale only when it does not fit otherwise (DIAGTOOLS-033).
    pub fn make_room_for(&mut self, stretch: TimeSpan) {
        if stretch.length() > self.length() {
            self.show(stretch);
        } else if stretch.start() < self.start() || stretch.end() > self.end() {
            let room = self.length() - stretch.length();
            self.start = (stretch.start().milliseconds() - room / 2.0).max(0.0);
        }
        self.mode = ViewMode::Standing;
    }

    /// Returns the time at its left edge.
    pub const fn start(&self) -> SessionTime {
        SessionTime::from_milliseconds(self.start)
    }

    /// Returns the time at its right edge.
    pub fn end(&self) -> SessionTime {
        self.time_at(self.width)
    }

    /// Returns how many milliseconds are in it.
    pub fn length(&self) -> f64 {
        self.width * self.scale
    }

    /// Returns how many pixels wide it is.
    pub const fn width(&self) -> f64 {
        self.width
    }

    /// Returns the milliseconds in a pixel.
    pub const fn milliseconds_per_pixel(&self) -> f64 {
        self.scale
    }

    /// Returns how many pixels right of its left edge `time` is.
    pub fn x_of(&self, time: SessionTime) -> f64 {
        (time.milliseconds() - self.start) / self.scale
    }

    /// Returns the time at `x` pixels right of its left edge.
    pub fn time_at(&self, x: f64) -> SessionTime {
        SessionTime::from_milliseconds(x.mul_add(self.scale, self.start))
    }

    /// Returns the latest time that scrolling puts at the left edge while the session has come to `now`: the last page.
    pub fn last_start(&self, now: SessionTime) -> f64 {
        (now.milliseconds() - self.length()).max(0.0)
    }

    /// Returns whether it goes along with the session.
    pub fn is_following(&self) -> bool {
        self.mode == ViewMode::Following
    }

    /// Returns whether the whole session fills it.
    pub fn is_whole(&self) -> bool {
        self.mode == ViewMode::Whole
    }

    /// Returns whether it has the scale of the beginning.
    pub fn is_at_first_scale(&self) -> bool {
        (self.scale / FIRST_SCALE - 1.0).abs() < 1e-9
    }

    /// Fills it with `length` milliseconds around its middle, within the limits, and stops following.
    fn zoom_to_length(&mut self, length: f64) {
        let middle = self.start + self.length() / 2.0;
        let limited = length.clamp(SHORTEST, LONGEST);
        self.start = (middle - limited / 2.0).max(0.0);
        self.scale = limited / self.width;
        self.mode = ViewMode::Standing;
    }
}

impl Default for TimeView {
    fn default() -> Self {
        Self { start: 0.0, scale: FIRST_SCALE, width: FIRST_WIDTH, mode: ViewMode::Following }
    }
}

#[cfg(test)]
#[path = "../tests/unit/time_view.rs"]
mod tests;
