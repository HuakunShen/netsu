//! Default endpoints for netsu's WebRTC transport and their environment
//! overrides. Shared by the CLI, the TUI, `netsu web` and the desktop app so
//! every front-end offers the same signal URL and STUN list.

/// Public netsu signaling service used when `NETSU_SIGNAL_URL` is unset.
pub const DEFAULT_SIGNAL_URL: &str = "https://rendez-key.xc.huakun.tech/v1/signal";

/// Cloudflare's public STUN server, used when `NETSU_STUN_URLS` is unset.
pub const DEFAULT_STUN_URL: &str = "stun:stun.cloudflare.com:3478";

/// Split a comma-separated STUN list, trimming entries and dropping blanks.
/// An empty value therefore disables STUN discovery.
pub fn parse_stun_urls(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(str::trim)
        .filter(|url| !url.is_empty())
        .map(str::to_owned)
        .collect()
}

/// The WebRTC signaling URL: `NETSU_SIGNAL_URL` when set, else
/// [`DEFAULT_SIGNAL_URL`].
pub fn signal_url() -> String {
    signal_url_with(|name| std::env::var(name).ok())
}

/// The STUN URL list: `NETSU_STUN_URLS` when set (an empty value means no
/// STUN), else [`DEFAULT_STUN_URL`].
pub fn stun_urls() -> Vec<String> {
    stun_urls_with(|name| std::env::var(name).ok())
}

fn signal_url_with(lookup: impl Fn(&str) -> Option<String>) -> String {
    lookup("NETSU_SIGNAL_URL").unwrap_or_else(|| DEFAULT_SIGNAL_URL.to_string())
}

fn stun_urls_with(lookup: impl Fn(&str) -> Option<String>) -> Vec<String> {
    parse_stun_urls(&lookup("NETSU_STUN_URLS").unwrap_or_else(|| DEFAULT_STUN_URL.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signal_url_prefers_environment() {
        assert_eq!(
            signal_url_with(|name| match name {
                "NETSU_SIGNAL_URL" => Some("http://127.0.0.1:18787/v1/signal".into()),
                _ => None,
            }),
            "http://127.0.0.1:18787/v1/signal"
        );
        assert_eq!(signal_url_with(|_| None), DEFAULT_SIGNAL_URL);
    }

    #[test]
    fn empty_stun_environment_disables_stun() {
        assert_eq!(
            stun_urls_with(|name| match name {
                "NETSU_STUN_URLS" => Some(" stun:a.example:3478, ,stun:b.example:53 ".into()),
                _ => None,
            }),
            vec!["stun:a.example:3478", "stun:b.example:53"]
        );
        assert!(
            stun_urls_with(|name| match name {
                "NETSU_STUN_URLS" => Some(String::new()),
                _ => None,
            })
            .is_empty()
        );
        assert_eq!(stun_urls_with(|_| None), vec![DEFAULT_STUN_URL.to_string()]);
    }

    #[test]
    fn stun_field_splits_trims_and_drops_empty_values() {
        assert_eq!(
            parse_stun_urls(" stun:a.example:3478, ,stun:b.example:53 "),
            vec!["stun:a.example:3478", "stun:b.example:53"]
        );
    }
}
