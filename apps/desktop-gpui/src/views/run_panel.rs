//! The Run page: the client-test form on the left; on the right, the live dial, progress
//! and chart while a test runs, or the last finished test.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::progress::Progress;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::{h_flex, v_flex, Sizable as _};
use gpui_kit::*;
use netsu::control::{RunOutcome, TransportKind};
use netsu::format::format_bytes;

use std::path::PathBuf;

use crate::form::RunForm;
use crate::present::{
    current_mbps, gauge_max_mbps, history_row, run_headline, run_progress_percent, summary_rows,
};
use crate::settings::{self, remember_recent};
use crate::ssh_config::{self, SshHost};
use crate::store::{SessionStore, StoreEvent};
use crate::views::chart::throughput_chart;
use crate::views::gauge::speedometer;
use crate::views::{
    big_number, card, empty_state, field, muted, new_input, stat, summary_line, value_of,
};

pub struct RunPanel {
    store: Entity<SessionStore>,
    transport: TransportKind,
    reverse: bool,
    target: Entity<InputState>,
    port: Entity<InputState>,
    duration: Entity<InputState>,
    parallel: Entity<InputState>,
    bandwidth: Entity<InputState>,
    len: Entity<InputState>,
    signal_url: Entity<InputState>,
    /// Concrete hosts from ~/.ssh/config, read once when the page opens.
    ssh_hosts: Vec<SshHost>,
    /// Targets the user ran recently, newest first; shared with the settings file.
    recent_hosts: Vec<String>,
    settings_path: Option<PathBuf>,
    _subscription: Subscription,
}

impl RunPanel {
    pub fn new(store: Entity<SessionStore>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let defaults = RunForm::default();
        let subscription = cx.subscribe(&store, |_, _, _: &StoreEvent, cx| cx.notify());
        let settings_path = settings::current_settings_path();
        let recent_hosts = settings_path
            .as_deref()
            .map(settings::load)
            .unwrap_or_default()
            .recent_hosts;
        Self {
            store,
            transport: defaults.transport,
            reverse: defaults.reverse,
            target: new_input("Host name or IP", &defaults.target, window, cx),
            port: new_input("5201", &defaults.port, window, cx),
            duration: new_input("10", &defaults.duration_secs, window, cx),
            parallel: new_input("1", &defaults.parallel, window, cx),
            bandwidth: new_input("for example 5M", &defaults.bandwidth, window, cx),
            len: new_input("for example 128K", &defaults.len, window, cx),
            signal_url: new_input("default", &defaults.signal_url, window, cx),
            ssh_hosts: ssh_config::load_default(),
            recent_hosts,
            settings_path,
            _subscription: subscription,
        }
    }

    fn form(&self, cx: &App) -> RunForm {
        RunForm {
            transport: self.transport,
            target: value_of(&self.target, cx),
            port: value_of(&self.port, cx),
            duration_secs: value_of(&self.duration, cx),
            parallel: value_of(&self.parallel, cx),
            reverse: self.reverse,
            bandwidth: value_of(&self.bandwidth, cx),
            len: value_of(&self.len, cx),
            signal_url: value_of(&self.signal_url, cx),
        }
    }

    /// Remembers a target in memory and in the settings file.
    fn remember_target(&mut self, target: &str) {
        remember_recent(&mut self.recent_hosts, target);
        if let Some(path) = &self.settings_path {
            if let Err(error) = settings::update(path, |s| s.remember_host(target)) {
                eprintln!("netsu-gpui: could not save recent hosts: {error}");
            }
        }
    }

    /// Puts a picked host into the target field.
    fn choose_target(&mut self, value: String, window: &mut Window, cx: &mut Context<Self>) {
        self.target
            .update(cx, |state, cx| state.set_value(value, window, cx));
    }

    /// A labelled row of clickable host chips.
    fn chip_row(
        &self,
        label: &'static str,
        prefix: &'static str,
        values: Vec<String>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let chips: Vec<AnyElement> = values
            .into_iter()
            .enumerate()
            .map(|(index, value)| {
                let picked = value.clone();
                Button::new(SharedString::from(format!("{prefix}-{index}")))
                    .label(value)
                    .ghost()
                    .xsmall()
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.choose_target(picked.clone(), window, cx)
                    }))
                    .into_any_element()
            })
            .collect();
        v_flex()
            .gap_1()
            .child(muted(label, cx))
            .child(h_flex().flex_wrap().gap_1().children(chips))
            .into_any_element()
    }

    /// The picker under the Host field: SSH config aliases, then recent targets.
    fn target_suggestions(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut rows = Vec::new();
        let aliases: Vec<String> = self
            .ssh_hosts
            .iter()
            .take(12)
            .map(|host| host.alias.clone())
            .collect();
        if !aliases.is_empty() {
            rows.push(self.chip_row("From ~/.ssh/config", "ssh", aliases, cx));
        }
        let recent: Vec<String> = self.recent_hosts.iter().take(6).cloned().collect();
        if !recent.is_empty() {
            rows.push(self.chip_row("Recent", "recent", recent, cx));
        }
        rows
    }

    fn start(&mut self, cx: &mut Context<Self>) {
        let outcome = self.form(cx).to_spec();
        let store = self.store.clone();
        match outcome {
            Ok(spec) => {
                self.remember_target(&spec.target);
                store.update(cx, |store, cx| store.start_run(spec, cx))
            }
            Err(message) => store.update(cx, |store, cx| store.set_error(message, cx)),
        }
    }
}

