//! The Run and Host forms as plain text fields, with no GPUI types so the logic is
//! unit-tested without a window.
//!
//! Each form holds the raw text of every field. [`RunForm::to_spec`] and
//! [`HostForm::to_spec`] parse the numbers (the error names the field), turn blank
//! optional fields into `None`, and then hand the spec to the control layer's own
//! `validate`, so the desktop app and `netsu web` reject exactly the same input.

use netsu::control::{HostSpec, InterfaceChoice, RunSpec, TransportKind};

/// The port a spec carries when the transport does not use one.
const DEFAULT_PORT: u16 = 5201;

const PORT_MESSAGE: &str = "Port must be a number from 1 to 65535";

/// The transports a host form offers: everything compiled in except `udp`, because a
/// tcp host already serves UDP tests.
pub fn host_transports(all: &[TransportKind]) -> Vec<TransportKind> {
    all.iter()
        .copied()
        .filter(|kind| *kind != TransportKind::Udp)
        .collect()
}

fn parse_port(text: &str) -> Result<u16, String> {
    match text.trim().parse::<u16>() {
        Ok(port) if port >= 1 => Ok(port),
        _ => Err(PORT_MESSAGE.to_string()),
    }
}

fn optional(text: &str) -> Option<String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// The first entry of the interface picker: no pin, the OS chooses the route.
pub const AUTOMATIC_INTERFACE: &str = "Automatic (the OS picks the route)";

/// The separator between an interface name and its address in the picker.
const INTERFACE_SEPARATOR: &str = "  ·  ";

/// One picker row for an interface: its name, then its IPv4 address.
pub fn interface_label(choice: &InterfaceChoice) -> String {
    format!("{}{INTERFACE_SEPARATOR}{}", choice.name, choice.ipv4)
}

/// The picker rows: automatic first, then every interface that has an address.
pub fn interface_choices(found: &[InterfaceChoice]) -> Vec<String> {
    std::iter::once(AUTOMATIC_INTERFACE.to_string())
        .chain(found.iter().map(interface_label))
        .collect()
}

/// The interface name a picker row stands for: empty for automatic, otherwise the name
/// before the separator.
pub fn interface_name_from_label(label: &str) -> String {
    if label == AUTOMATIC_INTERFACE {
        return String::new();
    }
    label
        .split(INTERFACE_SEPARATOR)
        .next()
        .unwrap_or_default()
        .to_string()
}

/// The raw text of the Run form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunForm {
    pub transport: TransportKind,
    pub target: String,
    pub port: String,
    pub duration_secs: String,
    pub parallel: String,
    pub reverse: bool,
    pub bandwidth: String,
    pub len: String,
    pub signal_url: String,
    /// The interface name to run over, or empty for the OS's own route.
    pub interface: String,
}

impl Default for RunForm {
    fn default() -> Self {
        Self {
            transport: TransportKind::Tcp,
            target: String::new(),
            port: "5201".to_string(),
            duration_secs: "10".to_string(),
            parallel: "1".to_string(),
            reverse: false,
            bandwidth: String::new(),
            len: String::new(),
            signal_url: String::new(),
            interface: String::new(),
        }
    }
}

impl RunForm {
    /// Iroh and WebRTC cannot be pinned to an interface; the other transports can.
    pub fn shows_interface(&self) -> bool {
        !self.transport.is_code_addressed()
    }

    /// Iroh and WebRTC are addressed by a code, so they have no port.
    pub fn shows_port(&self) -> bool {
        !self.transport.is_code_addressed()
    }

    /// Only UDP tests are paced by a target bandwidth.
    pub fn shows_bandwidth(&self) -> bool {
        self.transport == TransportKind::Udp
    }

    /// Only WebRTC talks to a signalling server.
    pub fn shows_signal_url(&self) -> bool {
        self.transport == TransportKind::Webrtc
    }

