//! The Host panel: starts a netsu test server on this machine, shows how another machine
//! reaches it, and charts the incoming test.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::group_box::GroupBox;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::{h_flex, v_flex, Selectable as _};
use gpui_kit::*;
use netsu::control::{HostPhase, TransportKind};

use crate::form::{host_transports, HostForm};
use crate::present::{current_mbps, gauge_max_mbps, host_headline, host_test_line};
use crate::store::{SessionStore, StoreEvent};
use crate::views::chart::throughput_chart;
use crate::views::gauge::speedometer;
use crate::views::{big_number, field, muted, new_input, summary_line, value_of};

pub struct HostPanel {
    store: Entity<SessionStore>,
    transport: TransportKind,
    port: Entity<InputState>,
    signal_url: Entity<InputState>,
    _subscription: Subscription,
}

impl HostPanel {
    pub fn new(store: Entity<SessionStore>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let defaults = HostForm::default();
        let subscription = cx.subscribe(&store, |_, _, _: &StoreEvent, cx| cx.notify());
        Self {
            store,
            transport: defaults.transport,
            port: new_input("5201", &defaults.port, window, cx),
            signal_url: new_input("default", &defaults.signal_url, window, cx),
            _subscription: subscription,
        }
    }

    fn form(&self, cx: &App) -> HostForm {
        HostForm {
            transport: self.transport,
            port: value_of(&self.port, cx),
            signal_url: value_of(&self.signal_url, cx),
        }
    }

    fn start(&mut self, cx: &mut Context<Self>) {
        let outcome = self.form(cx).to_spec();
        let store = self.store.clone();
        match outcome {
            Ok(spec) => store.update(cx, |store, cx| store.start_host(spec, cx)),
            Err(message) => store.update(cx, |store, cx| store.set_error(message, cx)),
        }
    }
}

impl Render for HostPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let snapshot = self.store.read(cx).snapshot.clone();
        let form = self.form(cx);

        let transport_buttons: Vec<_> = host_transports(&snapshot.transports)
            .into_iter()
            .map(|kind| {
                Button::new(kind.as_str())
                    .label(kind.as_str())
                    .selected(kind == self.transport)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.transport = kind;
                        cx.notify();
                    }))
            })
            .collect();

        let mut controls = v_flex().gap_3().child(field(
            "Transport",
            h_flex().gap_2().flex_wrap().children(transport_buttons),
            cx,
        ));
        if form.shows_port() {
            controls = controls.child(field("Port", Input::new(&self.port), cx));
        }
        if form.shows_signal_url() {
            controls = controls.child(field("Signal URL", Input::new(&self.signal_url), cx));
        }
        let action = if snapshot.host.is_some() {
            let store = self.store.clone();
            Button::new("host-stop")
                .label("Stop")
                .danger()
                .on_click(move |_, _, cx| store.update(cx, |store, cx| store.stop_host(cx)))
                .into_any_element()
        } else {
            Button::new("host-start")
                .label("Start hosting")
                .primary()
                .on_click(cx.listener(|this, _, _, cx| this.start(cx)))
                .into_any_element()
        };
        controls = controls.child(h_flex().child(action));

        let body: AnyElement = match &snapshot.host {
            None => {
                let stopped = snapshot
                    .host_stop_reason
                    .as_ref()
                    .map(|reason| format!("Stopped: {reason}"))
                    .unwrap_or_else(|| {
                        "Start hosting so another machine can run a test here.".into()
                    });
                muted(stopped, cx).into_any_element()
            }
            Some(host) => {
                let phase = match host.phase {
                    HostPhase::Starting => "Starting",
                    HostPhase::Listening => "Listening",
                };
                let mut lines = v_flex().gap_1().child(summary_line("Status", phase, cx));
                if let Some(info) = &host.info {
                    if !info.addresses.is_empty() {
                        lines =
                            lines.child(summary_line("Addresses", &info.addresses.join(", "), cx));
                    }
                    if let Some(code) = &info.code {
                        lines = lines.child(summary_line("Code", code, cx));
                    }
                    if let Some(ticket) = &info.ticket {
                        lines = lines.child(summary_line("Ticket", ticket, cx));
                    }
                    let command = info.client_command.clone();
                    lines = lines
                        .child(summary_line(
                            "Run on the other machine",
                            &info.client_command,
                            cx,
                        ))
                        .child(Button::new("host-copy").label("Copy command").on_click(
                            move |_, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(command.clone()))
                            },
                        ));
                }
                let mut panel = v_flex()
                    .gap_2()
                    .child(lines)
                    .child(big_number(host_headline(&host.intervals)))
                    .child(speedometer(
                        "host-gauge",
                        current_mbps(&host.intervals),
                        gauge_max_mbps(&host.intervals),
                        cx,
                    ))
                    .child(throughput_chart("host-chart", &host.intervals, cx));
                if let Some(test) = &host.last_test {
                    panel = panel.child(summary_line("Last test", &host_test_line(test), cx));
                }
                panel.into_any_element()
            }
        };

        GroupBox::new()
            .id("host")
            .title("Host a test")
            .child(v_flex().gap_4().child(controls).child(body))
    }
}
