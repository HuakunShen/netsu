# netsu

An iperf3-compatible network speed test, in two implementations that speak the
same wire protocol and interoperate with the official `iperf3` binary.

## Install the Rust CLI

```sh
curl -fsSL https://raw.githubusercontent.com/HuakunShen/netsu/main/install.sh | sh
cargo install netsu --locked     # build from crates.io
cargo binstall netsu             # prebuilt binary; requires cargo-binstall
brew install HuakunShen/tap/netsu
```

The curl installer downloads the latest stable release for macOS or GNU/Linux
and verifies the archive's SHA-256 checksum. It installs to `~/.local/bin`
without sudo; add that directory to your `PATH` if needed. Run the same command
again to update. It refuses to replace a binary it did not install or one
modified outside the installer. You can inspect [`install.sh`](./install.sh)
before running it; the checksum detects download corruption but is not a
publisher signature.
If a forced termination leaves an installer lock, confirm no installer is
running, remove the empty `~/.local/bin/.netsu-installer.lock` directory with
`rmdir`, and rerun the installer to recover the interrupted update.

The Homebrew command requires the formula to be published to the tap. The
checked-in
[`packaging/homebrew/Formula/netsu.rb`](./packaging/homebrew/Formula/netsu.rb)
is ready for v0.2.7. For subsequent stable releases, the release workflow
generates `netsu.rb` from the four Unix release archives and attaches it to the
GitHub Release. The tap owner must copy that asset to
`HuakunShen/homebrew-tap` as `Formula/netsu.rb` and publish the tap update.
The workflow does not push to the tap.

