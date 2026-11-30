//! The title bar logo: the speedometer dial drawn in the current theme colours, on a
//! transparent background. It is drawn rather than shipped as an image, so it follows
//! light and dark themes. The app icon (`assets/netsu-app-icon-1024.png`) is separate.

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::*;

use super::gauge::{arc_path, point_on};

/// Dial geometry as fractions of the square size, matching the SVG design: a 270-degree
/// track from 135 to 405 degrees, the value arc at 75 percent, and a needle to match.
const START_DEG: f32 = 135.0;
const SWEEP_DEG: f32 = 270.0;
const VALUE_FRACTION: f32 = 0.75;

pub fn logo(size: Pixels, cx: &App) -> impl IntoElement {
    let track = cx.theme().colors.border;
    let fill = cx.theme().colors.chart_1;
    let needle = cx.theme().colors.foreground;

    canvas(
        |bounds, _window, _cx| bounds,
        move |bounds, _, window, _cx| {
            let s = bounds.size.width.min(bounds.size.height);
            let stroke = s * 0.13;
            let radius = s * 0.34;
            // Raised to match the app icon, where the dial sits 24 of 512 units higher.
            let center = point(
                bounds.origin.x + bounds.size.width / 2.0,
                bounds.origin.y + s * 0.55,
            );
            if let Some(path) = arc_path(center, radius, START_DEG, SWEEP_DEG, stroke) {
                window.paint_path(path, track);
            }
            if let Some(path) = arc_path(
                center,
                radius,
                START_DEG,
                SWEEP_DEG * VALUE_FRACTION,
                stroke,
            ) {
                window.paint_path(path, fill);
            }
            let tip_deg = START_DEG + SWEEP_DEG * VALUE_FRACTION;
            let tip = point_on(center, radius * 0.9, tip_deg);
            if let Some(path) = line_path(center, tip, s * 0.07) {
                window.paint_path(path, needle);
            }
            let hub = s * 0.12;
            window.paint_quad(fill_quad(center, hub, needle));
        },
    )
    .w(size)
    .h(size)
    .flex_none()
}

/// A straight stroke from `from` to `to`, `width` thick.
fn line_path(from: Point<Pixels>, to: Point<Pixels>, width: Pixels) -> Option<Path<Pixels>> {
    let mut builder = PathBuilder::stroke(width);
    builder.move_to(from);
    builder.line_to(to);
    builder.build().ok()
}

/// A filled circle as a rounded quad with its corner radius equal to half its size.
fn fill_quad(center: Point<Pixels>, radius: Pixels, color: Hsla) -> PaintQuad {
    let bounds = Bounds::new(
        point(center.x - radius, center.y - radius),
        size(radius * 2.0, radius * 2.0),
    );
    quad(
        bounds,
        Corners::all(radius),
        color,
        Edges::default(),
        transparent_black(),
        BorderStyle::default(),
    )
}
