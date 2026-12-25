//! Unit tests for which glyph a breakpoint has (BREAKPOINT-101).

use std::{collections::BTreeSet, path::Path};

use rustide_workspace::{
    BreakpointAction, BreakpointExpression, BreakpointId, BreakpointMessage, BreakpointSettings, ExpressionKind, HitComparison, HitCondition,
};

use super::{BreakpointGlyph, GlyphState};

/// Returns settings with an expression.
fn with_expression() -> BreakpointSettings {
    BreakpointSettings { expression: BreakpointExpression::new(ExpressionKind::IsTrue, "x == 5".to_owned()).ok(), ..BreakpointSettings::default() }
}

/// Returns `settings` with a message.
fn with_message(settings: BreakpointSettings) -> BreakpointSettings {
    let action = BreakpointMessage::new("here".to_owned()).ok().map(|message| BreakpointAction { message, should_go_on: true });
    BreakpointSettings { action, ..settings }
}

/// Covers BREAKPOINT-101: the shape follows the message and the sign the first of condition, dependency and once hit.
#[test]
fn icon_when_a_breakpoint_has_settings_should_have_their_shape_and_the_first_sign() {
    // Arrange
    let plain = BreakpointSettings::default();
    let hits = BreakpointSettings { hit_condition: HitCondition::new(HitComparison::Equal, 5).ok(), ..plain.clone() };
    let waiting = BreakpointSettings { waits_for: Some(BreakpointId::new(7)), is_disabled_once_hit: true, ..plain.clone() };
    let once = BreakpointSettings { is_disabled_once_hit: true, ..plain.clone() };
    let all = BreakpointSettings { waits_for: waiting.waits_for, ..with_message(with_expression()) };
    let cases = [
        (plain.clone(), GlyphState::Enabled, "breakpoint"),
        (plain.clone(), GlyphState::Disabled, "breakpoint-disabled"),
        (plain.clone(), GlyphState::NotBound, "breakpoint-not-bound"),
        (with_expression(), GlyphState::Enabled, "breakpoint-conditional"),
        (hits, GlyphState::Disabled, "breakpoint-conditional-disabled"),
        (waiting, GlyphState::Enabled, "breakpoint-dependent"),
        (once, GlyphState::Enabled, "breakpoint-temporary"),
        (with_message(plain), GlyphState::Enabled, "tracepoint"),
        (all.clone(), GlyphState::Enabled, "tracepoint-conditional"),
        (all.clone(), GlyphState::Disabled, "tracepoint-conditional-disabled"),
        (all, GlyphState::NotBound, "tracepoint-not-bound"),
        (with_expression(), GlyphState::NotBound, "breakpoint-not-bound"),
    ];

    // Act
    let icons = cases.clone().map(|(settings, state, _)| BreakpointGlyph::of(&settings, state).icon());

    // Assert
    assert_eq!(icons, cases.map(|(_, _, expected)| expected));
}

/// Covers BREAKPOINT-101: every glyph has an icon of its own that was drawn.
#[test]
fn all_when_their_icons_are_looked_up_should_each_have_a_drawing() {
    // Arrange
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/icons/source");

    // Act
    let icons: BTreeSet<&'static str> = BreakpointGlyph::all().map(BreakpointGlyph::icon).collect();

    // Assert
    assert_eq!(icons.len(), BreakpointGlyph::all().count(), "no two glyphs share an icon");
    let missing: Vec<_> = icons.into_iter().filter(|icon| !folder.join(format!("{icon}.pcraft")).is_file()).collect();
    assert_eq!(missing, Vec::<&str>::new());
}
