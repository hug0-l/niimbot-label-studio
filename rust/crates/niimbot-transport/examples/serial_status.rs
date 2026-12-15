//! List serial ports and, when one is given, handshake + status over it.
//!
//! ```powershell
//! cargo run -p niimbot-transport --features serial --example serial_status
//! cargo run -p niimbot-transport --features serial --example serial_status -- COM11
//! ```
//!
//! Connect + status only: nothing is printed.

use niimbot_transport::serial::{list_serial_ports, SerialTransport};
use niimbot_transport::PrinterSession;

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let ports = list_serial_ports()?;
    if ports.is_empty() {
        println!("no serial ports found");
    } else {
        for port in &ports {
            println!("port {port}");
        }
    }

    let Some(port) = std::env::args().nth(1) else {
        println!("pass a port name to connect (e.g. COM11)");
        return Ok(());
    };

    let transport = SerialTransport::open(&port)?;
    let mut session = PrinterSession::new(transport);
    let connect = session.connect().await?;
    println!("connect {port}: {connect:?}");
    let status = session.status().await?;
    println!(
        "status: protocol {} max send {} bytes, packet interval {} ms",
        status.protocol_version, status.max_send_size, status.packet_interval
    );
    session.transport_mut().disconnect();
    Ok(())
}
