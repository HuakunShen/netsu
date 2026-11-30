//! The three areas of the window (Run, Host, History) and what they share.

pub mod chart;
pub mod gauge;
pub mod history;
pub mod host_panel;
pub mod logo;
pub mod run_panel;

use gpui_kit::component::input::InputState;
use gpui_kit::component::{v_flex, ActiveTheme as _};
use gpui_kit::*;

/// A form field: a small muted label over the control.
pub fn field(label: impl Into<SharedString>, control: impl IntoElement, cx: &App) -> Div {
    v_flex()
        .gap_1()
        .child(
            div()
                .text_size(px(12.0))
                .text_color(cx.theme().colors.muted_foreground)
                .child(label.into()),
        )
        .child(control)
}

/// A muted line of explanatory text.
pub fn muted(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_size(px(12.0))
        .text_color(cx.theme().colors.muted_foreground)
        .child(text.into())
}

/// The large live-rate number of a panel.
pub fn big_number(text: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(36.0))
        .font_weight(FontWeight::SEMIBOLD)
        .child(text.into())
}

/// A `label: value` line of a summary.
pub fn summary_line(label: &str, value: &str, cx: &App) -> Div {
    use gpui_kit::component::h_flex;
    h_flex()
        .gap_2()
        .text_size(px(13.0))
        .child(
            div()
                .w(px(130.0))
                .text_color(cx.theme().colors.muted_foreground)
                .child(label.to_string()),
        )
        .child(div().child(value.to_string()))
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
