//! The root view: the custom title bar, a sidebar for the four pages (Run, Host, History,
//! Settings), the page body, and a status bar that shows what the app is doing. Each page
//! holds its own entity handles and re-renders on `StoreEvent::Changed`.

use std::path::PathBuf;

use gpui_kit::assets::IconName;
use gpui_kit::component::alert::Alert;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::description_list::DescriptionList;
use gpui_kit::component::kbd::Kbd;
use gpui_kit::component::resizable::{h_resizable, resizable_panel};
use gpui_kit::component::sidebar::{Sidebar, SidebarGroup, SidebarMenu, SidebarMenuItem};
use gpui_kit::component::slider::{Slider, SliderEvent, SliderState};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::status_bar::StatusBar;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::theme::{Theme, ThemeMode};
use gpui_kit::component::{h_flex, v_flex, ActiveTheme as _, Icon, Sizable as _, TitleBar};
use gpui_kit::*;
use netsu::control::{HostPhase, Snapshot};

use crate::settings::{self, ThemeSetting};
use crate::store::{SessionStore, StoreEvent};
use crate::views::history::HistoryView;
use crate::views::host_panel::HostPanel;
use crate::views::logo::logo;
use crate::views::run_panel::RunPanel;
use crate::views::{card, muted, page_header};
use crate::{ZoomIn, ZoomOut, ZoomReset};

/// Zoom levels as multiples of the 16 px base rem. Every size in the app is in rems, so
/// the whole interface scales together.
const ZOOM_STEPS: [f32; 8] = [0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0];
const DEFAULT_ZOOM: usize = 2;
const BASE_REM_PX: f32 = 16.0;
/// Sidebar width in pixels: its default, the narrowest it can be dragged (icons only), the
/// widest, and the width below which it switches to icons only.
const SIDEBAR_DEFAULT: f32 = 256.0;
const SIDEBAR_MIN: f32 = 56.0;
const SIDEBAR_MAX: f32 = 320.0;
const SIDEBAR_COLLAPSE_BELOW: f32 = 170.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Run,
    Host,
    History,
    Settings,
}

impl Page {
    fn heading(self) -> (&'static str, &'static str) {
        match self {
            Page::Run => (
                "Run a test",
                "Measure the speed from this machine to another netsu or iperf3 server.",
            ),
            Page::Host => (
                "Host a test",
                "Let another machine run a test against this one.",
            ),
            Page::History => ("History", "Tests run from this app, newest first."),
            Page::Settings => ("Settings", "Appearance and text size."),
        }
    }
}

pub struct AppState {
    store: Entity<SessionStore>,
    run: Entity<RunPanel>,
    host: Entity<HostPanel>,
    history: Entity<HistoryView>,
    page: Page,
    zoom: usize,
    theme: ThemeSetting,
    glass: bool,
    /// How opaque the surfaces are while glass is on, from 0.2 to 1.0.
    surface_opacity: f32,
    /// The Settings slider for `surface_opacity`, in percent.
    opacity_slider: Entity<SliderState>,
    /// True while the sidebar is narrow enough to show icons only.
    sidebar_collapsed: bool,
    /// The sidebar's width in pixels, as last dragged.
    sidebar_width: Pixels,
    /// Where the settings are saved; `None` when the platform has no config directory,
    /// in which case the choice lasts only for this run.
    settings_path: Option<PathBuf>,
    /// Keeps the root focused so the zoom shortcuts reach this view. GPUI only
    /// dispatches actions along the focused element's path.
    focus: FocusHandle,
    _subscription: Subscription,
    _appearance: Subscription,
    _opacity: Subscription,
}

