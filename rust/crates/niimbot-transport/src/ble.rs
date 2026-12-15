//! BLE transport (Windows WinRT, macOS CoreBluetooth) via `btleplug`.
//!
//! NIIMBOT printers expose a single GATT characteristic that is both
//! writable and notifying. The known UUIDs are
//! `e7810a71-73ae-499d-8c15-faa9aef0c3f2` (service) and
//! `bef8d6c9-9c21-4c9e-b632-bd58c1009f9f` (characteristic); because models
//! vary, discovery also falls back to "NOTIFY + WRITE_WITHOUT_RESPONSE".
//!
//! Enable with the `ble` feature.

use std::fmt;
use std::pin::Pin;
use std::time::Duration;

use async_trait::async_trait;
use btleplug::api::{
    Central, CharPropFlags, Characteristic, Manager as _, Peripheral as _, ScanFilter,
    ValueNotification, WriteType,
};
use btleplug::platform::{Adapter, Manager, Peripheral};
use futures::stream::Stream;
use futures::StreamExt;

use crate::transport::{Transport, TransportError};

/// Known NIIMBOT GATT service UUID.
pub const NIIMBOT_SERVICE_UUID: &str = "e7810a71-73ae-499d-8c15-faa9aef0c3f2";
/// Known NIIMBOT GATT characteristic UUID (write + notify).
pub const NIIMBOT_CHARACTERISTIC_UUID: &str = "bef8d6c9-9c21-4c9e-b632-bd58c1009f9f";
/// Conservative ATT payload size used before the printer reports its limit.
pub const DEFAULT_CHUNK_SIZE: usize = 20;

/// Model name prefixes used to recognise printers that do not advertise the
/// NIIMBOT service UUID (see `analysis/printerList.json`).
const MODEL_PREFIXES: &[&str] = &[
    "B1", "B3S", "B4", "B18", "B21", "C1", "D11", "D101", "D110", "H1", "K2", "K3", "K4", "M2",
    "M3", "N1", "P1", "T8",
];

/// Heuristic: does this advertised name look like a NIIMBOT printer?
///
/// Accepts anything containing `NIIMBOT`/`NIIM`, or a known model prefix
/// followed by a separator or the end of the name (`D11 Pro_1234`, `B1`).
pub fn is_niimbot_name(name: &str) -> bool {
    let upper = name.trim().to_ascii_uppercase();
    if upper.contains("NIIMBOT") || upper.contains("NIIM") {
        return true;
    }
    MODEL_PREFIXES.iter().any(|prefix| {
        upper.strip_prefix(prefix).is_some_and(|rest| {
            rest.is_empty() || rest.starts_with(|c: char| !c.is_ascii_alphanumeric())
        })
    })
}

/// BLE tuning.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BtleConfig {
    /// Timeout for connect and GATT discovery (WinRT discovery can hang).
    pub connect_timeout: Duration,
    /// Bytes per GATT write; raise it once the MTU / printer limit is known.
    pub chunk_size: usize,
    /// Pause between writes (the printer's packet interval).
    pub packet_interval: Duration,
}

impl Default for BtleConfig {
    fn default() -> Self {
        Self {
            connect_timeout: Duration::from_secs(10),
            chunk_size: DEFAULT_CHUNK_SIZE,
            packet_interval: Duration::ZERO,
        }
    }
}

/// Errors from BLE discovery and connection.
#[derive(Debug)]
pub enum BleError {
    /// btleplug / platform error.
    Btle(btleplug::Error),
    /// No Bluetooth adapter is available.
    NoAdapter,
    /// No characteristic supports notify + write.
    NoWritableCharacteristic,
}

impl fmt::Display for BleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BleError::Btle(err) => write!(f, "bluetooth error: {err}"),
            BleError::NoAdapter => f.write_str("no bluetooth adapter"),
            BleError::NoWritableCharacteristic => {
                f.write_str("no notify + write characteristic found")
            }
        }
    }
}

impl std::error::Error for BleError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            BleError::Btle(err) => Some(err),
            _ => None,
        }
    }
}

impl From<btleplug::Error> for BleError {
    fn from(err: btleplug::Error) -> Self {
        Self::Btle(err)
    }
}

/// A printer seen during a BLE scan.
#[derive(Debug, Clone)]
pub struct DiscoveredPrinter {
    /// Platform peripheral id (string form, stable per OS).
    pub id: String,
    /// Advertised name.
    pub name: String,
    /// Advertisement RSSI.
    pub rssi: Option<i16>,
    /// Bluetooth address (Windows) / opaque id (macOS).
    pub address: String,
    /// Advertised service UUIDs.
    pub services: Vec<String>,
    peripheral: Peripheral,
}

impl DiscoveredPrinter {
    /// The platform peripheral id.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Whether the advertisement carried the known NIIMBOT service UUID.
    pub fn has_niimbot_service(&self) -> bool {
        self.services
            .iter()
            .any(|uuid| uuid.eq_ignore_ascii_case(NIIMBOT_SERVICE_UUID))
    }

    /// Connect, discover the GATT characteristic and subscribe to notifications.
    pub async fn connect(self, config: BtleConfig) -> Result<BtleTransport, BleError> {
        BtleTransport::connect(self.peripheral, config).await
    }
}

/// Scan for NIIMBOT-like BLE devices for `duration` and return them sorted by name.
pub async fn scan(duration: Duration) -> Result<Vec<DiscoveredPrinter>, BleError> {
    let manager = Manager::new().await?;
    let adapters = manager.adapters().await?;
    let adapter = adapters.into_iter().next().ok_or(BleError::NoAdapter)?;
    scan_on(&adapter, duration).await
}

