//! Server configuration.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};

/// Where print jobs go.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum BackendKind {
    /// Virtual printer (`niimbot-mock`): print through the real session state
    /// machine and record the resulting rows in memory.
    #[default]
    Mock,
    /// Bluetooth LE printer, selected by address or advertised-name substring.
    #[cfg(feature = "ble")]
    Ble {
        /// BLE address (Windows) / peripheral id (macOS), or a name substring.
        address: String,
    },
    /// Classic SPP / USB CDC serial printer (e.g. Windows `COM11`).
    #[cfg(feature = "serial")]
    Serial {
        /// OS port name.
        port: String,
    },
}

/// Everything the IPP server needs to know.
#[derive(Debug, Clone)]
pub struct Config {
    /// Address the HTTP listener binds to.
    pub addr: SocketAddr,
    /// Printhead width in dots.
    pub width: u16,
    /// Printer resolution in dots per inch.
    pub dpi: u32,
    /// Reject documents taller than this many dots.
    pub max_height: u32,
    /// Default label length along the feed, in millimetres (advertised as the
    /// default IPP media size together with the head width).
    pub label_height_mm: u32,
    /// Print destination.
    pub backend: BackendKind,
    /// Largest accepted HTTP body (IPP message + document).
    pub max_body: usize,
    /// Human-readable printer name.
    pub printer_name: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            addr: SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 631),
            width: 142,
            dpi: 300,
            max_height: 2000,
            label_height_mm: 40,
            backend: BackendKind::Mock,
            max_body: 32 * 1024 * 1024,
            printer_name: "NIIMBOT D11 Pro".into(),
        }
    }
}

impl Config {
    /// URI clients should use for this server.
    pub fn printer_uri(&self) -> String {
        let host = if self.addr.ip().is_unspecified() {
            "127.0.0.1".to_string()
        } else if self.addr.is_ipv6() {
            format!("[{}]", self.addr.ip())
        } else {
            self.addr.ip().to_string()
        };
        format!("ipp://{host}:{}/ipp/print", self.addr.port())
    }

    /// Label width in millimetres, rounded for display.
    pub fn width_mm(&self) -> f64 {
        f64::from(self.width) * 25.4 / f64::from(self.dpi)
    }

    /// Maximum label height in millimetres.
    pub fn max_height_mm(&self) -> f64 {
        f64::from(self.max_height) * 25.4 / f64::from(self.dpi)
    }

    /// Label length along the feed in dots for the default media size.
    pub fn label_height_dots(&self) -> u32 {
        (u64::from(self.label_height_mm) * u64::from(self.dpi) / 25)
            .try_into()
            .unwrap_or(u32::MAX)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_uri_is_local_ipp() {
        assert_eq!(Config::default().printer_uri(), "ipp://127.0.0.1:631/ipp/print");
    }

    #[test]
    fn unspecified_bind_still_reports_loopback_uri() {
        let config = Config {
            addr: "0.0.0.0:1631".parse().unwrap(),
            ..Config::default()
        };
        assert_eq!(config.printer_uri(), "ipp://127.0.0.1:1631/ipp/print");
    }

    #[test]
    fn mm_helpers_match_geometry() {
        let config = Config::default();
        assert!((config.width_mm() - 12.022).abs() < 0.01);
        assert!((config.max_height_mm() - 169.33).abs() < 0.01);
    }
}
