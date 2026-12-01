//! Pins a client's sockets to one network interface, so a test can run over Wi-Fi or over
//! Ethernet on a machine that has both.
//!
//! The socket is bound to the device (`IP_BOUND_IF` on macOS, `SO_BINDTODEVICE` on Linux)
//! and its source address is the interface's IPv4 address. The kernel therefore cannot send
//! the traffic out of a different interface, even when the destination is reachable through
//! several. Platforms without a device binding return an error rather than ignoring the
//! choice.

use std::io;
use std::net::{Ipv4Addr, SocketAddr};

use if_addrs::IfAddr;
use serde::{Deserialize, Serialize};
use tokio::net::TcpStream;

use crate::error::{NetsuError, Result, SetupPhase};

/// A named interface a test is pinned to, with the IPv4 address its sockets bind to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalInterface {
    pub name: String,
    pub index: u32,
    pub addr: Ipv4Addr,
}

/// One row of the interface picker: a named interface and its first IPv4 address.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InterfaceChoice {
    pub name: String,
    pub ipv4: Ipv4Addr,
    pub loopback: bool,
}

/// Every interface that has an IPv4 address, one row per name, in the order the OS lists them.
pub fn list_interfaces() -> Vec<InterfaceChoice> {
    let Ok(all) = if_addrs::get_if_addrs() else {
        return Vec::new();
    };
    let mut choices: Vec<InterfaceChoice> = Vec::new();
    for iface in all {
        let IfAddr::V4(v4) = iface.addr else {
            continue;
        };
        if choices.iter().any(|choice| choice.name == iface.name) {
            continue;
        }
        choices.push(InterfaceChoice {
            name: iface.name,
            ipv4: v4.ip,
            loopback: v4.ip.is_loopback(),
        });
    }
    choices
}

impl LocalInterface {
    /// Finds `name` among the system's interfaces and returns the binding it needs. Fails
    /// before any socket is opened when the name is unknown or has no IPv4 address.
    pub fn resolve(name: &str) -> Result<Self> {
        let all = if_addrs::get_if_addrs()
            .map_err(|error| interface_error(name, format!("cannot list interfaces: {error}")))?;
        let addr = all.iter().find_map(|iface| match &iface.addr {
            IfAddr::V4(v4) if iface.name == name => Some(v4.ip),
            _ => None,
        });
        let Some(addr) = addr else {
            return Err(interface_error(
                name,
                "no interface with this name has an IPv4 address",
            ));
        };
        Ok(LocalInterface {
            name: name.to_string(),
            index: interface_index(name)?,
            addr,
        })
    }
}

fn interface_error(name: &str, detail: impl Into<String>) -> NetsuError {
    NetsuError::Setup {
        transport: "interface",
        phase: SetupPhase::Resolve,
        detail: format!("{name}: {}", detail.into()),
    }
}

#[cfg(unix)]
fn interface_index(name: &str) -> Result<u32> {
    let c_name = std::ffi::CString::new(name)
        .map_err(|_| interface_error(name, "the name contains a NUL byte"))?;
    // SAFETY: `c_name` is a valid NUL-terminated string that outlives the call.
    let index = unsafe { libc::if_nametoindex(c_name.as_ptr()) };
    if index == 0 {
        Err(interface_error(name, "no such interface"))
    } else {
        Ok(index)
    }
}

#[cfg(not(unix))]
fn interface_index(name: &str) -> Result<u32> {
    Err(interface_error(
        name,
        "pinning a test to an interface is not supported on this platform yet",
    ))
}

