//! The root view: the custom title bar (logo, name, theme choice), the zoom controls, the
//! session store's error line, and the three areas (Run, Host, History). Each child holds
//! its own entity handles and re-renders on `StoreEvent::Changed`; this view lays them out.

use std::path::PathBuf;
use std::sync::Arc;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::theme::{Theme, ThemeMode};
use gpui_kit::component::{h_flex, v_flex, ActiveTheme as _, Selectable as _, TitleBar};
use gpui_kit::*;

use crate::assets;
use crate::settings::{self, Settings, ThemeSetting};
use crate::store::{SessionStore, StoreEvent};
use crate::views::history::HistoryView;
use crate::views::host_panel::HostPanel;
use crate::views::run_panel::RunPanel;
use crate::{ZoomIn, ZoomOut, ZoomReset};

/// Zoom levels as multiples of the 16 px base rem. Every size in the app is in rems, so
/// the whole interface scales together.
const ZOOM_STEPS: [f32; 8] = [0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0];
const DEFAULT_ZOOM: usize = 2;
const BASE_REM_PX: f32 = 16.0;

pub struct AppState {
    store: Entity<SessionStore>,
    run: Entity<RunPanel>,
    host: Entity<HostPanel>,
    history: Entity<HistoryView>,
    zoom: usize,
    logo: Arc<Image>,
    theme: ThemeSetting,
    /// Where the settings are saved; `None` when the platform has no config directory,
    /// in which case the choice lasts only for this run.
    settings_path: Option<PathBuf>,
    /// Keeps the root focused so the zoom shortcuts reach this view. GPUI only
    /// dispatches actions along the focused element's path.
    focus: FocusHandle,
    _subscription: Subscription,
    _appearance: Subscription,
}

impl AppState {
    pub fn new(store: Entity<SessionStore>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let subscription = cx.subscribe(&store, |_, _, _: &StoreEvent, cx| cx.notify());
        // While the setting is System, a change in the OS appearance re-applies the theme.
        let appearance = cx.observe_window_appearance(window, |this, window, cx| {
            if this.theme == ThemeSetting::System {
                Theme::sync_system_appearance(Some(window), cx);
            }
        });
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let settings_path = settings::current_settings_path();
        let saved = settings_path
            .as_deref()
            .map(settings::load)
            .unwrap_or_default();
        apply_theme(saved.theme, window, cx);
        let run = cx.new(|cx| RunPanel::new(store.clone(), window, cx));
        let host = cx.new(|cx| HostPanel::new(store.clone(), window, cx));
        let history = cx.new(|cx| HistoryView::new(store.clone(), cx));
        Self {
            store,
            run,
            host,
            history,
            zoom: DEFAULT_ZOOM,
            logo: assets::logo(),
            theme: saved.theme,
            settings_path,
            focus,
            _subscription: subscription,
            _appearance: appearance,
        }
    }

    fn set_zoom(&mut self, level: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.zoom = level.min(ZOOM_STEPS.len() - 1);
        window.set_rem_size(px(BASE_REM_PX * ZOOM_STEPS[self.zoom]));
        cx.notify();
    }

    fn set_theme(&mut self, theme: ThemeSetting, window: &mut Window, cx: &mut Context<Self>) {
        self.theme = theme;
        apply_theme(theme, window, cx);
        if let Some(path) = &self.settings_path {
            // A failed save keeps the choice for this run; the next start falls back.
            if let Err(error) = settings::save(path, Settings { theme }) {
                eprintln!("netsu-gpui: could not save settings: {error}");
            }
        }
        cx.notify();
    }

    /// One of the three theme choices in the title bar, selected when it is current.
    fn theme_choice(
        &self,
        theme: ThemeSetting,
        label: &'static str,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        Button::new(label)
            .label(label)
            .ghost()
            .selected(self.theme == theme)
            .on_click(cx.listener(move |this, _, window, cx| this.set_theme(theme, window, cx)))
    }
}

/// Applies a theme choice to every window. `System` reads the OS appearance now and on
/// every later change (see the observer in `AppState::new`).
fn apply_theme(theme: ThemeSetting, window: &mut Window, cx: &mut App) {
    match theme {
        ThemeSetting::System => Theme::sync_system_appearance(Some(window), cx),
        ThemeSetting::Light => Theme::change(ThemeMode::Light, Some(window), cx),
        ThemeSetting::Dark => Theme::change(ThemeMode::Dark, Some(window), cx),
    }
}

impl Render for AppState {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (version, error) = {
            let state = self.store.read(cx);
            (state.snapshot.version.clone(), state.last_error.clone())
        };
        let colors = cx.theme().colors;

        let title_bar = TitleBar::new().child(
            h_flex()
                .w_full()
                .justify_between()
                .items_center()
                .child(
                    h_flex()
                        .gap_2()
                        .items_center()
                        .child(img(self.logo.clone()).size(px(20.0)).flex_none())
                        .child(div().font_weight(FontWeight::SEMIBOLD).child("netsu"))
                        .child(
                            div()
                                .text_xs()
                                .text_color(colors.muted_foreground)
                                .child(format!("v{version}")),
                        ),
                )
                .child(
                    h_flex()
                        .gap_1()
                        .items_center()
                        .pr_3()
                        .child(self.theme_choice(ThemeSetting::System, "System", cx))
                        .child(self.theme_choice(ThemeSetting::Light, "Light", cx))
                        .child(self.theme_choice(ThemeSetting::Dark, "Dark", cx)),
                ),
        );

        let mut body = v_flex().gap_4().p_6().child(self.header_row(cx));

        if let Some(message) = error {
            let store = self.store.clone();
            body = body.child(
                h_flex()
                    .justify_between()
                    .items_center()
                    .gap_3()
                    .p_3()
                    .rounded(rems(0.375))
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

        body = body
            .child(
                h_flex()
                    .gap_4()
                    .items_start()
                    .child(div().flex_1().min_w_0().child(self.run.clone()))
                    .child(div().flex_1().min_w_0().child(self.host.clone())),
            )
            .child(self.history.clone());

        v_flex()
            .size_full()
            .track_focus(&self.focus)
            .bg(colors.background)
            .text_color(colors.foreground)
            .on_action(
                cx.listener(|this, _: &ZoomIn, window, cx| {
                    this.set_zoom(this.zoom + 1, window, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &ZoomOut, window, cx| {
                this.set_zoom(this.zoom.saturating_sub(1), window, cx)
            }))
            .on_action(cx.listener(|this, _: &ZoomReset, window, cx| {
                this.set_zoom(DEFAULT_ZOOM, window, cx)
            }))
            .child(title_bar)
            .child(
                div()
                    .id("body")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(body),
            )
    }
}

impl AppState {
    /// The zoom level, shown at the top right of the page.
    fn header_row(&self, cx: &App) -> impl IntoElement {
        let colors = cx.theme().colors;
        h_flex().justify_end().items_center().child(
            div()
                .text_size(rems(0.75))
                .text_color(colors.muted_foreground)
                .child(format!("{:.0}%", ZOOM_STEPS[self.zoom] * 100.0)),
        )
    }
}
