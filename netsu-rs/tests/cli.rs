mod common;

use std::process::Stdio;
use std::sync::OnceLock;
use tokio::process::Command;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_netsu")
}

fn cli_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

fn network_test_lock() -> &'static tokio::sync::Mutex<()> {
    static LOCK: OnceLock<tokio::sync::Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| tokio::sync::Mutex::new(()))
}

async fn wait_for_tcp_server(port: u16) {
    // An all-feature macOS debug binary can take several seconds for dyld to
    // load from an external workspace. Keep polling the actual readiness
    // condition instead of turning cold-start I/O into a flaky network test.
    tokio::time::timeout(std::time::Duration::from_secs(60), async {
        loop {
            if tokio::net::TcpStream::connect(("127.0.0.1", port))
                .await
                .is_ok()
            {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(25)).await;
        }
    })
    .await
    .expect("TCP server did not become ready");
}

#[tokio::test]
async fn server_and_client_run_a_tcp_test_end_to_end() {
    let _network_guard = network_test_lock().lock().await;
    let port = cli_port();
    let mut server = Command::new(bin())
        .args(["server", "-p", &port.to_string()])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    wait_for_tcp_server(port).await;

    let out = Command::new(bin())
        .args(["client", "127.0.0.1", "-p", &port.to_string(), "-t", "1"])
        .output()
        .await
        .unwrap();

    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(String::from_utf8_lossy(&out.stdout).contains("bits/sec"));
    let _ = server.kill().await;
}

