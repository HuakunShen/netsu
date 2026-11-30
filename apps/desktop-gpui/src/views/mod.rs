//! The pages of the window (Run, Host, History, Settings) and the building blocks they
//! share: cards, page headers, stat tiles, form fields and empty states. Sizes are in rems
//! so zoom scales the whole interface.

pub mod chart;
pub mod gauge;
pub mod history;
pub mod host_panel;
pub mod logo;
pub mod run_panel;

use gpui_kit::component::empty::{Empty, EmptyDescription, EmptyHeader, EmptyTitle};
use gpui_kit::component::input::InputState;
use gpui_kit::component::{h_flex, v_flex, ActiveTheme as _};
use gpui_kit::*;

/// A bordered surface with a heading row and a padded body.
pub fn card(title: impl Into<SharedString>, body: impl IntoElement, cx: &App) -> Div {
    let colors = cx.theme().colors;
    v_flex()
        .w_full()
        .rounded(cx.theme().radius_lg)
        .border_1()
        // A softer edge and a light shadow give the translucent surface its glass rim.
        .border_color(colors.border.opacity(0.6))
        .shadow_sm()
        // Cards use the opaque popover colour at most of its strength, so text stays
        // readable over the frosted window; the window itself stays see-through.
        .bg(colors.popover.opacity(0.85))
        .child(
            div()
                .px_4()
                .py_3()
                .border_b_1()
                .border_color(colors.border)
                .text_size(rems(0.9375))
                .font_weight(FontWeight::SEMIBOLD)
                .child(title.into()),
        )
        .child(div().p_4().child(body))
}

/// The title and one-line subtitle at the top of a page.
pub fn page_header(title: &str, subtitle: &str, cx: &App) -> Div {
    v_flex()
        .gap_1()
        .child(
            div()
                .text_size(rems(1.5))
                .font_weight(FontWeight::SEMIBOLD)
                .child(title.to_string()),
        )
        .child(muted(subtitle.to_string(), cx))
}

/// A small tile with a muted label over a value, for live numbers.
pub fn stat(label: &str, value: impl Into<SharedString>, cx: &App) -> Div {
    let colors = cx.theme().colors;
    v_flex()
        .flex_1()
        .min_w_0()
        .gap_1()
        .p_3()
        .rounded(cx.theme().radius)
        .border_1()
        .border_color(colors.border)
        .child(
            div()
                .text_size(rems(0.75))
                .text_color(colors.muted_foreground)
                .child(label.to_string()),
        )
        .child(
            div()
                .text_size(rems(1.125))
                .font_weight(FontWeight::SEMIBOLD)
                .child(value.into()),
        )
}

/// A form field: a small muted label over the control.
pub fn field(label: impl Into<SharedString>, control: impl IntoElement, cx: &App) -> Div {
    v_flex()
        .gap_1p5()
        .child(
            div()
                .text_size(rems(0.8125))
                .text_color(cx.theme().colors.muted_foreground)
                .child(label.into()),
        )
        .child(control)
}

/// A muted line of explanatory text.
pub fn muted(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_size(rems(0.8125))
        .text_color(cx.theme().colors.muted_foreground)
        .child(text.into())
}

/// The large live-rate number.
pub fn big_number(text: impl Into<SharedString>) -> Div {
    div()
        .text_size(rems(2.25))
        .font_weight(FontWeight::SEMIBOLD)
        .child(text.into())
}

/// A `label  value` row of a summary.
pub fn summary_line(label: &str, value: &str, cx: &App) -> Div {
    h_flex()
        .gap_3()
        .text_size(rems(0.875))
        .child(
            div()
                .w(rems(9.0))
                .flex_none()
                .text_color(cx.theme().colors.muted_foreground)
                .child(label.to_string()),
        )
        .child(div().min_w_0().child(value.to_string()))
}

/// A centred placeholder for a page with nothing to show yet.
pub fn empty_state(title: &str, description: &str, cx: &App) -> impl IntoElement {
    let _ = cx;
    Empty::new().header(
        EmptyHeader::new()
            .title(EmptyTitle::new().child(title.to_string()))
            .description(EmptyDescription::new().child(description.to_string())),
    )
}

/// A single-line text input holding `value`.
pub fn new_input(
    placeholder: &'static str,
    value: &str,
    window: &mut Window,
    cx: &mut App,
) -> Entity<InputState> {
    let value = value.to_string();
    cx.new(|cx| {
        let mut state = InputState::new(window, cx).placeholder(placeholder);
        state.set_value(value, window, cx);
        state
    })
}

/// The current text of an input.
pub fn value_of(state: &Entity<InputState>, cx: &App) -> String {
    state.read(cx).value().to_string()
}
