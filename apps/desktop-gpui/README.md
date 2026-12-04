# netsu desktop (GPUI)

A native macOS window for netsu. It has the same three areas as the web page
(`netsu web`): **Run a test** (client test with a live chart and summary), **Host a
test** (start a netsu server and show how another machine reaches it), and
**History**.

The app links the `netsu` library and calls `netsu::control::Controller` in-process,
so every test runs inside the app. It shares the control layer with `netsu web`; the
window contains no test logic of its own.

## Run

```sh
cd apps/desktop-gpui
cargo run --release
```

macOS is the only platform the desktop app ships for. Windows and Linux builds are
not released. The `desktop-release` workflow signs and notarizes the macOS app with a
Developer ID certificate; a local `./scripts/bundle-macos.sh` run without
`APPLE_SIGNING_IDENTITY` produces an ad-hoc signed bundle for your own machine only.

## Layout

```
src/
  main.rs        boot order, window, Cmd+Q quits and shuts the controller down
  bridge.rs      owns the tokio runtime the controller runs on
  store.rs       SessionStore: the one entity holding the Snapshot and last error
  app_state.rs   root view: header, error line, Run and Host side by side, History
  form.rs        Run and Host form text to RunSpec and HostSpec (no GPUI types, unit-tested)
  present.rs     control data to display rows and chart points (no GPUI types, unit-tested)
  views/         run_panel, host_panel, history, chart (gpui-kit components)
```

`form.rs` and `present.rs` hold the logic that can be tested without a window. Run
the tests with `cargo test`.

## Build and check

This crate is its own cargo workspace (like the refyard desktop app), so the GPUI
stack stays out of netsu's own dependency graph. Run cargo from this directory:

```sh
cargo test
cargo clippy --all-targets -- -D warnings
```

The first build compiles the whole GPUI stack and takes several minutes.
