//! The live throughput chart: an area chart over `present::chart_points`.

use gpui_kit::component::chart::AreaChart;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::*;
use netsu::control::Interval;

use crate::present::{chart_points, ChartPoint};

const HEIGHT: f32 = 170.0;

/// x = seconds, y = Mbit/s. `id` must differ between the charts on one screen, because
/// the kit keys hover state and path caches by it.
pub fn throughput_chart(id: &'static str, intervals: &[Interval], cx: &App) -> impl IntoElement {
    let points = chart_points(intervals);
    let stroke = cx.theme().colors.chart_1;
    let body = if points.is_empty() {
        div().into_any_element()
    } else {
        // Label roughly eight x ticks however long the run is.
        let tick_margin = (points.len() / 8).max(1);
        AreaChart::new(points)
            .id(id)
            .x(|point: &ChartPoint| format!("{:.0}s", point.seconds))
            .y(|point: &ChartPoint| point.mbps)
            .stroke(stroke)
            .fill(stroke.opacity(0.2))
            .linear()
            .tick_margin(tick_margin)
            .y_axis(true)
            .y_tick_format(|value| format!("{value:.0}"))
            .tooltip_value(|_, _, value| format!("{value:.2} Mbit/s").into())
            .into_any_element()
    };
    div().w_full().h(px(HEIGHT)).child(body)
}