impl AppState {
    pub fn new(store: Entity<SessionStore>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let subscription = cx.subscribe(&store, |_, _, _: &StoreEvent, cx| cx.notify());
        // While the setting is System, a change in the OS appearance re-applies the theme.
        let appearance = cx.observe_window_appearance(window, |this, window, cx| {
            if this.theme == ThemeSetting::System {
                apply_look(
                    ThemeSetting::System,
                    this.glass,
                    this.surface_opacity,
                    window,
                    cx,
                );
            }
        });
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let settings_path = settings::current_settings_path();
        let saved = settings_path
            .as_deref()
            .map(settings::load)
            .unwrap_or_default();
        apply_look(saved.theme, saved.glass, saved.surface_opacity, window, cx);
        // The slider works in percent. Dragging previews the change; releasing saves it.
        let opacity_slider = cx.new(|_| {
            SliderState::new()
                .min(settings::SURFACE_OPACITY_MIN * 100.0)
                .max(100.0)
                .step(5.0)
                .default_value(saved.surface_opacity * 100.0)
        });
        let opacity = cx.subscribe_in(
            &opacity_slider,
            window,
            |this, _, event: &SliderEvent, window, cx| match event {
                SliderEvent::Change(value) => {
                    this.apply_surface_opacity(value.end() / 100.0, window, cx)
                }
                SliderEvent::Release(value) => {
                    this.save_surface_opacity(value.end() / 100.0, window, cx)
                }
            },
        );
        let run = cx.new(|cx| RunPanel::new(store.clone(), window, cx));
        let host = cx.new(|cx| HostPanel::new(store.clone(), window, cx));
        let history = cx.new(|cx| HistoryView::new(store.clone(), cx));
        Self {
            store,
            run,
            host,
            history,
            page: Page::Run,
            zoom: DEFAULT_ZOOM,
            theme: saved.theme,
            glass: saved.glass,
            surface_opacity: saved.surface_opacity,
            opacity_slider,
            sidebar_collapsed: false,
            sidebar_width: px(SIDEBAR_DEFAULT),
            settings_path,
            focus,
            _subscription: subscription,
            _appearance: appearance,
            _opacity: opacity,
        }
    }

    fn set_zoom(&mut self, level: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.zoom = level.min(ZOOM_STEPS.len() - 1);
        window.set_rem_size(px(BASE_REM_PX * ZOOM_STEPS[self.zoom]));
        cx.notify();
    }

    /// Applies a surface opacity (0.2 to 1.0) to the window without saving it: used while the
    /// slider is dragged.
    fn apply_surface_opacity(&mut self, value: f32, window: &mut Window, cx: &mut Context<Self>) {
        self.surface_opacity = settings::clamp_surface_opacity(value);
        apply_look(self.theme, self.glass, self.surface_opacity, window, cx);
        cx.notify();
    }

    /// Applies a surface opacity and saves it, once the slider is released.
    fn save_surface_opacity(&mut self, value: f32, window: &mut Window, cx: &mut Context<Self>) {
        self.apply_surface_opacity(value, window, cx);
        let opacity = self.surface_opacity;
        if let Some(path) = &self.settings_path {
            if let Err(error) = settings::update(path, |s| s.surface_opacity = opacity) {
                eprintln!("netsu-gpui: could not save settings: {error}");
            }
        }
    }

    fn set_glass(&mut self, glass: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.glass = glass;
        apply_look(self.theme, glass, self.surface_opacity, window, cx);
        if let Some(path) = &self.settings_path {
            if let Err(error) = settings::update(path, |s| s.glass = glass) {
                eprintln!("netsu-gpui: could not save settings: {error}");
            }
        }
        cx.notify();
    }

    fn set_theme(&mut self, theme: ThemeSetting, window: &mut Window, cx: &mut Context<Self>) {
        self.theme = theme;
        apply_look(theme, self.glass, self.surface_opacity, window, cx);
        if let Some(path) = &self.settings_path {
            // A failed save keeps the choice for this run; the next start falls back.
            if let Err(error) = settings::update(path, |s| s.theme = theme) {
                eprintln!("netsu-gpui: could not save settings: {error}");
            }
        }
        cx.notify();
    }

