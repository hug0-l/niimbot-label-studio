//! `niimbot-ippd`: run the local IPP printer bridge.

use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::process::ExitCode;

use niimbot_ipp::{mdns, BackendKind, Config, Server};

const USAGE: &str = "\
niimbot-ippd - expose a NIIMBOT printer as a normal IPP printer

USAGE:
    niimbot-ippd [OPTIONS]

OPTIONS:
    --port <PORT>        HTTP/IPP port (default 631)
    --width <DOTS>       Printhead width in dots (default 142)
    --dpi <DPI>          Printer resolution (default 300)
    --max-height <DOTS>  Reject labels taller than this (default 2000)
    --label-height <MM>  Default label length along the feed (default 40)
    --bind <IP>          Bind address (default 127.0.0.1)
    --mock               Use the virtual printer (default)
    --serial-port <PORT> Serial / Bluetooth SPP port, e.g. COM11 (needs `serial`)
    --address <ADDR>     BLE address / peripheral id / name substring (needs `ble`)
    --name <NAME>        Printer name shown to the OS
    --once               Serve one connection and exit (tests)
    --no-mdns            Do not advertise via mDNS/Bonjour
    -h, --help           Show this help
";

#[derive(Debug)]
struct Options {
    port: u16,
    width: u16,
    dpi: u32,
    max_height: u32,
    label_height_mm: u32,
    bind: IpAddr,
    address: Option<String>,
    serial_port: Option<String>,
    name: String,
    once: bool,
    no_mdns: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            port: 631,
            width: 142,
            dpi: 300,
            max_height: 2000,
            label_height_mm: 40,
            bind: IpAddr::V4(Ipv4Addr::LOCALHOST),
            address: None,
            serial_port: None,
            name: "NIIMBOT D11 Pro".into(),
            once: false,
            no_mdns: false,
        }
    }
}

fn parse_options(args: impl IntoIterator<Item = String>) -> Result<Option<Options>, String> {
    let mut options = Options::default();
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        let mut value = |name: &str| {
            args.next()
                .ok_or_else(|| format!("{name} needs a value"))
        };
        match arg.as_str() {
            "-h" | "--help" => return Ok(None),
            "--port" => {
                options.port = value("--port")?
                    .parse()
                    .map_err(|e| format!("bad --port: {e}"))?
            }
            "--width" => {
                options.width = value("--width")?
                    .parse()
                    .map_err(|e| format!("bad --width: {e}"))?
            }
            "--dpi" => {
                options.dpi = value("--dpi")?
                    .parse()
                    .map_err(|e| format!("bad --dpi: {e}"))?
            }
            "--max-height" => {
                options.max_height = value("--max-height")?
                    .parse()
                    .map_err(|e| format!("bad --max-height: {e}"))?
            }
            "--label-height" => {
                options.label_height_mm = value("--label-height")?
                    .parse()
                    .map_err(|e| format!("bad --label-height: {e}"))?
            }
            "--bind" => {
                options.bind = value("--bind")?
                    .parse()
                    .map_err(|e| format!("bad --bind: {e}"))?
            }
            "--serial-port" => options.serial_port = Some(value("--serial-port")?),
            "--address" => options.address = Some(value("--address")?),
            "--name" => options.name = value("--name")?,
            "--mock" => {
                options.address = None;
                options.serial_port = None;
            }
            "--once" => options.once = true,
            "--no-mdns" => options.no_mdns = true,
            other => return Err(format!("unknown argument {other:?}\n\n{USAGE}")),
        }
    }
    if options.width == 0 {
        return Err("--width must be at least 1".into());
    }
    if options.dpi == 0 {
        return Err("--dpi must be at least 1".into());
    }
    if options.label_height_mm == 0 {
        return Err("--label-height must be at least 1".into());
    }
    Ok(Some(options))
}

/// Local IPv4 used to reach the network, without sending a packet.
fn local_ipv4() -> IpAddr {
    UdpSocket::bind("0.0.0.0:0")
        .and_then(|socket| {
            socket.connect("192.0.2.1:9")?;
            socket.local_addr()
        })
        .map(|addr| addr.ip())
        .unwrap_or(IpAddr::V4(Ipv4Addr::LOCALHOST))
}

fn selected_backend(options: &Options) -> Result<BackendKind, String> {
    if let Some(port) = &options.serial_port {
        #[cfg(feature = "serial")]
        {
            return Ok(BackendKind::Serial { port: port.clone() });
        }
        #[cfg(not(feature = "serial"))]
        {
            let _ = port;
            return Err(
                "this build has no serial support (enable the `serial` feature for --serial-port)"
                    .into(),
            );
        }
    }
    if let Some(address) = &options.address {
        #[cfg(feature = "ble")]
        {
            return Ok(BackendKind::Ble {
                address: address.clone(),
            });
        }
        #[cfg(not(feature = "ble"))]
        {
            let _ = address;
            return Err(
                "this build has no BLE support (enable the `ble` feature for --address)".into(),
            );
        }
    }
    Ok(BackendKind::Mock)
}

fn main() -> ExitCode {
    let options = match parse_options(std::env::args().skip(1)) {
        Ok(Some(options)) => options,
        Ok(None) => {
            print!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Err(message) => {
            eprintln!("niimbot-ippd: {message}");
            return ExitCode::from(2);
        }
    };
    let backend = match selected_backend(&options) {
        Ok(backend) => backend,
        Err(message) => {
            eprintln!("niimbot-ippd: {message}");
            return ExitCode::from(2);
        }
    };

    let config = Config {
        addr: SocketAddr::new(options.bind, options.port),
        width: options.width,
        dpi: options.dpi,
        max_height: options.max_height,
        label_height_mm: options.label_height_mm,
        backend,
        max_body: 32 * 1024 * 1024,
        printer_name: options.name.clone(),
    };

    let server = match Server::bind(config.clone()) {
        Ok(server) => server,
        Err(err) => {
            eprintln!("niimbot-ippd: cannot bind {}: {err}", config.addr);
            return ExitCode::FAILURE;
        }
    };
    let handle = server.handle();
    println!("niimbot-ippd");
    println!("  IPP URL: {}", handle.printer_uri());
    println!(
        "  printhead: {} dots @ {} dpi ({:.1} mm), default label length {} mm",
        config.width,
        config.dpi,
        config.width_mm(),
        config.label_height_mm
    );
    println!(
        "  backend: {}",
        match &config.backend {
            BackendKind::Mock => "mock (virtual printer)".to_string(),
            #[cfg(feature = "ble")]
            BackendKind::Ble { address } => format!("BLE {address}"),
            #[cfg(feature = "serial")]
            BackendKind::Serial { port } => format!("serial {port}"),
        }
    );

    let _mdns_guard = if options.no_mdns {
        None
    } else {
        let ip = if config.addr.ip().is_unspecified() {
            local_ipv4()
        } else {
            config.addr.ip()
        };
        match mdns::advertise(
            &options.name,
            config.addr.port(),
            "/ipp/print",
            ip,
            &niimbot_ipp::SUPPORTED_FORMATS.join(","),
        ) {
            Ok(guard) => {
                println!("  mDNS: _ipp._tcp advertised on {ip}");
                Some(guard)
            }
            Err(err) => {
                eprintln!("  mDNS not advertised ({err}); add the printer by URL instead");
                None
            }
        }
    };

    let result = if options.once {
        server.serve_once()
    } else {
        server.serve()
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("niimbot-ippd: {err}");
            ExitCode::FAILURE
        }
    }
}