async fn scan_on(
    adapter: &Adapter,
    duration: Duration,
) -> Result<Vec<DiscoveredPrinter>, BleError> {
    adapter.start_scan(ScanFilter::default()).await?;
    tokio::time::sleep(duration).await;
    let mut found = Vec::new();
    for peripheral in adapter.peripherals().await? {
        let Some(properties) = peripheral.properties().await? else {
            continue;
        };
        let name = properties
            .local_name
            .clone()
            .or_else(|| properties.advertisement_name.clone())
            .unwrap_or_default();
        let services: Vec<String> = properties
            .services
            .iter()
            .map(ToString::to_string)
            .collect();
        let has_service = services
            .iter()
            .any(|uuid| uuid.eq_ignore_ascii_case(NIIMBOT_SERVICE_UUID));
        if has_service || is_niimbot_name(&name) {
            found.push(DiscoveredPrinter {
                id: peripheral.id().to_string(),
                name,
                rssi: properties.rssi,
                address: properties.address.to_string(),
                services,
                peripheral,
            });
        }
    }
    adapter.stop_scan().await?;
    found.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(found)
}

/// Pick the printer characteristic: known UUID first, then capabilities.
fn pick_characteristic(
    characteristics: &std::collections::BTreeSet<Characteristic>,
) -> Option<Characteristic> {
    if let Some(known) = characteristics.iter().find(|c| {
        c.uuid
            .to_string()
            .eq_ignore_ascii_case(NIIMBOT_CHARACTERISTIC_UUID)
    }) {
        return Some(known.clone());
    }
    if let Some(writable) = characteristics.iter().find(|c| {
        c.properties
            .contains(CharPropFlags::NOTIFY | CharPropFlags::WRITE_WITHOUT_RESPONSE)
    }) {
        return Some(writable.clone());
    }
    characteristics
        .iter()
        .find(|c| {
            c.properties
                .contains(CharPropFlags::NOTIFY | CharPropFlags::WRITE)
        })
        .cloned()
}

/// BLE GATT transport: write chunks to the characteristic, read notifications.
pub struct BtleTransport {
    peripheral: Peripheral,
    characteristic: Characteristic,
    notifications: Pin<Box<dyn Stream<Item = ValueNotification> + Send>>,
    write_type: WriteType,
    chunk_size: usize,
    packet_interval: Duration,
}

impl fmt::Debug for BtleTransport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BtleTransport")
            .field("characteristic", &self.characteristic.uuid.to_string())
            .field("write_type", &self.write_type)
            .field("chunk_size", &self.chunk_size)
            .field("packet_interval", &self.packet_interval)
            .finish_non_exhaustive()
    }
}

impl BtleTransport {
    /// Connect to `peripheral`, subscribe to notifications and prepare writes.
    pub async fn connect(peripheral: Peripheral, config: BtleConfig) -> Result<Self, BleError> {
        if !peripheral.is_connected().await? {
            peripheral
                .connect_with_timeout(config.connect_timeout)
                .await?;
        }
        peripheral
            .discover_services_with_timeout(config.connect_timeout)
            .await?;
        let characteristic = pick_characteristic(&peripheral.characteristics())
            .ok_or(BleError::NoWritableCharacteristic)?;
        // Subscribe before the first write so no early response is lost.
        peripheral.subscribe(&characteristic).await?;
        let notifications = peripheral.notifications().await?;
        let write_type = if characteristic
            .properties
            .contains(CharPropFlags::WRITE_WITHOUT_RESPONSE)
        {
            WriteType::WithoutResponse
        } else {
            WriteType::WithResponse
        };
        Ok(Self {
            peripheral,
            characteristic,
            notifications,
            write_type,
            chunk_size: config.chunk_size.max(1),
            packet_interval: config.packet_interval,
        })
    }

    /// Bytes per GATT write.
    pub fn chunk_size(&self) -> usize {
        self.chunk_size
    }

    /// Set the bytes per GATT write (after MTU negotiation or status query).
    pub fn set_chunk_size(&mut self, chunk_size: usize) {
        self.chunk_size = chunk_size.max(1);
    }

    /// Pause between GATT writes.
    pub fn packet_interval(&self) -> Duration {
        self.packet_interval
    }

    /// Set the pause between GATT writes.
    pub fn set_packet_interval(&mut self, interval: Duration) {
        self.packet_interval = interval;
    }

    /// Disconnect from the printer.
    pub async fn disconnect(&mut self) -> Result<(), BleError> {
        self.peripheral.disconnect().await.map_err(BleError::Btle)
    }
}

#[async_trait]
impl Transport for BtleTransport {
    async fn write(&mut self, data: &[u8]) -> Result<(), TransportError> {
        for chunk in data.chunks(self.chunk_size) {
            self.peripheral
                .write(&self.characteristic, chunk, self.write_type)
                .await
                .map_err(TransportError::io)?;
            if !self.packet_interval.is_zero() {
                tokio::time::sleep(self.packet_interval).await;
            }
        }
        Ok(())
    }

    async fn read(&mut self) -> Result<Vec<u8>, TransportError> {
        match self.notifications.next().await {
            Some(notification) => Ok(notification.value),
            None => Err(TransportError::Closed),
        }
    }

    async fn close(&mut self) -> Result<(), TransportError> {
        self.disconnect().await.map_err(TransportError::io)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn niimbot_name_heuristics() {
        assert!(is_niimbot_name("NIIMBOT-D11"));
        assert!(is_niimbot_name("D11 Pro_1234"));
        assert!(is_niimbot_name("B1"));
        assert!(is_niimbot_name("M2-abc"));
        assert!(!is_niimbot_name("B12 speaker"));
        assert!(!is_niimbot_name("WH-1000XM4"));
        assert!(!is_niimbot_name(""));
    }
}