    pub fn target_label(&self) -> &'static str {
        match self.transport {
            TransportKind::Iroh => "Code or ticket",
            TransportKind::Webrtc => "Room code",
            _ => "Host",
        }
    }

    /// A note shown under the form for transports that need one.
    pub fn note(&self) -> Option<&'static str> {
        (self.transport == TransportKind::Quic).then_some("Server certificate is not verified.")
    }

    /// Parses the fields into a spec the control layer will accept, or returns the
    /// message to show next to the form.
    pub fn to_spec(&self) -> Result<RunSpec, String> {
        let port = if self.shows_port() {
            parse_port(&self.port)?
        } else {
            DEFAULT_PORT
        };
        let duration_secs = self
            .duration_secs
            .trim()
            .parse::<u32>()
            .map_err(|_| "Duration must be a whole number of seconds".to_string())?;
        let parallel = self
            .parallel
            .trim()
            .parse::<u32>()
            .map_err(|_| "Parallel streams must be a whole number".to_string())?;
        let spec = RunSpec {
            transport: self.transport,
            target: self.target.trim().to_string(),
            port,
            duration_secs,
            parallel,
            reverse: self.reverse,
            bandwidth: if self.shows_bandwidth() {
                optional(&self.bandwidth)
            } else {
                None
            },
            len: optional(&self.len),
            interface: if self.shows_interface() {
                optional(&self.interface)
            } else {
                None
            },
            signal_url: if self.shows_signal_url() {
                optional(&self.signal_url)
            } else {
                None
            },
        };
        spec.validate().map_err(|error| error.message)?;
        Ok(spec)
    }
}

/// The raw text of the Host form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostForm {
    pub transport: TransportKind,
    pub port: String,
    pub signal_url: String,
}

impl Default for HostForm {
    fn default() -> Self {
        Self {
            transport: TransportKind::Tcp,
            port: "5201".to_string(),
            signal_url: String::new(),
        }
    }
}

impl HostForm {
    pub fn shows_port(&self) -> bool {
        !self.transport.is_code_addressed()
    }

    pub fn shows_signal_url(&self) -> bool {
        self.transport == TransportKind::Webrtc
    }

