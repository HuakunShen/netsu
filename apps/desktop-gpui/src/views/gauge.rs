//! A speedometer dial: a 270-degree track with a value arc and the current rate in the
//! middle. Drawn with GPUI's `canvas` element, which hands us a `Window` to paint paths
//! into; the arcs come from `PathBuilder`, so the dial stays crisp at any scale.

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::*;

/// Dial geometry in degrees, measured clockwise from +x in screen space (y points
/// down). The gap is at the bottom: the dial starts at 135 degrees (lower left) and
/// sweeps through the top to 405 degrees (lower right).
const START_DEG: f32 = 135.0;
const SWEEP_DEG: f32 = 270.0;
const STROKE_PX: f32 = 14.0;
const HEIGHT: f32 = 180.0;

/// A dial showing `value_mbps` on a scale running from 0 to `max_mbps`.
pub fn speedometer(id: &'static str, value_mbps: f64, max_mbps: f64, cx: &App) -> impl IntoElement {
    let fraction = if max_mbps > 0.0 {
        (value_mbps / max_mbps).clamp(0.0, 1.0) as f32
    } else {
        0.0
    };
    let track = cx.theme().colors.border;
    let fill = cx.theme().colors.chart_1;
    let text_color = cx.theme().colors.foreground;
    let label = format!("{value_mbps:.1}");

    let dial = canvas(
        |bounds, _window, _cx| bounds,
        move |bounds, _, window, _cx| {
            let radius_px = (bounds.size.width.min(bounds.size.height) / 2.0) - px(STROKE_PX);
            let center = point(
                bounds.origin.x + bounds.size.width / 2.0,
                bounds.origin.y + bounds.size.height / 2.0,
            );
            if let Some(path) = arc_path(center, radius_px, START_DEG, SWEEP_DEG, px(STROKE_PX)) {
                window.paint_path(path, track);
            }
            if fraction > 0.0 {
                if let Some(path) = arc_path(
                    center,
                    radius_px,
                    START_DEG,
                    SWEEP_DEG * fraction,
                    px(STROKE_PX),
                ) {
                    window.paint_path(path, fill);
                }
            }
        },
    )
    .absolute()
    .size_full();

    div()
        .id(id)
        .relative()
        .w_full()
        .h(px(HEIGHT))
        .child(dial)
        .child(
            div()
                .absolute()
                .inset_0()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .text_color(text_color)
                        .text_2xl()
                        .font_weight(FontWeight::BOLD)
                        .child(label),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().colors.muted_foreground)
                        .child("Mbit/s"),
                ),
        )
}

/// A stroked arc of `sweep_deg` starting at `start_deg`, centred on `center`. Zero
/// sweep has no geometry, so it returns `None`.
pub(crate) fn arc_path(
    center: Point<Pixels>,
    radius: Pixels,
    start_deg: f32,
    sweep_deg: f32,
    width: Pixels,
) -> Option<Path<Pixels>> {
    if sweep_deg <= 0.0 || radius <= px(0.0) {
        return None;
    }
    let start = point_on(center, radius, start_deg);
    let end = point_on(center, radius, start_deg + sweep_deg);
    let mut builder = PathBuilder::stroke(width);
    builder.move_to(start);
    // `sweep: true` is the positive-angle direction, clockwise on screen.
    builder.arc_to(point(radius, radius), px(0.0), sweep_deg > 180.0, true, end);
    builder.build().ok()
}

pub(crate) fn point_on(center: Point<Pixels>, radius: Pixels, degrees: f32) -> Point<Pixels> {
    let radians = degrees.to_radians();
    point(
        center.x + radius * radians.cos(),
        center.y + radius * radians.sin(),
    )
}