impl Render for RunPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let snapshot = self.store.read(cx).snapshot.clone();
        let form = self.form(cx);
        let running = snapshot.run.is_some();

        // Transport choice: a segmented control over the transports this build offers.
        let kinds: Vec<TransportKind> = snapshot.transports.clone();
        let selected = kinds
            .iter()
            .position(|kind| *kind == self.transport)
            .unwrap_or(0);
        let choices = kinds.clone();
        let transport = TabBar::new("run-transport")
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

        let mut config = v_flex()
            .gap_4()
            .child(field("Transport", transport, cx))
            .child(field(
                form.target_label(),
                v_flex()
                    .gap_3()
                    .child(Input::new(&self.target))
                    .children(self.target_suggestions(cx)),
                cx,
            ));
        if form.shows_port() {
            config = config.child(field("Port", Input::new(&self.port), cx));
        }
        config = config.child(
            h_flex()
                .gap_3()
                .child(div().flex_1().min_w_0().child(field(
                    "Duration (s)",
                    Input::new(&self.duration),
                    cx,
                )))
                .child(div().flex_1().min_w_0().child(field(
                    "Parallel streams",
                    Input::new(&self.parallel),
                    cx,
                ))),
        );
        if form.shows_bandwidth() {
            config = config.child(field("Bandwidth", Input::new(&self.bandwidth), cx));
        }
        config = config.child(field("Block length", Input::new(&self.len), cx));
        if form.shows_signal_url() {
            config = config.child(field("Signal URL", Input::new(&self.signal_url), cx));
        }
        config = config.child(
            Switch::new("run-reverse")
                .checked(self.reverse)
                .label("Reverse direction")
                .on_change(cx.listener(|this, checked: &bool, _, cx| {
                    this.reverse = *checked;
                    cx.notify();
                })),
        );
        if let Some(note) = form.note() {
            config = config.child(muted(note, cx));
        }
        let action = if running {
            let store = self.store.clone();
            Button::new("run-cancel")
                .label("Cancel test")
                .danger()
                .w_full()
                .on_click(move |_, _, cx| store.update(cx, |store, cx| store.cancel_run(cx)))
                .into_any_element()
        } else {
            Button::new("run-start")
                .label("Start test")
                .primary()
                .w_full()
                .on_click(cx.listener(|this, _, _, cx| this.start(cx)))
                .into_any_element()
        };
        config = config.child(action);

        let live: AnyElement = match &snapshot.run {
            Some(run) => {
                let peak = run
                    .intervals
                    .iter()
                    .map(|interval| interval.bits_per_second / 1_000_000.0)
                    .fold(0.0_f64, f64::max);
                let transferred: u64 = run.intervals.iter().map(|interval| interval.bytes).sum();
                let elapsed = run.intervals.last().map_or(0.0, |interval| interval.end);
                let body = v_flex()
                    .gap_5()
                    .child(
                        h_flex()
                            .gap_6()
                            .items_center()
                            .flex_wrap()
                            .child(
                                div()
                                    .w(rems(13.0))
                                    .flex_none()
                                    .child(speedometer(
                                        "run-gauge",
                                        current_mbps(&run.intervals),
                                        gauge_max_mbps(&run.intervals),
                                        cx,
                                    )),
                            )
                            .child(
                                v_flex()
                                    .gap_2()
                                    .flex_1()
                                    .min_w(rems(12.0))
                                    .child(big_number(run_headline(&snapshot)))
                                    .child(muted(
                                        format!(
                                            "{} to {}, {} s",
                                            run.spec.transport,
                                            run.spec.target,
                                            run.spec.duration_secs
                                        ),
                                        cx,
                                    )),
                            ),
                    )
                    .child(
                        Progress::new("run-progress")
                            .value(run_progress_percent(run))
                            .accessibility_label("Test progress"),
                    )
                    .child(
                        h_flex()
                            .gap_3()
                            .child(stat("Peak", format!("{peak:.1} Mbit/s"), cx))
                            .child(stat("Elapsed", format!("{elapsed:.1} s"), cx))
                            .child(stat("Transferred", format_bytes(transferred), cx)),
                    )
                    .child(throughput_chart("run-chart", &run.intervals, cx));
                card("Live", body, cx).into_any_element()
            }
            None => match snapshot.history.first() {
                Some(record) => match &record.outcome {
                    RunOutcome::Finished { summary } => card(
                        "Last test",
                        v_flex().gap_2().children(
                            summary_rows(summary)
                                .into_iter()
                                .map(|(label, value)| summary_line(&label, &value, cx)),
                        ),
                        cx,
                    )
                    .into_any_element(),
                    RunOutcome::Failed { .. } => card(
                        "Last test",
                        muted(history_row(record).outcome, cx),
                        cx,
                    )
                    .into_any_element(),
                },
                None => card(
                    "Live",
                    empty_state(
                        "No test running",
                        "Pick a transport and a target, then start a test. Live speed and the chart appear here.",
                        cx,
                    ),
                    cx,
                )
                .into_any_element(),
            },
        };

        h_flex()
            .gap_4()
            .items_start()
            .child(
                div()
                    .w(rems(22.0))
                    .flex_none()
                    .child(card("Test setup", config, cx)),
            )
            .child(div().flex_1().min_w_0().child(live))
    }
}
