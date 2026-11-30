//! The netsu desktop entry point.
//!
//! Boot order is the one every gpui-kit application uses: build the runtime (so a
//! failure is reported on stderr instead of opening a dead window), start the GPUI
//! application with the kit's default assets, `init` the kit, then open one window.
//! `open_window` wraps the content in the kit's `Root` overlay layer, so the build
//! closure returns the content view itself, never a `Root`.

mod app_state;
mod bridge;
mod form;
mod history_store;
mod present;
mod settings;
mod ssh_config;
mod store;
mod views;

use gpui_kit::component::TitleBar;
use gpui_kit::*;
use netsu::control::Controller;

use crate::app_state::AppState;
use crate::bridge::HostRuntime;
use crate::store::SessionStore;

actions!(netsu, [Quit, ZoomIn, ZoomOut, ZoomReset]);

fn main() {
    let runtime = match HostRuntime::new() {
        Ok(runtime) => runtime,
        Err(message) => {
            eprintln!("netsu-gpui: {message}");
            std::process::exit(1);
        }
    };
    // Leaked on purpose: gpui drops the `run` closure once the window is open, and
    // dropping the tokio runtime cancels the event forwarder ("event stream stopped").
    // The runtime must live as long as the process.
    let runtime: &'static HostRuntime = Box::leak(Box::new(runtime));
    let controller = Controller::new(runtime.handle());
    let quit_controller = controller.clone();

    application()
        .with_assets(gpui_kit::assets::AllAssets)
        .run(move |cx| {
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
            // `secondary` is Cmd on macOS and Ctrl on Windows and Linux.
            cx.bind_keys([
                KeyBinding::new("secondary-q", Quit, None),
                KeyBinding::new("secondary-=", ZoomIn, None),
                KeyBinding::new("secondary-shift-=", ZoomIn, None),
                KeyBinding::new("secondary--", ZoomOut, None),
                KeyBinding::new("secondary-0", ZoomReset, None),
            ]);
            cx.set_menus([Menu::new("netsu").items([MenuItem::action("Quit netsu", Quit)])]);

            // The system title bar is hidden and the app draws its own (TitleBar), which
            // also owns dragging and double-click. Linux needs client-side decorations for
            // the same effect.
            #[cfg_attr(not(target_os = "linux"), allow(unused_mut))]
            let mut options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(1100.), px(760.)),
                    cx,
                ))),
                titlebar: Some(TitlebarOptions {
                    title: Some("netsu".into()),
                    ..TitleBar::title_bar_options()
                }),
                window_min_size: Some(size(px(820.), px(560.))),
                ..TitleBar::window_options()
            };
            #[cfg(target_os = "linux")]
            {
                options.window_decorations = Some(WindowDecorations::Client);
            }
            open_window(options, cx, |window, cx| {
                let store = cx.new(|cx| SessionStore::new(controller.clone(), runtime, cx));
                cx.new(|cx| AppState::new(store, window, cx))
            })
            .expect("failed to open the window");
        });
}
