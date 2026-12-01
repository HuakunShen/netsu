//! The Run page: the client-test form on the left; on the right, the live dial, progress
//! and chart while a test runs, or the last finished test.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::progress::Progress;
use gpui_kit::component::searchable_list::SearchableVec;
use gpui_kit::component::select::{Select, SelectEvent, SelectState};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::{h_flex, v_flex, Sizable as _};
use gpui_kit::*;
use netsu::control::{RunOutcome, TransportKind};
use netsu::format::format_bytes;

use std::path::PathBuf;

use crate::form::{AUTOMATIC_INTERFACE, RunForm, interface_choices, interface_name_from_label};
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
    /// The searchable list of known hosts (SSH aliases, then recent targets). Picking one
    /// fills the Host field; the field stays free-typed for anything else.
    host_pick: Entity<SelectState<SearchableVec<String>>>,
    /// The interface to run over, or empty for the OS's own route.
    interface: String,
    /// The network interfaces found when the page opened (Wi-Fi, Ethernet and so on).
    interface_pick: Entity<SelectState<SearchableVec<String>>>,
    settings_path: Option<PathBuf>,
    _subscription: Subscription,
    _pick_subscription: Subscription,
    _interface_subscription: Subscription,
}

/// The entries of the host picker: SSH aliases first, then recent targets not already listed.
fn host_choices(ssh: &[SshHost], recent: &[String]) -> Vec<String> {
    let mut choices: Vec<String> = Vec::new();
    for name in ssh
        .iter()
        .map(|host| host.alias.clone())
        .chain(recent.iter().cloned())
    {
        if !choices.contains(&name) {
            choices.push(name);
        }
    }
    choices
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
        let ssh_hosts = ssh_config::load_default();
        let choices = host_choices(&ssh_hosts, &recent_hosts);
        let host_pick = cx.new(|cx| {
            SelectState::new(SearchableVec::new(choices), None, window, cx).searchable(true)
        });
        let pick_subscription = cx.subscribe_in(
            &host_pick,
            window,
            |this, _, event: &SelectEvent<SearchableVec<String>>, window, cx| {
                if let SelectEvent::Confirm(Some(host)) = event {
                    this.choose_target(host.clone(), window, cx);
                }
            },
        );
        let interfaces = interface_choices(&netsu::control::interfaces());
        let interface_pick = cx.new(|cx| {
            SelectState::new(SearchableVec::new(interfaces), None, window, cx)
        });
        let interface_subscription = cx.subscribe_in(
            &interface_pick,
            window,
            |this, _, event: &SelectEvent<SearchableVec<String>>, _window, cx| {
                if let SelectEvent::Confirm(Some(label)) = event {
                    this.interface = interface_name_from_label(label);
                    cx.notify();
                }
            },
        );
        Self {
            store,
            transport: defaults.transport,
            reverse: defaults.reverse,
            interface: defaults.interface,
            interface_pick,
            _interface_subscription: interface_subscription,
            target: new_input("Host name or IP", &defaults.target, window, cx),
            port: new_input("5201", &defaults.port, window, cx),
            duration: new_input("10", &defaults.duration_secs, window, cx),
            parallel: new_input("1", &defaults.parallel, window, cx),
            bandwidth: new_input("for example 5M", &defaults.bandwidth, window, cx),
            len: new_input("for example 128K", &defaults.len, window, cx),
            signal_url: new_input("default", &defaults.signal_url, window, cx),
            ssh_hosts,
            recent_hosts,
            host_pick,
            settings_path,
            _subscription: subscription,
            _pick_subscription: pick_subscription,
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
            interface: self.interface.clone(),
        }
    }

    /// Remembers a target in memory and in the settings file, and adds it to the picker.
    fn remember_target(&mut self, target: &str, window: &mut Window, cx: &mut Context<Self>) {
        remember_recent(&mut self.recent_hosts, target);
        if let Some(path) = &self.settings_path {
            if let Err(error) = settings::update(path, |s| s.remember_host(target)) {
                eprintln!("netsu-gpui: could not save recent hosts: {error}");
            }
        }
        let choices = host_choices(&self.ssh_hosts, &self.recent_hosts);
        self.host_pick.update(cx, |state, cx| {
            state.set_items(SearchableVec::new(choices), window, cx)
        });
    }

    /// Puts a picked host into the target field.
    fn choose_target(&mut self, value: String, window: &mut Window, cx: &mut Context<Self>) {
        self.target
            .update(cx, |state, cx| state.set_value(value, window, cx));
    }

    fn start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let outcome = self.form(cx).to_spec();
        let store = self.store.clone();
        match outcome {
            Ok(spec) => {
                self.remember_target(&spec.target, window, cx);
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
            .large()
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
                v_flex().gap_2().child(Input::new(&self.target)).child(
                    Select::new(&self.host_pick)
                        .placeholder("Search ~/.ssh/config or recent hosts")
                        .search_placeholder("Type to filter")
                        .w_full(),
                ),
                cx,
            ));
        if form.shows_interface() {
            config = config.child(field(
                "Network interface",
                Select::new(&self.interface_pick)
                    .placeholder(AUTOMATIC_INTERFACE)
                    .w_full(),
                cx,
            ));
        }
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
                .on_click(cx.listener(|this, _, window, cx| this.start(window, cx)))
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
                                            "{} to {}{}, {} s",
                                            run.spec.transport,
                                            run.spec.target,
                                            run.spec
                                                .interface
                                                .as_deref()
                                                .map(|name| format!(" via {name}"))
                                                .unwrap_or_default(),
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