#[cfg(target_os = "macos")]
fn bind_device(fd: std::os::fd::RawFd, iface: &LocalInterface) -> io::Result<()> {
    let index = iface.index as libc::c_uint;
    // SAFETY: the option value is a `c_uint` that lives for the whole call, and the length
    // passed is its exact size.
    let rc = unsafe {
        libc::setsockopt(
            fd,
            libc::IPPROTO_IP,
            libc::IP_BOUND_IF,
            (&index as *const libc::c_uint).cast(),
            std::mem::size_of::<libc::c_uint>() as libc::socklen_t,
        )
    };
    if rc == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

#[cfg(any(target_os = "linux", target_os = "android"))]
fn bind_device(fd: std::os::fd::RawFd, iface: &LocalInterface) -> io::Result<()> {
    let name = iface.name.as_bytes();
    // SAFETY: `name` is a byte slice that lives for the whole call, and the length passed is
    // its exact length.
    let rc = unsafe {
        libc::setsockopt(
            fd,
            libc::SOL_SOCKET,
            libc::SO_BINDTODEVICE,
            name.as_ptr().cast(),
            name.len() as libc::socklen_t,
        )
    };
    if rc == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

#[cfg(all(
    unix,
    not(any(target_os = "macos", target_os = "linux", target_os = "android"))
))]
fn bind_device(_fd: std::os::fd::RawFd, iface: &LocalInterface) -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        format!(
            "pinning to {} is not supported on this platform yet",
            iface.name
        ),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_interface_fails_before_any_socket_is_opened() {
        let error = LocalInterface::resolve("netsu-no-such-iface0").unwrap_err();
        assert!(error.to_string().contains("netsu-no-such-iface0"));
    }

    #[test]
    fn listed_interfaces_have_unique_names() {
        let choices = list_interfaces();
        let mut names: Vec<String> = choices.iter().map(|choice| choice.name.clone()).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), choices.len());
    }

    #[test]
    fn every_listed_interface_resolves_to_the_address_it_lists() {
        for choice in list_interfaces() {
            let iface = LocalInterface::resolve(&choice.name).expect("listed interface resolves");
            assert_eq!(iface.addr, choice.ipv4);
        }
    }
}

/// A UDP socket bound to the interface's address, with the device pinned. Used for UDP data
/// streams and as the QUIC endpoint socket. Non-blocking, ready for tokio.
#[cfg(unix)]
pub fn bind_udp(iface: &LocalInterface) -> io::Result<std::net::UdpSocket> {
    use std::os::fd::AsRawFd;

    use socket2::{Domain, Protocol, Socket, Type};

    let socket = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    bind_device(socket.as_raw_fd(), iface)?;
    socket.bind(&SocketAddr::new(iface.addr.into(), 0).into())?;
    socket.set_nonblocking(true)?;
    Ok(socket.into())
}

/// Opens a TCP connection to `host:port` from the interface. Each IPv4 address the host
/// resolves to is tried in turn, as `TcpStream::connect` does.
#[cfg(unix)]
pub async fn connect_tcp(host: &str, port: u16, iface: &LocalInterface) -> io::Result<TcpStream> {
    use std::os::fd::AsRawFd;

    let mut last_error = None;
    for remote in tokio::net::lookup_host((host, port)).await? {
        if !remote.is_ipv4() {
            continue;
        }
        let socket = tokio::net::TcpSocket::new_v4()?;
        bind_device(socket.as_raw_fd(), iface)?;
        socket.bind(SocketAddr::new(iface.addr.into(), 0))?;
        match socket.connect(remote).await {
            Ok(stream) => return Ok(stream),
            Err(error) => last_error = Some(error),
        }
    }
    Err(last_error.unwrap_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            format!("{host} has no IPv4 address to reach over {}", iface.name),
        )
    }))
}

#[cfg(not(unix))]
pub fn bind_udp(iface: &LocalInterface) -> io::Result<std::net::UdpSocket> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        format!(
            "pinning to {} is not supported on this platform yet",
            iface.name
        ),
    ))
}

#[cfg(not(unix))]
pub async fn connect_tcp(_host: &str, _port: u16, iface: &LocalInterface) -> io::Result<TcpStream> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        format!(
            "pinning to {} is not supported on this platform yet",
            iface.name
        ),
    ))
}