    fn nav_item(
        &self,
        page: Page,
        label: &'static str,
        icon: IconName,
        cx: &mut Context<Self>,
    ) -> SidebarMenuItem {
        SidebarMenuItem::new(label)
            .icon(Icon::new(icon))
            .active(self.page == page)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.page = page;
                cx.notify();
            }))
    }

    fn settings_page(&self, cx: &mut Context<Self>) -> AnyElement {
        let order = [
            ThemeSetting::System,
            ThemeSetting::Light,
            ThemeSetting::Dark,
        ];
        let selected = order.iter().position(|t| *t == self.theme).unwrap_or(0);
        let appearance = TabBar::new("theme-choice")
            .segmented()
            .large()
            .selected_index(selected)
            .on_click(cx.listener(move |this, index: &usize, window, cx| {
                if let Some(theme) = order.get(*index) {
                    this.set_theme(*theme, window, cx);
                }
            }))
            .children(["System", "Light", "Dark"].map(|label| Tab::new().label(label)));

        let zoom = h_flex()
            .gap_2()
            .items_center()
            .child(
                Button::new("zoom-out")
                    .label("−")
                    .outline()
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.set_zoom(this.zoom.saturating_sub(1), window, cx)
                    })),
            )
            .child(
                div()
                    .w(rems(4.0))
                    .text_center()
                    .child(format!("{:.0}%", ZOOM_STEPS[self.zoom] * 100.0)),
            )
            .child(Button::new("zoom-in").label("+").outline().on_click(
                cx.listener(|this, _, window, cx| this.set_zoom(this.zoom + 1, window, cx)),
            ))
            .child(Button::new("zoom-reset").label("Reset").ghost().on_click(
                cx.listener(|this, _, window, cx| this.set_zoom(DEFAULT_ZOOM, window, cx)),
            ));

        let location = self
            .settings_path
            .as_ref()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| "not saved (no config directory)".into());
        let version = self.store.read(cx).snapshot.version.clone();

        v_flex()
            .gap_5()
            .child(card(
                "Appearance",
                v_flex()
                    .gap_3()
                    .child(muted(
                        "System follows your operating system and changes with it.",
                        cx,
                    ))
                    .child(appearance),
                cx,
            ))
            .child(card(
                "Window",
                v_flex()
                    .gap_3()
                    .child(muted(
                        "Frosted glass lets the desktop show softly through the window. Turn it off if the blur looks wrong on your system.",
                        cx,
                    ))
                    .child(
                        Switch::new("window-glass")
                            .checked(self.glass)
                            .label("Frosted glass background")
                            .on_change(cx.listener(|this, checked: &bool, window, cx| {
                                this.set_glass(*checked, window, cx)
                            })),
                    )
                    .child(
                        muted(
                            "Surface opacity: how see-through the panels, cards and fields are. 100% is solid.",
                            cx,
                        ),
                    )
                    .child(
                        h_flex()
                            .gap_3()
                            .items_center()
                            .child(
                                div().flex_1().min_w_0().child(
                                    Slider::new(&self.opacity_slider)
                                        .horizontal()
                                        .disabled(!self.glass),
                                ),
                            )
                            .child(
                                div()
                                    .w(rems(3.5))
                                    .text_right()
                                    .child(format!("{:.0}%", self.surface_opacity * 100.0)),
                            ),
                    ),
                cx,
            ))
            .child(card(
                "Text size",
                v_flex()
                    .gap_3()
                    .child(muted("The whole window scales together.", cx))
                    .child(
                        h_flex()
                            .gap_3()
                            .items_center()
                            .flex_wrap()
                            .child(shortcut("secondary-=", "Zoom in", cx))
                            .child(shortcut("secondary--", "Zoom out", cx))
                            .child(shortcut("secondary-0", "Reset", cx)),
                    )
                    .child(zoom),
                cx,
            ))
            .child(card(
                "About",
                DescriptionList::horizontal()
                    .label_width(px(160.))
                    .item("Version", version.to_string(), 1)
                    .item("Settings file", location.to_string(), 1),
                cx,
            ))
            .into_any_element()
    }
}

/// A keyboard shortcut as a key cap with its meaning beside it. `keys` uses GPUI keystroke
/// syntax, where `secondary` is Cmd on macOS and Ctrl elsewhere.
fn shortcut(keys: &str, label: &str, cx: &App) -> Div {
    h_flex()
        .gap_1p5()
        .items_center()
        .child(Kbd::new(
            Keystroke::parse(keys).expect("shortcut uses valid keystroke syntax"),
        ))
        .child(muted(label.to_string(), cx))
}

