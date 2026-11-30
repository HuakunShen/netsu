//! The Host page: starts a netsu test server here, shows how another machine reaches it,
//! and shows the incoming test live.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::{h_flex, v_flex, Sizable as _};
use gpui_kit::*;
use netsu::control::{HostPhase, TransportKind};

use crate::form::{host_transports, HostForm};
use crate::present::{current_mbps, gauge_max_mbps, host_headline, host_test_line};
use crate::store::{SessionStore, StoreEvent};
use crate::views::chart::throughput_chart;
use crate::views::gauge::speedometer;
use crate::views::{
    big_number, card, empty_state, field, muted, new_input, summary_line, value_of,
};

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

        let kinds: Vec<TransportKind> = host_transports(&snapshot.transports);
        let selected = kinds
            .iter()
            .position(|kind| *kind == self.transport)
            .unwrap_or(0);
        let choices = kinds.clone();
        let transport = TabBar::new("host-transport")
            .segmented()
            .small()
            .selected_index(selected)
            .on_click(cx.listener(move |this, index: &usize, _, cx| {
                if let Some(kind) = choices.get(*index) {
                    this.transport = *kind;
                    cx.notify();
                }
            }))
            .children(kinds.iter().map(|kind| Tab::new().label(kind.as_str())));

        let mut config = v_flex().gap_4().child(field("Transport", transport, cx));
        if form.shows_port() {
            config = config.child(field("Port", Input::new(&self.port), cx));
        }
        if form.shows_signal_url() {
            config = config.child(field("Signal URL", Input::new(&self.signal_url), cx));
        }
        let action = if snapshot.host.is_some() {
            let store = self.store.clone();
            Button::new("host-stop")
                .label("Stop hosting")
                .danger()
                .w_full()
                .on_click(move |_, _, cx| store.update(cx, |store, cx| store.stop_host(cx)))
                .into_any_element()
        } else {
            Button::new("host-start")
                .label("Start hosting")
                .primary()
                .w_full()
                .on_click(cx.listener(|this, _, _, cx| this.start(cx)))
                .into_any_element()
        };
        config = config.child(action);

        let live: AnyElement = match &snapshot.host {
            None => {
                let message = snapshot
                    .host_stop_reason
                    .as_ref()
                    .map(|reason| format!("Stopped: {reason}"))
                    .unwrap_or_else(|| "Another machine can run a test against this one.".into());
                card("Hosting", empty_state("Not hosting", &message, cx), cx).into_any_element()
            }
            Some(host) => {
                let phase = match host.phase {
                    HostPhase::Starting => "Starting",
                    HostPhase::Listening => "Listening",
                };
                let mut connection = v_flex().gap_2().child(summary_line("Status", phase, cx));
                if let Some(info) = &host.info {
                    if !info.addresses.is_empty() {
                        connection = connection.child(summary_line(
                            "Addresses",
                            &info.addresses.join(", "),
                            cx,
                        ));
                    }
                    if let Some(code) = &info.code {
                        connection = connection.child(summary_line("Code", code, cx));
                    }
                    if let Some(ticket) = &info.ticket {
                        connection = connection.child(summary_line("Ticket", ticket, cx));
                    }
                    let command = info.client_command.clone();
                    connection = connection
                        .child(summary_line("Run on the other machine", &command, cx))
                        .child(
                            h_flex().pt_1().child(
                                Button::new("host-copy")
                                    .label("Copy command")
                                    .ghost()
                                    .on_click(move |_, _, cx| {
                                        cx.write_to_clipboard(ClipboardItem::new_string(
                                            command.clone(),
                                        ))
                                    }),
                            ),
                        );
                }
                let mut body = v_flex()
                    .gap_5()
                    .child(connection)
                    .child(
                        h_flex()
                            .gap_6()
                            .items_center()
                            .flex_wrap()
                            .child(div().w(rems(13.0)).flex_none().child(speedometer(
                                "host-gauge",
                                current_mbps(&host.intervals),
                                gauge_max_mbps(&host.intervals),
                                cx,
                            )))
                            .child(
                                v_flex()
                                    .gap_2()
                                    .flex_1()
                                    .min_w(rems(12.0))
                                    .child(big_number(host_headline(&host.intervals)))
                                    .child(muted("Incoming test", cx)),
                            ),
                    )
                    .child(throughput_chart("host-chart", &host.intervals, cx));
                if let Some(test) = &host.last_test {
                    body = body.child(summary_line("Last test", &host_test_line(test), cx));
                }
                card("Hosting", body, cx).into_any_element()
            }
        };

        h_flex()
            .gap_4()
            .items_start()
            .child(
                div()
                    .w(rems(22.0))
                    .flex_none()
                    .child(card("Host setup", config, cx)),
            )
            .child(div().flex_1().min_w_0().child(live))
    }
}
