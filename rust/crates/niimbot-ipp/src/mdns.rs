//! Best-effort mDNS/Bonjour advertisement of the IPP service.
//!
//! With the `mdns` feature (default) the server registers
//! `_ipp._tcp.local.` through `mdns-sd`; without it the CLI prints the
//! `ipp://...` URL so the printer can be added by address.

use std::net::IpAddr;

/// Keeps the mDNS registration alive; dropping it unregisters the service.
pub struct MdnsGuard {
    #[cfg(feature = "mdns")]
    daemon: mdns_sd::ServiceDaemon,
    #[cfg(feature = "mdns")]
    fullname: String,
}

impl MdnsGuard {
    /// Unregister the service now.
    pub fn unregister(self) {
        #[cfg(feature = "mdns")]
        {
            let _ = self.daemon.unregister(&self.fullname);
        }
    }
}

impl std::fmt::Debug for MdnsGuard {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("MdnsGuard")
    }
}

#[cfg(any(feature = "mdns", test))]
fn hostname() -> String {
    let raw = std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_else(|_| "niimbot-ipp".to_string());
    let label: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let label = label.trim_matches('-').to_string();
    if label.is_empty() {
        "niimbot-ipp".to_string()
    } else {
        label
    }
}

/// Advertise `_ipp._tcp` for `port` on `ip`.
///
/// `path` is the HTTP resource path (`/ipp/print`), `printer_name` the
/// Bonjour service instance name and `pdl` the comma separated document
/// formats.
#[allow(clippy::too_many_arguments)]
pub fn advertise(
    printer_name: &str,
    port: u16,
    path: &str,
    ip: IpAddr,
    pdl: &str,
) -> Result<MdnsGuard, String> {
    #[cfg(feature = "mdns")]
    {
        use std::collections::HashMap;

        let daemon = mdns_sd::ServiceDaemon::new()
            .map_err(|e| format!("cannot start mDNS: {e}"))?;
        let host = format!("{}.local.", hostname());
        let mut properties = HashMap::new();
        properties.insert("txtvers".to_string(), "1".to_string());
        properties.insert("qtotal".to_string(), "1".to_string());
        properties.insert(
            "rp".to_string(),
            path.trim_start_matches('/').to_string(),
        );
        properties.insert("ty".to_string(), printer_name.to_string());
        properties.insert("product".to_string(), "(NIIMBOT IPP Bridge)".to_string());
        properties.insert("pdl".to_string(), pdl.to_string());
        properties.insert("note".to_string(), "Local NIIMBOT IPP bridge".to_string());
        properties.insert("adminurl".to_string(), format!("http://{ip}:{port}/"));
        properties.insert("priority".to_string(), "0".to_string());

        let service = mdns_sd::ServiceInfo::new(
            "_ipp._tcp.local.",
            printer_name,
            &host,
            ip,
            port,
            properties,
        )
        .map_err(|e| format!("cannot build the mDNS service: {e}"))?;
        let fullname = service.get_fullname().to_string();
        daemon
            .register(service)
            .map_err(|e| format!("cannot register mDNS service: {e}"))?;
        Ok(MdnsGuard { daemon, fullname })
    }
    #[cfg(not(feature = "mdns"))]
    {
        let _ = (printer_name, port, path, ip, pdl);
        Err("built without the mdns feature".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hostname_is_a_dns_label() {
        let label = hostname();
        assert!(!label.is_empty());
        assert!(!label.starts_with('-'));
        assert!(!label.ends_with('-'));
        assert!(label
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'));
    }
}
