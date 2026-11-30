//! The Run panel: the client-test form, the live rate and chart while a test runs, and
//! the summary of the newest finished test.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::group_box::GroupBox;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::progress::Progress;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{h_flex, v_flex, Selectable as _};
use gpui_kit::*;
use netsu::control::{RunOutcome, TransportKind};

use crate::form::RunForm;
use crate::present::{
    current_mbps, gauge_max_mbps, history_row, run_headline, run_progress_percent, summary_rows,
};
use crate::store::{SessionStore, StoreEvent};
use crate::views::chart::throughput_chart;
use crate::views::gauge::speedometer;
use crate::views::{big_number, field, muted, new_input, summary_line, value_of};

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
    _subscription: Subscription,
}

impl RunPanel {
    pub fn new(store: Entity<SessionStore>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let defaults = RunForm::default();
        let subscription = cx.subscribe(&store, |_, _, _: &StoreEvent, cx| cx.notify());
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

    fn start(&mut self, cx: &mut Context<Self>) {
        let outcome = self.form(cx).to_spec();
        let store = self.store.clone();
        match outcome {
            Ok(spec) => store.update(cx, |store, cx| store.start_run(spec, cx)),
            Err(message) => store.update(cx, |store, cx| store.set_error(message, cx)),
        }
    }
}

impl Render for RunPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let snapshot = self.store.read(cx).snapshot.clone();
        let form = self.form(cx);

        let transport_buttons: Vec<_> = snapshot
            .transports
            .iter()
            .map(|&kind| {
                Button::new(kind.as_str())
                    .label(kind.as_str())
                    .selected(kind == self.transport)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.transport = kind;
                        cx.notify();
                    }))
            })
            .collect();

        let mut controls = v_flex()
            .gap_3()
            .child(field(
                "Transport",
                h_flex().gap_2().flex_wrap().children(transport_buttons),
                cx,
            ))
            .child(field(form.target_label(), Input::new(&self.target), cx));
        if form.shows_port() {
            controls = controls.child(field("Port", Input::new(&self.port), cx));
        }
        controls = controls.child(
            h_flex()
                .gap_3()
                .child(
                    div()
                        .flex_1()
                        .child(field("Duration (s)", Input::new(&self.duration), cx)),
                )
                .child(div().flex_1().child(field(
                    "Parallel streams",
                    Input::new(&self.parallel),
                    cx,
                ))),
        );
        if form.shows_bandwidth() {
            controls = controls.child(field("Bandwidth", Input::new(&self.bandwidth), cx));
        }
        controls = controls.child(field("Block length", Input::new(&self.len), cx));
        if form.shows_signal_url() {
            controls = controls.child(field("Signal URL", Input::new(&self.signal_url), cx));
        }
        controls = controls.child(
            Switch::new("run-reverse")
                .checked(self.reverse)
                .label("Reverse: the other machine sends, this one receives")
                .on_change(cx.listener(|this, checked: &bool, _, cx| {
                    this.reverse = *checked;
                    cx.notify();
                })),
        );
        if let Some(note) = form.note() {
            controls = controls.child(muted(note, cx));
        }

        let action = match &snapshot.run {
            Some(_) => {
                let store = self.store.clone();
                Button::new("run-cancel")
                    .label("Cancel")
                    .danger()
                    .on_click(move |_, _, cx| store.update(cx, |store, cx| store.cancel_run(cx)))
                    .into_any_element()
            }
            None => Button::new("run-start")
                .label("Start")
                .primary()
                .on_click(cx.listener(|this, _, _, cx| this.start(cx)))
                .into_any_element(),
        };
        controls = controls.child(h_flex().child(action));

        let live: AnyElement = match &snapshot.run {
            Some(run) => v_flex()
                .gap_2()
                .child(big_number(run_headline(&snapshot)))
                .child(muted(
                    format!(
                        "{} to {} for {} s",
                        run.spec.transport, run.spec.target, run.spec.duration_secs
                    ),
                    cx,
                ))
                .child(
                    Progress::new("run-progress")
                        .value(run_progress_percent(run))
                        .accessibility_label("Test progress"),
                )
                .child(speedometer(
                    "run-gauge",
                    current_mbps(&run.intervals),
                    gauge_max_mbps(&run.intervals),
                    cx,
                ))
                .child(throughput_chart("run-chart", &run.intervals, cx))
                .into_any_element(),
            None => match snapshot.history.first() {
                None => muted("Results appear here after a test.", cx).into_any_element(),
                Some(record) => match &record.outcome {
                    RunOutcome::Finished { summary } => v_flex()
                        .gap_1()
                        .children(
                            summary_rows(summary)
                                .into_iter()
                                .map(|(label, value)| summary_line(&label, &value, cx)),
                        )
                        .into_any_element(),
                    RunOutcome::Failed { .. } => {
                        muted(history_row(record).outcome, cx).into_any_element()
                    }
                },
            },
        };

        GroupBox::new()
            .id("run")
            .title("Run a test")
            .child(v_flex().gap_4().child(controls).child(live))
    }
}
