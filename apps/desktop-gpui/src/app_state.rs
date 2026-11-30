//! The root view: owns the session store and the three areas (Run, Host, History), and
//! lays them out. Each child holds its own entity handles and re-renders on
//! `StoreEvent::Changed`; this view only adds the header and the dismissible error line.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{h_flex, v_flex, ActiveTheme as _};
use gpui_kit::*;

use crate::store::{SessionStore, StoreEvent};
use crate::views::history::HistoryView;
use crate::views::host_panel::HostPanel;
use crate::views::run_panel::RunPanel;

pub struct AppState {
    store: Entity<SessionStore>,
    run: Entity<RunPanel>,
    host: Entity<HostPanel>,
    history: Entity<HistoryView>,
    _subscription: Subscription,
}

impl AppState {
    pub fn new(store: Entity<SessionStore>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let subscription = cx.subscribe(&store, |_, _, _: &StoreEvent, cx| cx.notify());
        let run = cx.new(|cx| RunPanel::new(store.clone(), window, cx));
        let host = cx.new(|cx| HostPanel::new(store.clone(), window, cx));
        let history = cx.new(|cx| HistoryView::new(store.clone(), cx));
        Self {
            store,
            run,
            host,
            history,
            _subscription: subscription,
        }
    }
}

impl Render for AppState {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (version, error) = {
            let state = self.store.read(cx);
            (state.snapshot.version.clone(), state.last_error.clone())
        };
        let colors = cx.theme().colors;

        let mut root = v_flex()
            .size_full()
            .p_6()
            .gap_4()
            .bg(colors.background)
            .text_color(colors.foreground)
            .child(
                h_flex()
                    .justify_between()
                    .items_center()
                    .child(
                        div()
                            .text_size(px(24.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("netsu"),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(colors.muted_foreground)
                            .child(format!("version {version}")),
                    ),
            );

        if let Some(message) = error {
            let store = self.store.clone();
            root = root.child(
                h_flex()
                    .justify_between()
                    .items_center()
                    .gap_3()
                    .p_3()
                    .rounded(px(6.0))
                    .bg(colors.danger.opacity(0.12))
                    .child(div().text_color(colors.danger).child(message))
                    .child(
                        Button::new("dismiss-error")
                            .label("Dismiss")
                            .ghost()
                            .on_click(move |_, _, cx| {
                                store.update(cx, |store, cx| store.dismiss_error(cx))
                            }),
                    ),
            );
        }

        root.child(
            h_flex()
                .gap_4()
                .items_start()
                .child(div().flex_1().min_w_0().child(self.run.clone()))
                .child(div().flex_1().min_w_0().child(self.host.clone())),
        )
        .child(self.history.clone())
    }
}
