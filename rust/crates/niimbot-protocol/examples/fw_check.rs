//! Inspect a NIIMBOT firmware image header without touching a printer.
//!
//! ```text
//! cargo run -p niimbot-protocol --example fw_check -- path/to/firmware.bin
//! ```

fn main() {
    let Some(path) = std::env::args().nth(1) else {
        eprintln!("usage: fw_check <firmware.bin>");
        std::process::exit(2);
    };
    let data = match std::fs::read(&path) {
        Ok(data) => data,
        Err(err) => {
            eprintln!("cannot read {path}: {err}");
            std::process::exit(1);
        }
    };
    match niimbot_protocol::firmware::verify(&data) {
        Ok(check) => {
            println!("file:        {path} ({} bytes)", data.len());
            println!("version:     {}", check.header.version);
            println!("model id:    {}", check.header.model_id);
            println!("payload:     {} bytes at 0x{:x}", check.payload_len, check.payload_offset);
            println!("payload crc: {}", if check.payload_crc_ok { "ok" } else { "MISMATCH" });
            println!("header crc:  ok");
            if !check.payload_crc_ok && niimbot_protocol::firmware::compression_hint(&data) {
                println!("note:        looks like a compressed image (DEFLATE), payload CRC differs by design");
            }
        }
        Err(err) => {
            eprintln!("invalid firmware image: {err}");
            std::process::exit(1);
        }
    }
}
