//! The line at the top, a trawl line with a knot for each step.

use std::f32::consts::TAU;

use rune_xfce::rune::{Color, El, LineCap, Shape, canvas};
use rune_xfce::{App, Build, Style};

/// The colour of the frontend, which is not the theme's.
const SONAR: u32 = 0x2ec4b6;
const MARGIN: f32 = 24.0;
const Y: f32 = 14.0;

/// `steps` knots, the ones before `at` tied, and the line drawn in up to `fill` of 1. The words
/// below it say the same, so it has none.
pub fn trawl<A: App>(b: &Build<'_, A>, steps: usize, at: usize, fill: f32) -> El {
    let fg = Style::of(b).fg;
    let accent = if b.look.high_contrast {
        fg
    } else {
        Color::srgb(SONAR)
    };
    let span = b.width - 2.0 * MARGIN;
    let line = |to: f32, color: Color, shape: Shape| {
        shape.line([MARGIN, Y], [MARGIN + to, Y], 3.0, LineCap::Butt, color)
    };
    let mut shape = line(span, fg.alpha(0.25), Shape::new());
    if fill > 0.0 {
        shape = line(span * fill.min(1.0), accent, shape);
    }
    let knot = |x: f32, r: f32, color: Color, shape: Shape| {
        shape.rounded_rect([x - r, Y - r, 2.0 * r, 2.0 * r], r, color)
    };
    for step in 0..steps {
        let x = MARGIN + step as f32 * span / (steps.max(2) - 1) as f32;
        shape = match step.cmp(&at) {
            std::cmp::Ordering::Less => knot(x, 4.0, accent, shape),
            std::cmp::Ordering::Equal => {
                let points = (0..=48).map(|n| {
                    let (sin, cos) = (n as f32 / 48.0 * TAU).sin_cos();
                    [x + 5.0 * cos, Y + 5.0 * sin]
                });
                shape.stroke(points.collect::<Vec<_>>(), 2.5, accent)
            }
            std::cmp::Ordering::Greater => knot(x, 3.2, fg.alpha(0.35), shape),
        };
    }
    canvas(shape).w_full().h(28.0).a11y_hidden()
}
