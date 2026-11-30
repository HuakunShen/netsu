---
name: netsu
description: Install and use netsu to benchmark network throughput between hosts over TCP, UDP, WebSocket, QUIC, iroh, or direct WebRTC; diagnose connectivity and interpret results.
---

# Netsu network benchmarks

Use netsu when asked to measure or compare throughput between machines. Confirm
the user controls both endpoints and has authorized the test; high-rate tests
can saturate a connection. Do not expose a server publicly without approval.

## Install and inspect

- On macOS/Linux, `curl -fsSL https://raw.githubusercontent.com/HuakunShen/netsu/main/install.sh | sh`
  installs the default-feature release to `~/.local/bin`; rerun it to update.
  It verifies release checksums but not publisher signatures. Review the
  installer source and obtain user approval before executing remote scripts.
- `cargo install netsu --locked` builds from crates.io.
- `cargo binstall netsu` downloads a prebuilt binary when cargo-binstall is
  installed and a compatible release asset exists; it can fall back to a source
  build. To require the repository's prebuilt asset, use
  `cargo binstall netsu --strategies crate-meta-data`.
- `brew install HuakunShen/tap/netsu` requires the formula to be published to
  that tap; check availability first.
- Verify with `netsu --version`, `netsu --help`, and the relevant subcommand's
  `--help`. Default-feature builds include WebRTC, iroh, native QUIC, WebSocket,
  and the TUI. Custom source builds may omit features.
- Published GNU/Linux binaries require a compatible glibc (v0.2.7 requires
  2.39) and X11/XTest runtime libraries (`libx11-6` and `libxtst6` on
  Debian/Ubuntu). Use a local source build for an incompatible glibc.

## Two-host test

Use a reachable server address, not an assumed interface. On the server:

```sh
netsu server -p 5201
```

On the client, replace `<SERVER_IP>` with that address:

```sh
netsu client <SERVER_IP> -p 5201 -t 10 -P 4
netsu client <SERVER_IP> -p 5201 -t 10 -P 4 -R
```

The default TCP test sends from client to server; `-R` reverses the direction
without swapping processes. `-P` selects parallel streams, `-t` seconds, and
`--json` produces machine-readable results. TCP and UDP interoperate with
iperf3; netsu's other transports require netsu at both ends.

For UDP, the same server accepts `netsu client <SERVER_IP> -u -b 100M -t 10`.
`-b` is the UDP target rate in decimal bits/s, not a measured result. Report
receiver throughput and packet loss/jitter; avoid assuming a high offered rate
indicates high delivered throughput.

## Other transports

- WebSocket: start `netsu server --ws` and join with
  `netsu client <SERVER_IP> --ws -t 10 -P 4`.
- Native QUIC: for a controlled test, start
  `netsu server --quic --quic-self-signed`, then join with
  `netsu client <SERVER_IP> --quic --quic-insecure -t 10 -P 4`.
  `--quic-insecure` disables server authentication; use a real certificate and
  `--quic-ca` when authentication matters.
- iroh: start `netsu server --iroh`, then join the printed code or ticket with
  `netsu client <CODE_OR_TICKET> --iroh -t 10 -P 4`. Inspect the reported path:
  iroh may use a relay. `--direct-only` forbids relay and can fail behind NAT.
- WebRTC: both CLI commands require the same `--signal-url`, for example
  `https://rendez-key.xc.huakun.tech/v1/signal`. Start
  `netsu server --webrtc --signal-url <SIGNAL_URL>`, then join the printed room
  code with `netsu client <ROOM_CODE> --webrtc --signal-url <SIGNAL_URL> -t 10 -P 4`.
  CLI and TUI use `stun:stun.cloudflare.com:3478` by default. Override it with
  repeated `--stun` flags or comma-separated `NETSU_STUN_URLS`; set
  `NETSU_STUN_URLS` to an empty value or use `--no-stun` to disable STUN. The signaling and STUN
  services are external; STUN sees the client's network address. Check
  availability and privacy requirements. WebRTC is
  direct-only, has no TURN fallback, and a failed connection is not a
  zero-throughput measurement.
- `netsu tui` offers an interactive host/join flow. Its WebRTC signaling and
  STUN fields can be edited; unlike the CLI, it also defaults the signaling URL.

## Report and troubleshoot

Record sender and receiver, direction, transport, duration, stream count,
throughput, UDP loss when relevant, and direct versus relay when known. Repeat
measurements before drawing conclusions; a single run is not a benchmark
distribution. Check firewalls, the correct reachable interface, matching ports
and transports, and signaling/STUN connectivity before attributing a failure
to throughput. Do not publish room codes, tickets, IP addresses, SDP, ICE
candidates, credentials, or raw diagnostics unless the user requests it.

### Web UI (`netsu web`)

- **The page says "netsu web UI was not built".** Cause: the binary was built
  without `netsu-rs/web-dist/`, so it embeds the placeholder. Check:
  `ls netsu-rs/web-dist/index.html` (read-only). Fix: run `bun run build:web` at
  the repository root, then rebuild `netsu`.
- **401, or the token field after a restart.** Cause: without `--token` or
  `NETSU_WEB_TOKEN`, every start generates a new random token, so the old link
  stops working. Check: the first line `netsu web` printed is the only current
  token. Fix: restart with `--token <value>` or set `NETSU_WEB_TOKEN`, then use
  the printed link.
- **The page is not reachable from another machine.** Cause: the default listen
  address is `127.0.0.1:5280`, which accepts only this machine. Check: the
  listening address in the printed URL. Fix: `--listen 0.0.0.0:5280`, or use an
  SSH tunnel (`ssh -L 5280:127.0.0.1:5280 host`); the page is plain HTTP, so
  read the security note in the README before exposing it.
- **"Reconnecting…" never recovers behind a reverse proxy.** Cause: the proxy
  buffers `text/event-stream`, so events never reach the page. Check:
  `curl -N -H "Authorization: Bearer <token>" <url>/api/v1/events` returns
  events as they happen, not at the end. Fix: disable response buffering for
  `/api/v1/events` (for nginx `proxy_buffering off;`).