    pub fn to_spec(&self) -> Result<HostSpec, String> {
        let port = if self.shows_port() {
            parse_port(&self.port)?
        } else {
            DEFAULT_PORT
        };
        let spec = HostSpec {
            transport: self.transport,
            port,
            signal_url: if self.shows_signal_url() {
                optional(&self.signal_url)
            } else {
                None
            },
        };
        spec.validate().map_err(|error| error.message)?;
        Ok(spec)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interface_picker_maps_rows_to_names_and_automatic_to_none() {
        let found = vec![InterfaceChoice {
            name: "en7".into(),
            ipv4: "192.168.6.10".parse().unwrap(),
            loopback: false,
        }];
        let rows = interface_choices(&found);
        assert_eq!(rows[0], AUTOMATIC_INTERFACE);
        assert_eq!(interface_name_from_label(&rows[0]), "");
        assert_eq!(interface_name_from_label(&rows[1]), "en7");
    }

    #[test]
    fn interface_is_carried_into_the_spec_only_for_socket_transports() {
        let tcp = RunForm {
            interface: "en0".into(),
            ..run_form(TransportKind::Tcp)
        };
        assert_eq!(tcp.to_spec().unwrap().interface.as_deref(), Some("en0"));
        let iroh = RunForm {
            interface: "en0".into(),
            ..run_form(TransportKind::Iroh)
        };
        assert_eq!(iroh.to_spec().unwrap().interface, None);
    }

    fn run_form(transport: TransportKind) -> RunForm {
        RunForm {
            transport,
            target: "192.0.2.1".into(),
            ..RunForm::default()
        }
    }

    #[test]
    fn defaults_make_a_valid_tcp_spec_once_a_target_is_set() {
        let spec = run_form(TransportKind::Tcp).to_spec().expect("valid");
        assert_eq!(spec.transport, TransportKind::Tcp);
        assert_eq!(spec.target, "192.0.2.1");
        assert_eq!(
            (spec.port, spec.duration_secs, spec.parallel),
            (5201, 10, 1)
        );
        assert!(!spec.reverse);
        assert_eq!(
            (spec.bandwidth, spec.len, spec.signal_url),
            (None, None, None)
        );
    }

    #[test]
    fn a_blank_target_is_an_error() {
        let form = RunForm::default();
        assert!(form.to_spec().is_err());
        let spaces = RunForm {
            target: "   ".into(),
            ..RunForm::default()
        };
        assert!(spaces.to_spec().is_err());
    }

    #[test]
    fn a_bad_port_names_the_field() {
        let form = RunForm {
            port: "abc".into(),
            ..run_form(TransportKind::Tcp)
        };
        assert_eq!(
            form.to_spec().unwrap_err(),
            "Port must be a number from 1 to 65535"
        );
        for bad in ["0", "65536", "-1", ""] {
            let form = RunForm {
                port: bad.into(),
                ..run_form(TransportKind::Tcp)
            };
            assert_eq!(form.to_spec().unwrap_err(), PORT_MESSAGE, "port {bad:?}");
        }
        let host = HostForm {
            port: "abc".into(),
            ..HostForm::default()
        };
        assert_eq!(host.to_spec().unwrap_err(), PORT_MESSAGE);
    }

    #[test]
    fn bad_numbers_name_their_fields() {
        let duration = RunForm {
            duration_secs: "ten".into(),
            ..run_form(TransportKind::Tcp)
        };
        assert!(duration.to_spec().unwrap_err().starts_with("Duration"));
        let parallel = RunForm {
            parallel: "x".into(),
            ..run_form(TransportKind::Tcp)
        };
        assert!(parallel.to_spec().unwrap_err().starts_with("Parallel"));
        // Range errors come from the control layer's own validation.
        let zero = RunForm {
            duration_secs: "0".into(),
            ..run_form(TransportKind::Tcp)
        };
        assert!(zero.to_spec().unwrap_err().contains("duration"));
    }

    #[test]
    fn iroh_hides_the_port_and_labels_the_target() {
        let form = run_form(TransportKind::Iroh);
        assert!(!form.shows_port());
        assert_eq!(form.target_label(), "Code or ticket");
        // A stale invalid port text does not block a transport that has no port.
        let stale = RunForm {
            port: "abc".into(),
            ..form
        };
        assert!(stale.to_spec().is_ok());
        assert!(run_form(TransportKind::Tcp).shows_port());
        assert_eq!(run_form(TransportKind::Tcp).target_label(), "Host");
        assert_eq!(run_form(TransportKind::Webrtc).target_label(), "Room code");
        assert!(!run_form(TransportKind::Webrtc).shows_port());
    }

    #[test]
    fn udp_shows_bandwidth_and_blank_becomes_none() {
        let mut form = run_form(TransportKind::Udp);
        assert!(form.shows_bandwidth());
        assert!(!run_form(TransportKind::Tcp).shows_bandwidth());
        assert_eq!(form.to_spec().unwrap().bandwidth, None);
        form.bandwidth = " 5M ".into();
        assert_eq!(form.to_spec().unwrap().bandwidth.as_deref(), Some("5M"));
        form.bandwidth = "fast".into();
        assert!(form.to_spec().unwrap_err().contains("bandwidth"));
        // Hidden fields never leak into the spec.
        let tcp = RunForm {
            bandwidth: "5M".into(),
            ..run_form(TransportKind::Tcp)
        };
        assert_eq!(tcp.to_spec().unwrap().bandwidth, None);
    }

    #[test]
    fn signal_url_is_webrtc_only_and_optional() {
        let mut form = run_form(TransportKind::Webrtc);
        assert!(form.shows_signal_url());
        assert_eq!(form.to_spec().unwrap().signal_url, None);
        form.signal_url = "wss://signal.example/ws".into();
        assert_eq!(
            form.to_spec().unwrap().signal_url.as_deref(),
            Some("wss://signal.example/ws")
        );
        let tcp = RunForm {
            signal_url: "x".into(),
            ..run_form(TransportKind::Tcp)
        };
        assert_eq!(tcp.to_spec().unwrap().signal_url, None);
    }

    #[test]
    fn quic_carries_the_certificate_note() {
        assert_eq!(
            run_form(TransportKind::Quic).note(),
            Some("Server certificate is not verified.")
        );
        assert_eq!(run_form(TransportKind::Tcp).note(), None);
    }

    #[test]
    fn host_form_never_offers_or_accepts_udp() {
        let all = TransportKind::compiled();
        assert!(all.contains(&TransportKind::Udp));
        let offered = host_transports(&all);
        assert!(!offered.contains(&TransportKind::Udp));
        assert!(offered.contains(&TransportKind::Tcp));
        let udp = HostForm {
            transport: TransportKind::Udp,
            ..HostForm::default()
        };
        assert!(udp.to_spec().is_err());
    }

    #[test]
    fn host_form_visibility_and_spec() {
        let tcp = HostForm::default();
        assert!(tcp.shows_port());
        assert!(!tcp.shows_signal_url());
        assert_eq!(tcp.to_spec().unwrap().port, 5201);
        let webrtc = HostForm {
            transport: TransportKind::Webrtc,
            ..HostForm::default()
        };
        assert!(!webrtc.shows_port());
        assert!(webrtc.shows_signal_url());
        assert_eq!(webrtc.to_spec().unwrap().signal_url, None);
    }
}