/// Applies the theme choice and the glass setting to the window. `System` reads the OS
/// appearance now and on every later change (see the observer in `AppState::new`).
///
/// Every step runs on each call, because `Theme::change` reloads the colours from the
/// theme file; the glass tint is therefore applied fresh each time and never stacks.
fn apply_look(
    theme: ThemeSetting,
    glass: bool,
    surface_opacity: f32,
    window: &mut Window,
    cx: &mut App,
) {
    match theme {
        ThemeSetting::System => Theme::sync_system_appearance(Some(window), cx),
        ThemeSetting::Light => Theme::change(ThemeMode::Light, Some(window), cx),
        ThemeSetting::Dark => Theme::change(ThemeMode::Dark, Some(window), cx),
    }
    // Changing the theme resets the corner radii from the theme file, so set them after
    // every change: every control the kit draws (buttons, inputs, tabs) follows `radius`,
    // and our cards follow `radius_lg`.
    // Theme::update, not a direct write: the kit keeps a second copy of the colours in
    // `theme.tokens`, and the window root paints from `tokens.background`. Writing only
    // `colors` left the root opaque, so the blur never showed. The update reconciles both.
    Theme::update(cx, |theme| {
        theme.radius = px(10.);
        theme.radius_lg = px(16.);
        if glass {
            // The window background is tinted at the Settings opacity too. A fully clear root
            // let the bright desktop show straight through the empty areas, which read as far
            // too transparent. Panels, cards, fields and the sidebar are translucent at the same
            // setting. Text, borders and accents stay opaque.
            let colors = &mut theme.colors;
            colors.background = colors.background.opacity(surface_opacity);
            colors.sidebar = colors.sidebar.opacity(surface_opacity);
            colors.title_bar = colors.title_bar.opacity(surface_opacity);
            // The popover stays solid: it is the dropdown and menu surface, and a dropdown
            // see-through over the text behind it is unreadable. Cards use group_box instead.
            colors.group_box = colors.group_box.opacity(surface_opacity);
            colors.input = colors.input.opacity(surface_opacity);
            colors.secondary = colors.secondary.opacity(surface_opacity);
            colors.list = colors.list.opacity(surface_opacity);
            // The kit paints from these semantic tokens, not from `colors`, so mirror the
            // tinted values into them (the sidebar, for one, did not follow).
            theme.tokens.background = theme.colors.background.into();
            theme.tokens.sidebar = theme.colors.sidebar.into();
            theme.tokens.title_bar = theme.colors.title_bar.into();
            theme.tokens.group_box = theme.colors.group_box.into();
            theme.tokens.input = theme.colors.input.into();
            theme.tokens.secondary = theme.colors.secondary.into();
            theme.tokens.list = theme.colors.list.into();
        }
    });
    window.set_background_appearance(if glass {
        WindowBackgroundAppearance::Blurred
    } else {
        WindowBackgroundAppearance::Opaque
    });
}

/// What the status bar says about the app right now, and whether it is busy.
fn activity(snapshot: &Snapshot) -> (bool, String) {
    if let Some(run) = &snapshot.run {
        let text = match run.intervals.last() {
            None => format!("Connecting to {}", run.spec.target),
            Some(interval) => format!(
                "Testing {} to {}: {:.1} Mbit/s",
                run.spec.transport,
                run.spec.target,
                interval.bits_per_second / 1_000_000.0
            ),
        };
        return (true, text);
    }
    if let Some(host) = &snapshot.host {
        let text = match host.phase {
            HostPhase::Starting => "Starting host".to_string(),
            HostPhase::Listening => match host.info.as_ref().and_then(|info| info.port) {
                Some(port) => format!("Hosting on port {port}"),
                None => "Hosting".to_string(),
            },
        };
        return (matches!(host.phase, HostPhase::Starting), text);
    }
    (false, "Ready".to_string())
}

impl Render for AppState {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (version, error, busy, status) = {
            let state = self.store.read(cx);
            let (busy, status) = activity(&state.snapshot);
            (
                state.snapshot.version.clone(),
                state.last_error.clone(),
                busy,
                status,
            )
        };
        let colors = cx.theme().colors;