Prebuilt binaries include the default features, including WebRTC and the TUI.
They target macOS and GNU/Linux on arm64/x86_64, plus Windows x86_64 for
`cargo-binstall`. Linux binaries require a compatible glibc (v0.2.7 requires
glibc 2.39) and X11/XTest runtime libraries (`libx11-6` and `libxtst6` on
Debian/Ubuntu). On an older Linux system, use `cargo install netsu --locked` to
build locally instead. See the
[Rust README](./netsu-rs/README.md#install) for custom feature builds.
On Debian/Ubuntu, default-feature source builds also need a C toolchain and
`libx11-dev` and `libxtst-dev`.

## Platforms

| | macOS | GNU/Linux | Windows |
|---|---|---|---|
| CLI `netsu` (release binary) | arm64 and x86_64 | arm64 and x86_64 | x86_64 (`cargo binstall`, zip) |
| CLI `--interface` pinning | verified | compiled, not yet verified at runtime | not supported (returns an error) |
| Desktop app | arm64, signed and notarized from the release workflow | source build only | source build only |

The CLI was tested over TCP between a Linux host and a Windows 11 host, in both
directions. The desktop app was run from source on Linux and Windows. Other
entries are build or source-level claims, not runtime tests. The desktop app
ships for macOS only; its Linux and Windows builds are not released.

## Web UI

`netsu web` turns the Rust CLI into a remote control: it serves a token-protected
web page, and every test runs in the `netsu` process on that machine, never in
the browser. Start it on the machine that will run the tests:

```sh
netsu web
# netsu web: http://127.0.0.1:5280/?token=<token>
```

`--listen` defaults to `127.0.0.1:5280`; use `--listen 0.0.0.0:5280` to reach it
from another device. The token comes from `--token`, then `NETSU_WEB_TOKEN`,
then 32 random hex characters generated at start. Every `/api/v1/*` request
needs it as `Authorization: Bearer <token>` or `?token=`; static files need
none. The page is served over plain HTTP. Anyone who can read the traffic can
read the token and then make this machine open connections and listen on ports.
On a network you do not control, keep the default loopback address and use an
SSH tunnel (`ssh -L 5280:127.0.0.1:5280 host`) or put a TLS reverse proxy in
front.

## Desktop app

[`apps/desktop-gpui`](./apps/desktop-gpui/README.md) is a native macOS window for
the same control layer: run a test with a live chart, host a test and copy the
client command, and review the history. Build and run it from that directory with
`cargo run --release`. It is a separate cargo workspace and is not part of the
root `bun` workspace.

## Agent skill

[`skills/netsu/SKILL.md`](./skills/netsu/SKILL.md) helps agents install netsu,
select a transport, and run and interpret two-host tests. Once this change is
published, install it with:

```sh
npx skills add HuakunShen/netsu --skill netsu
```

## Layout

- [`packages/netsu`](./packages/netsu) — the **TypeScript** package (library +
  CLI), published to npm as `netsu` and to JSR as `@hk/netsu`.
- [`netsu-rs`](./netsu-rs) — the **Rust** implementation of the same protocol
  (library + CLI), installable via `cargo install netsu`.
- [`PROTOCOL.md`](./PROTOCOL.md) — the wire-protocol reference (iperf3
  compatibility + netsu WebSocket/QUIC/WebRTC extensions); the authority both
  implementations are built against.
- [`interop/`](./interop) — the Docker-based cross-implementation interop
  matrix: every client × server × transport × direction across netsu-ts,
  netsu-rs, and official iperf3.
- [`apps/rendez-key`](./apps/rendez-key) — the open-source Cloudflare Worker
  control plane for temporary test codes and short-lived WebRTC signaling.
  Benchmark payloads never pass through this service.

## Speaking the protocol

Both implementations interoperate with real `iperf3` over **tcp** and **udp**,
in both directions. netsu-rs also provides opt-in netsu-only **ws**, **iroh**,
fixed-address native **QUIC**, and direct-only **WebRTC** transports. For a
local QUIC test:

```sh
cargo run --manifest-path netsu-rs/Cargo.toml --features quic -- \
  server --quic --quic-self-signed -p 5201
cargo run --manifest-path netsu-rs/Cargo.toml --features quic -- \
  client 127.0.0.1 --quic --quic-insecure -p 5201 -t 10 -P 4
```

`--quic-insecure` is an explicit benchmark/testing choice and warns on stderr;
use `--quic-ca` for authenticated servers. Official iperf3 cannot speak this
QUIC extension. The regular compatibility matrix and isolated QUIC/netem
correctness matrix run with:

```sh
bun run e2e
bun run e2e:quic
bun run e2e:webrtc
```

Container throughput is only controlled correctness evidence, not a LAN or
Internet benchmark result.

The same native transports are available in the interactive TUI:

```sh
cargo run --manifest-path netsu-rs/Cargo.toml \
  --features tui,quic,webrtc -- tui
```

The WebRTC form defaults to the public netsu signaling endpoint and Cloudflare
STUN. The CLI also defaults to Cloudflare STUN but still requires `--signal-url`.
Set `NETSU_SIGNAL_URL` for the TUI or comma-separated `NETSU_STUN_URLS` for
either interface to override the defaults; `--no-stun` or an empty
`NETSU_STUN_URLS` disables STUN. The STUN service sees each peer's network
address. Benchmark data stays on the peer-to-peer connection.

For a local WebRTC test, start the real Wrangler/workerd signaling service,
then run the server and client in separate terminals:

```sh
./scripts/dev-webrtc-signal.sh

cargo run --manifest-path netsu-rs/Cargo.toml --features webrtc -- \
  server --webrtc --no-stun --signal-url http://127.0.0.1:18787/v1/signal
# Copy the printed code.
cargo run --manifest-path netsu-rs/Cargo.toml --features webrtc -- \
  client <ROOM_CODE> --webrtc --no-stun \
  --signal-url http://127.0.0.1:18787/v1/signal -t 10 -P 4
```

WebRTC v1 deliberately has no TURN/relay fallback: if a host, server-reflexive,
or peer-reflexive path cannot connect, netsu warns and emits no throughput
result. Signaling carries only short-lived offer/answer/ICE messages; payload
bytes remain peer-to-peer.

Before a release, follow the two-network, redaction-safe
[public WebRTC smoke procedure](./docs/release/webrtc-public-smoke.md). It is a
manual gate and is intentionally not part of pull-request CI.

See each package's README for install and usage:
[TypeScript](./packages/netsu/README.md) · [Rust](./netsu-rs/README.md).

## RendezKey development

RendezKey runs on Cloudflare Workers/D1. Bun manages the monorepo and invokes
Wrangler; it does not replace the Workers runtime:

```sh
bun install
bun run signal:dev
bun run signal:typecheck
bun run signal:test
bun run signal:deploy:dry
```

Anonymous creation, when enabled, is limited separately from code lifetime and
claim count. The default limiter is 10 creates per 60 seconds per IP per
Cloudflare location; automated tests should use local Wrangler/workerd or a
protected token instead of load-testing the public anonymous endpoint.
