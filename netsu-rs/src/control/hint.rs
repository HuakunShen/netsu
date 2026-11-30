//! Human-facing hints shared by every netsu front-end: the machine's
//! reachable IPv4 addresses and the copy-paste `netsu client ...` command a
//! host prints for its peer.

/// Active (operationally-up, non-loopback) IPv4 addresses on this host, sorted
/// and deduplicated. Used to build client commands when a server is bound to
/// the wildcard address. Empty when no such address exists (e.g. offline).
pub fn active_ipv4s() -> Vec<String> {
    let Ok(interfaces) = if_addrs::get_if_addrs() else {
        return Vec::new();
    };
    let mut ips: Vec<String> = interfaces
        .iter()
        .filter(|iface| iface.is_oper_up() && !iface.is_loopback())
        .filter_map(|iface| match iface.ip() {
            std::net::IpAddr::V4(v4) if !v4.is_unspecified() => Some(v4.to_string()),
            _ => None,
        })
        .collect();
    ips.sort();
    ips.dedup();
    ips
}

/// Quote a value for safe copy-paste into a shell command. Values made only of
/// safe characters pass through unchanged; everything else is single-quoted.
pub fn shell_arg(value: &str) -> String {
    if !value.is_empty()
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ':' | '/'))
    {
        value.into()
    } else {
        format!("'{}'", value.replace('\'', "'\\''"))
    }
}

/// The `--stun <url>` fragment for a WebRTC client command, or `--no-stun`.
#[cfg(feature = "webrtc")]
pub fn webrtc_stun_args(urls: &[String]) -> String {
    if urls.is_empty() {
        return " --no-stun".into();
    }
    urls.iter()
        .map(|url| format!(" --stun {}", shell_arg(url)))
        .collect()
}

/// A copy-paste `netsu client` command for a server that just started. `peer`
/// is a host/IP for tcp/ws/quic, or a code/ticket for iroh/webrtc.
///
/// `peer` and `signal_url` are shell-quoted here. `quic_trust` is a pre-quoted
/// fragment (e.g. `--quic-ca '/path with spaces'`) and is spliced verbatim: the
/// caller is responsible for shell-quoting it if it contains spaces.
/// `rendezkey_url` is the iroh-only `--rendezkey-url` fragment and is shell-quoted.
pub fn client_command_line(
    transport: &str,
    port: u16,
    peer: &str,
    quic_trust: Option<&str>,
    signal_url: Option<&str>,
    rendezkey_url: Option<&str>,
) -> String {
    let peer = shell_arg(peer);
    let args = match transport {
        "iroh" => match rendezkey_url {
            Some(url) => format!("--iroh {peer} --rendezkey-url {}", shell_arg(url)),
            None => format!("--iroh {peer}"),
        },
        "webrtc" => format!(
            "--webrtc {peer} --signal-url {}",
            shell_arg(signal_url.unwrap_or("<url>"))
        ),
        "ws" => format!("{peer} -p {port} --ws"),
        "quic" => match quic_trust {
            Some(trust) => format!("{peer} -p {port} --quic {trust}"),
            None => format!("{peer} -p {port} --quic"),
        },
        _ => format!("{peer} -p {port}"),
    };
    format!("netsu client {args}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn client_command_lines_match_transport() {
        let cases = [
            (
                "tcp",
                5201,
                "192.168.1.5",
                None,
                None,
                None,
                "netsu client 192.168.1.5 -p 5201",
            ),
            (
                "ws",
                5201,
                "192.168.1.5",
                None,
                None,
                None,
                "netsu client 192.168.1.5 -p 5201 --ws",
            ),
            (
                "quic",
                5201,
                "192.168.1.5",
                Some("--quic-insecure"),
                None,
                None,
                "netsu client 192.168.1.5 -p 5201 --quic --quic-insecure",
            ),
            (
                "quic",
                5201,
                "192.168.1.5",
                Some("--quic-ca /etc/netsu/ca.pem"),
                None,
                None,
                "netsu client 192.168.1.5 -p 5201 --quic --quic-ca /etc/netsu/ca.pem",
            ),
            (
                "quic",
                5201,
                "192.168.1.5",
                Some("--quic-ca '/Library/Application Support/netsu/ca.pem'"),
                None,
                None,
                "netsu client 192.168.1.5 -p 5201 --quic --quic-ca '/Library/Application Support/netsu/ca.pem'",
            ),
            (
                "iroh",
                5201,
                "SAZN-KKVH",
                None,
                None,
                None,
                "netsu client --iroh SAZN-KKVH",
            ),
            (
                "iroh",
                5201,
                "SAZN-KKVH",
                None,
                None,
                Some("https://rendez.example.com"),
                "netsu client --iroh SAZN-KKVH --rendezkey-url https://rendez.example.com",
            ),
            (
                "webrtc",
                5201,
                "ABCD-1234",
                None,
                Some("https://signal.example.com"),
                None,
                "netsu client --webrtc ABCD-1234 --signal-url https://signal.example.com",
            ),
        ];
        for (transport, port, peer, quic_trust, signal_url, rendezkey_url, expected) in cases {
            assert_eq!(
                client_command_line(transport, port, peer, quic_trust, signal_url, rendezkey_url),
                expected
            );
        }
    }

    #[test]
    fn active_ipv4s_are_non_loopback() {
        let ips = active_ipv4s();
        if ips.is_empty() {
            return; // offline host — nothing to assert
        }
        for ip in &ips {
            let v4: std::net::Ipv4Addr = ip.parse().expect("active_ipv4s yields IPv4 only");
            assert!(!v4.is_loopback() && !v4.is_unspecified());
        }
    }

    #[cfg(feature = "webrtc")]
    #[test]
    fn webrtc_hint_quotes_ipv6_stun_urls_for_the_shell() {
        let urls = [
            "stun:stun.example:3478".into(),
            "stun:[2001:db8::1]:3478".into(),
        ];
        assert_eq!(
            webrtc_stun_args(&urls),
            " --stun stun:stun.example:3478 --stun 'stun:[2001:db8::1]:3478'"
        );
    }
}