        let title_bar = TitleBar::new().child(
            h_flex()
                .gap_2()
                .items_center()
                .child(logo(px(22.0), cx))
                .child(div().font_weight(FontWeight::SEMIBOLD).child("netsu"))
                .child(
                    div()
                        .text_xs()
                        .text_color(colors.muted_foreground)
                        .child(format!("v{version}")),
                ),
        );

        let collapsed = self.sidebar_collapsed;
        let width = self.sidebar_width;
        let sidebar = Sidebar::new("nav")
            .collapsible(true)
            .collapsed(collapsed)
            // Match the panel so the sidebar fills it; collapsed, the kit animates it to icon width.
            .w(width)
            .child(
                SidebarGroup::new("Tests").child(
                    SidebarMenu::new()
                        .child(self.nav_item(Page::Run, "Run", IconName::Gauge, cx))
                        .child(self.nav_item(Page::Host, "Host", IconName::Server, cx))
                        .child(self.nav_item(Page::History, "History", IconName::Clock, cx)),
                ),
            )
            .child(
                SidebarGroup::new("App").child(SidebarMenu::new().child(self.nav_item(
                    Page::Settings,
                    "Settings",
                    IconName::Settings,
                    cx,
                ))),
            );

        let (title, subtitle) = self.page.heading();
        let mut content = v_flex()
            .gap_5()
            .p_6()
            .child(page_header(title, subtitle, cx));
        if let Some(message) = error {
            let store = self.store.clone();
            content = content.child(
                Alert::error("store-error", message)
                    .title("Something went wrong")
                    .on_close(move |_, _, cx| {
                        store.update(cx, |store, cx| store.dismiss_error(cx))
                    }),
            );
        }
        content = content.child(match self.page {
            Page::Run => self.run.clone().into_any_element(),
            Page::Host => self.host.clone().into_any_element(),
            Page::History => self.history.clone().into_any_element(),
            Page::Settings => self.settings_page(cx),
        });

        let mut left = h_flex().gap_2().items_center();
        if busy {
            left = left.child(Spinner::new().xsmall());
        }
        let left = left.child(div().child(status));
        let right = h_flex()
            .gap_4()
            .items_center()
            .text_color(colors.muted_foreground)
            .child(div().child(format!("Zoom {:.0}%", ZOOM_STEPS[self.zoom] * 100.0)))
            .child(div().child(format!("netsu {version}")));

        // No background here: the kit's Root paints the window background once, at the
        // Settings opacity. A second translucent fill on top stacked the alpha, so the body
        // turned opaque well before the slider reached 100%.
        v_flex()
            .size_full()
            .track_focus(&self.focus)
            .text_color(colors.foreground)
            .text_size(rems(0.875))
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
            .child({
                // The sidebar is a resizable panel: drag its edge to widen or narrow it. Below
                // the collapse width it shows icons only.
                let app = cx.entity().downgrade();
                div().flex_1().min_h_0().child(
                    h_resizable("shell")
                        .on_resize(move |state, _window, cx| {
                            let width = state
                                .read(cx)
                                .sizes()
                                .first()
                                .copied()
                                .unwrap_or(px(SIDEBAR_DEFAULT));
                            let collapsed = width < px(SIDEBAR_COLLAPSE_BELOW);
                            app.update(cx, |this, cx| {
                                if this.sidebar_collapsed != collapsed
                                    || this.sidebar_width != width
                                {
                                    this.sidebar_collapsed = collapsed;
                                    this.sidebar_width = width;
                                    cx.notify();
                                }
                            })
                            .ok();
                        })
                        .child(
                            resizable_panel()
                                .size(px(SIDEBAR_DEFAULT))
                                .size_range(px(SIDEBAR_MIN)..px(SIDEBAR_MAX))
                                // The icon column sits centred in the panel. The wrapper paints
                                // nothing: a second translucent fill under the sidebar stacks
                                // its alpha and turns the glass nearly black.
                                .child(
                                    h_flex()
                                        .size_full()
                                        .justify_center()
                                        .child(sidebar),
                                ),
                        )
                        .child(
                            resizable_panel().child(
                                div()
                                    .id("body")
                                    .size_full()
                                    .min_w_0()
                                    .overflow_y_scroll()
                                    .child(content),
                            ),
                        ),
                )
            })
            .child(StatusBar::new().left(left).right(right))
    }
}