#[tokio::test]
async fn json_mode_emits_only_json_on_stdout() {
    let _network_guard = network_test_lock().lock().await;
    let port = cli_port();
    let mut server = Command::new(bin())
        .args(["server", "-p", &port.to_string()])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    wait_for_tcp_server(port).await;

    let out = Command::new(bin())
        .args([
            "client",
            "127.0.0.1",
            "-p",
            &port.to_string(),
            "-t",
            "2",
            "-i",
            "1",
            "--json",
        ])
        .output()
        .await
        .unwrap();

    assert!(out.status.success());
    assert!(
        out.stderr.is_empty(),
        "stderr not empty: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let _: serde_json::Value =
        serde_json::from_slice(&out.stdout).expect("stdout must be pure json");
    let _ = server.kill().await;
}

#[tokio::test]
async fn connection_refused_exits_nonzero_with_empty_stdout_under_json() {
    let _network_guard = network_test_lock().lock().await;
    let port = cli_port(); // nothing listening
    let out = Command::new(bin())
        .args([
            "client",
            "127.0.0.1",
            "-p",
            &port.to_string(),
            "-t",
            "1",
            "--json",
        ])
        .output()
        .await
        .unwrap();

    assert!(!out.status.success());
    assert!(
        out.stdout.is_empty(),
        "stdout: {}",
        String::from_utf8_lossy(&out.stdout)
    );
    assert!(!out.stderr.is_empty());
}

#[tokio::test]
async fn argument_validation_rejects_bad_flags_before_network_io() {
    for args in [
        vec!["client", "127.0.0.1", "-P", "0"],
        vec!["client", "127.0.0.1", "-t", "0"],
        vec!["client", "127.0.0.1", "-b", "fast"],
    ] {
        let out = Command::new(bin()).args(&args).output().await.unwrap();
        assert!(!out.status.success(), "expected failure for {args:?}");
        assert!(out.stdout.is_empty(), "stdout not empty for {args:?}");
    }
}

#[cfg(not(feature = "quic"))]
#[tokio::test]
async fn quic_flag_is_recognized_and_reports_missing_feature() {
    let out = Command::new(bin())
        .args(["client", "127.0.0.1", "--quic", "--quic-insecure"])
        .output()
        .await
        .unwrap();
    assert!(!out.status.success());
    assert!(out.stdout.is_empty());
    assert!(
        String::from_utf8_lossy(&out.stderr)
            .contains("quic support not compiled in; rebuild with --features quic")
    );
}

#[cfg(not(feature = "webrtc"))]
#[tokio::test]
async fn webrtc_flag_is_recognized_and_reports_missing_feature() {
    let out = Command::new(bin())
        .args([
            "client",
            "ABCD-EFGH",
            "--webrtc",
            "--signal-url",
            "http://127.0.0.1:8787/v1/signal",
        ])
        .output()
        .await
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
    assert!(
        String::from_utf8_lossy(&out.stderr)
            .contains("webrtc support not compiled in; rebuild with --features webrtc")
    );
}

#[tokio::test]
async fn sigint_during_an_active_test_frees_the_port() {
    let _network_guard = network_test_lock().lock().await;
    let port = cli_port();
    let mut server = Command::new(bin())
        .args(["server", "-p", &port.to_string()])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    wait_for_tcp_server(port).await;

    let pid = server.id().expect("pid") as i32;
    unsafe { libc::kill(pid, libc::SIGINT) };
    let status = tokio::time::timeout(std::time::Duration::from_secs(5), server.wait())
        .await
        .expect("server must exit on SIGINT")
        .unwrap();
    let _ = status;

    // Port must be immediately rebindable.
    tokio::net::TcpListener::bind(("127.0.0.1", port))
        .await
        .expect("port still held");
}

#[cfg(feature = "quic")]
#[tokio::test]
async fn quic_cli_rejects_invalid_flag_combinations_before_network_io() {
    let cases = [
        (vec!["client", "127.0.0.1", "--quic"], "trust mode"),
        (
            vec![
                "client",
                "127.0.0.1",
                "--quic",
                "--quic-ca",
                "ca.pem",
                "--quic-insecure",
            ],
            "exactly one",
        ),
        (vec!["server", "--quic"], "certificate mode"),
        (
            vec![
                "server",
                "--quic",
                "--quic-self-signed",
                "--quic-cert",
                "cert.pem",
                "--quic-key",
                "key.pem",
            ],
            "exactly one",
        ),
        (
            vec!["client", "127.0.0.1", "--quic", "--ws", "--quic-insecure"],
            "mutually exclusive",
        ),
        (
            vec!["client", "127.0.0.1", "--quic", "--quic-insecure", "-u"],
            "--udp",
        ),
    ];

    for (args, expected) in cases {
        let out = Command::new(bin()).args(&args).output().await.unwrap();
        assert!(!out.status.success(), "expected failure for {args:?}");
        assert!(out.stdout.is_empty(), "stdout not empty for {args:?}");
        assert!(!out.stderr.is_empty(), "stderr empty for {args:?}");
        assert!(
            String::from_utf8_lossy(&out.stderr).contains(expected),
            "stderr for {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
}

#[cfg(feature = "quic")]
#[tokio::test]
async fn quic_help_lists_every_documented_flag() {
    let server = Command::new(bin())
        .args(["server", "--help"])
        .output()
        .await
        .unwrap();
    assert!(server.status.success());
    let server_help = String::from_utf8_lossy(&server.stdout);
    for flag in ["--quic", "--quic-self-signed", "--quic-cert", "--quic-key"] {
        assert!(server_help.contains(flag), "server help missing {flag}");
    }

    let client = Command::new(bin())
        .args(["client", "--help"])
        .output()
        .await
        .unwrap();
    assert!(client.status.success());
    let client_help = String::from_utf8_lossy(&client.stdout);
    for flag in ["--quic", "--quic-insecure", "--quic-ca"] {
        assert!(client_help.contains(flag), "client help missing {flag}");
    }
}

#[cfg(feature = "quic")]
#[tokio::test]
async fn quic_cli_json_upload_and_reverse_are_pure_and_diagnostic() {
    let _network_guard = network_test_lock().lock().await;
    let port = cli_port();
    let port_text = port.to_string();
    let mut server = Command::new(bin())
        .args(["server", "-p", &port_text, "--quic", "--quic-self-signed"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;

    for reverse in [false, true] {
        let mut args = vec![
            "client",
            "127.0.0.1",
            "-p",
            &port_text,
            "-t",
            "1",
            "--quic",
            "--quic-insecure",
            "--json",
        ];
        if reverse {
            args.push("-R");
        }
        let out = Command::new(bin()).args(args).output().await.unwrap();
        assert!(
            out.status.success(),
            "stderr: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(stderr.contains("warning"));
        assert!(stderr.contains("--quic-insecure"));
        let json: serde_json::Value =
            serde_json::from_slice(&out.stdout).expect("stdout must be pure JSON");
        assert_eq!(json["connection"]["transport"], "quic");
        assert_eq!(json["connection"]["path"], "direct");
        assert_eq!(json["connection"]["streams"], 1);
        assert!(json["connection"]["handshake_ms"].as_f64().unwrap() >= 0.0);
        assert!(json["end"]["sum_sent"]["bytes"].as_u64().unwrap() > 0);
        assert!(json["end"]["sum_received"]["bytes"].as_u64().unwrap() > 0);
    }

    let _ = server.kill().await;
}

#[cfg(feature = "web")]
async fn http_get(port: u16, path: &str, token: Option<&str>) -> String {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    let mut stream = tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .expect("web server accepts a connection");
    let auth = token
        .map(|token| format!("Authorization: Bearer {token}\r\n"))
        .unwrap_or_default();
    let request =
        format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\n{auth}Connection: close\r\n\r\n");
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut response = Vec::new();
    stream.read_to_end(&mut response).await.unwrap();
    String::from_utf8_lossy(&response).into_owned()
}

/// Reads the first `netsu web:` line and returns `(port, token)`.
#[cfg(feature = "web")]
async fn read_web_url(child: &mut tokio::process::Child) -> (u16, String) {
    use tokio::io::{AsyncBufReadExt, BufReader};

    let stdout = child.stdout.take().expect("stdout is piped");
    let mut lines = BufReader::new(stdout).lines();
    let line = tokio::time::timeout(std::time::Duration::from_secs(30), lines.next_line())
        .await
        .expect("the web server prints its URL")
        .expect("stdout is readable")
        .expect("stdout has a first line");
    let rest = line
        .strip_prefix("netsu web: http://127.0.0.1:")
        .unwrap_or_else(|| panic!("unexpected web line: {line}"));
    let (port, query) = rest.split_once("/?token=").expect("URL carries a token");
    let port: u16 = port.parse().expect("URL carries a port");
    assert_eq!(query.len(), 32, "token length: {query}");
    (port, query.to_string())
}

#[cfg(feature = "web")]
#[tokio::test]
async fn web_prints_a_tokenized_url_and_serves_state() {
    let mut child = Command::new(bin())
        .args(["web", "--listen", "127.0.0.1:0", "--token", "abc123"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .unwrap();

    use tokio::io::AsyncBufReadExt;

    let stdout = child.stdout.take().expect("stdout is piped");
    let mut lines = tokio::io::BufReader::new(stdout).lines();
    let line = tokio::time::timeout(std::time::Duration::from_secs(30), lines.next_line())
        .await
        .expect("the web server prints its URL")
        .expect("stdout is readable")
        .expect("stdout has a first line");
    let rest = line
        .strip_prefix("netsu web: http://127.0.0.1:")
        .expect("printed URL");
    let (port, token) = rest.split_once("/?token=").expect("URL carries a token");
    assert_eq!(token, "abc123");
    let port: u16 = port.parse().expect("URL carries a port");

    let authorized = http_get(port, "/api/v1/state", Some("abc123")).await;
    assert!(
        authorized.starts_with("HTTP/1.1 200"),
        "authorized response: {authorized}"
    );
    let unauthorized = http_get(port, "/api/v1/state", None).await;
    assert!(
        unauthorized.starts_with("HTTP/1.1 401"),
        "unauthorized response: {unauthorized}"
    );
    assert!(!unauthorized.contains("abc123"));

    let _ = child.kill().await;
}

#[cfg(feature = "web")]
#[tokio::test]
async fn web_generates_a_32_hex_token_when_none_is_given() {
    let mut child = Command::new(bin())
        .args(["web", "--listen", "127.0.0.1:0"])
        .env_remove("NETSU_WEB_TOKEN")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .unwrap();

    let (_port, token) = read_web_url(&mut child).await;
    assert_eq!(token.len(), 32);
    assert!(
        token
            .chars()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
    );

    let _ = child.kill().await;
}

#[cfg(feature = "web")]
#[tokio::test]
async fn web_reports_a_port_in_use() {
    let occupied = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = occupied.local_addr().unwrap().port();

    let out = Command::new(bin())
        .args(["web", "--listen", &format!("127.0.0.1:{port}")])
        .output()
        .await
        .unwrap();

    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.starts_with("netsu web: "), "stderr: {stderr}");
    drop(occupied);
}

#[test]
fn desktop_reports_a_missing_app() {
    // With an empty PATH and no sibling binary, `netsu desktop` must fail with the
    // install hint instead of panicking or hanging.
    let out = std::process::Command::new(bin())
        .arg("desktop")
        .env("PATH", "")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.starts_with("netsu desktop: cannot start"),
        "{stderr}"
    );
    assert!(
        stderr.contains("brew install --cask netsu-desktop"),
        "{stderr}"
    );
}

#[test]
fn update_from_a_build_tree_prints_a_manual_hint_and_runs_nothing() {
    // A cargo test binary lives under target/, which is an unknown channel, so
    // `netsu update` must print the release link and exit 0 without running anything.
    let out = std::process::Command::new(bin())
        .arg("update")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("installed via an unknown source"),
        "{stdout}"
    );
    assert!(
        stdout.contains("github.com/HuakunShen/netsu/releases"),
        "{stdout}"
    );
}
