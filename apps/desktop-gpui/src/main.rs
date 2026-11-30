//! The netsu desktop entry point.
//!
//! Boot order is the one every gpui-kit application uses: build the runtime (so a
//! failure is reported on stderr instead of opening a dead window), start the GPUI
//! application with the kit's default assets, `init` the kit, then open one window.
//! `open_window` wraps the content in the kit's `Root` overlay layer, so the build
//! closure returns the content view itself, never a `Root`.

mod bridge;
// Removed when the views land (task 11).
#[allow(dead_code)]
mod form;
mod store;

use gpui_kit::component::{h_flex, v_flex, ActiveTheme as _};
use gpui_kit::*;
use netsu::control::Controller;

use crate::bridge::HostRuntime;
use crate::store::{SessionStore, StoreEvent};

actions!(netsu, [Quit]);

/// Placeholder root view: shows what the control layer reports. Replaced by the real
/// layout in the next task.
struct RootView {
    store: Entity<SessionStore>,
    _subscription: Subscription,
}

impl RootView {
    fn new(store: Entity<SessionStore>, cx: &mut Context<Self>) -> Self {
        let subscription = cx.subscribe(&store, |_, _, _: &StoreEvent, cx| cx.notify());
        Self {
            store,
            _subscription: subscription,
        }
    }
}

impl Render for RootView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let snapshot = &self.store.read(cx).snapshot;
        let transports = snapshot
            .transports
            .iter()
            .map(|kind| kind.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        let colors = &cx.theme().colors;
        v_flex()
            .size_full()
            .p_6()
            .gap_2()
            .bg(colors.background)
            .text_color(colors.foreground)
            .child(div().text_size(px(24.0)).child("netsu"))
            .child(h_flex().child(format!("version {}", snapshot.version)))
            .child(h_flex().child(format!("transports: {transports}")))
    }
}

fn main() {
    let runtime = match HostRuntime::new() {
        Ok(runtime) => runtime,
        Err(message) => {
            eprintln!("netsu-gpui: {message}");
            std::process::exit(1);
        }
    };
    let controller = Controller::new(runtime.handle());
    let quit_controller = controller.clone();

    application().with_assets(assets::Assets).run(move |cx| {
        init(cx);
        // Stop any hosted server and cancel any run however the app exits (Cmd+Q, the
        // window's close button): the port must be free once the process is gone.
        cx.on_app_quit(move |_| {
            quit_controller.shutdown();
            async {}
        })
        .detach();
        // Closing the one window quits, so the process never lingers hosting a server
        // behind a window that is gone.
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        cx.on_action(|_: &Quit, cx| cx.quit());
        cx.bind_keys([KeyBinding::new("cmd-q", Quit, None)]);
        cx.set_menus([Menu::new("netsu").items([MenuItem::action("Quit netsu", Quit)])]);

        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                None,
                size(px(1100.), px(760.)),
                cx,
            ))),
            titlebar: Some(TitlebarOptions {
                title: Some("netsu".into()),
                ..Default::default()
            }),
            window_min_size: Some(size(px(820.), px(560.))),
            ..Default::default()
        };
        open_window(options, cx, |_window, cx| {
            let store = cx.new(|cx| SessionStore::new(controller.clone(), &runtime, cx));
            cx.new(|cx| RootView::new(store, cx))
        })
        .expect("failed to open the window");
    });
}
