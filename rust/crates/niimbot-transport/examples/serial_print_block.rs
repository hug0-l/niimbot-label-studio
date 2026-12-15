//! Print a 40-row solid block over a serial (SPP / USB CDC) port.
//!
//! ```powershell
//! cargo run -p niimbot-transport --features serial --example serial_print_block -- COM11
//! ```
//!
//! The port defaults to `COM11` (or `NIIMBOT_SERIAL_PORT`). The printhead
//! width comes from GetPrinterCapabilities field `0x0a` (144 on the D11 Pro),
//! falling back to 144, and the block is printed with the verified D110M_V4
//! sequence. This consumes one label.

use niimbot_protocol::payload::pack_row_msb;
use niimbot_transport::serial::SerialTransport;
use niimbot_transport::{PrintOptions, PrinterSession, DEFAULT_PRINTHEAD_WIDTH};

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let port = std::env::args()
        .nth(1)
        .or_else(|| std::env::var("NIIMBOT_SERIAL_PORT").ok())
        .unwrap_or_else(|| "COM11".to_string());

    let transport = SerialTransport::open(&port)?;
    let mut session = PrinterSession::new(transport);
    let connect = session.connect().await?;
    println!("connect {port}: {connect:?}");
    let status = session.status().await?;
    println!(
        "status: protocol {} max send {} bytes, packet interval {} ms",
        status.protocol_version, status.max_send_size, status.packet_interval
    );

    let width = match session.query_printhead_width().await {
        Ok(width) => width,
        Err(err) => {
            println!("capabilities unavailable ({err}); using {DEFAULT_PRINTHEAD_WIDTH}");
            DEFAULT_PRINTHEAD_WIDTH
        }
    };
    println!("printhead: {width} dots");

    // 40 rows of a solid black block, MSB first and byte-aligned.
    let dots = vec![1u8; width as usize];
    let row = pack_row_msb(&dots, width as usize);
    let rows = vec![row; 40];

    session
        .print_job(&rows, width, &PrintOptions::default())
        .await?;
    println!("printed {} rows at {width} px", rows.len());

    session.transport_mut().disconnect();
    Ok(())
}
