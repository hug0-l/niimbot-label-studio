//! Small loopback MCP (Model Context Protocol) server hosted inside the app.
//!
//! Streamable-HTTP style JSON-RPC endpoint: POST http://127.0.0.1:39411/mcp
//! (override the port with `NIIMBOT_MCP_PORT`). Supports initialize,
//! notifications/initialized, ping, tools/list and tools/call.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::time::Duration;

use serde_json::{json, Value};

use crate::{
    connect_serial_in, disconnect_printer_in, flash_firmware_in, preview_png_base64,
    print_label_in, printer_status_snapshot, read_firmware_input, read_rfid_in, PrinterState,
};

const DEFAULT_PORT: u16 = 39411;
const MAX_BODY: usize = 4 * 1024 * 1024;

pub fn start(state: PrinterState) {
    let port = std::env::var("NIIMBOT_MCP_PORT")
        .ok()
        .and_then(|value| value.parse::<u16>().ok())
        .unwrap_or(DEFAULT_PORT);
    let listener = match TcpListener::bind(("127.0.0.1", port)) {
        Ok(listener) => listener,
        Err(err) => {
            eprintln!("[niimbot-mcp] could not bind 127.0.0.1:{port}: {err}");
            return;
        }
    };
    eprintln!("[niimbot-mcp] listening on http://127.0.0.1:{port}/mcp");
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let state = state.clone();
            let _ = handle_connection(stream, state);
        }
    });
}

fn templates_dir() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(dir) = std::env::var_os("NIIMBOT_TEMPLATES_DIR") {
        candidates.push(PathBuf::from(dir));
    }
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    candidates.push(manifest.join("../examples/templates"));
    candidates.push(manifest.join("examples/templates"));
    candidates.into_iter().find(|path| path.is_dir())
}

fn templates_index() -> Result<Value, String> {
    let dir = templates_dir().ok_or("templates directory not found (set NIIMBOT_TEMPLATES_DIR)")?;
    let raw = std::fs::read_to_string(dir.join("index.json"))
        .map_err(|err| format!("cannot read templates index: {err}"))?;
    serde_json::from_str(&raw).map_err(|err| format!("invalid templates index: {err}"))
}

fn handle_connection(mut stream: TcpStream, state: PrinterState) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    stream.set_write_timeout(Some(Duration::from_secs(10)))?;

    let mut buffer = Vec::new();
    let mut chunk = [0u8; 8192];
    let header_end = loop {
        let n = stream.read(&mut chunk)?;
        if n == 0 {
            return Ok(());
        }
        buffer.extend_from_slice(&chunk[..n]);
        if let Some(pos) = find_header_end(&buffer) {
            break pos;
        }
        if buffer.len() > 64 * 1024 {
            return write_response(&mut stream, 431, "text/plain", b"headers too large");
        }
    };
    let headers = String::from_utf8_lossy(&buffer[..header_end]).to_string();
    let request_line = headers.lines().next().unwrap_or("").to_string();
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let target = parts.next().unwrap_or("/");

    if method == "GET" {
        let info = json!({
            "name": "niimbot-label-studio MCP",
            "endpoint": "/mcp",
            "transport": "streamable-http (JSON responses)",
            "tools": ["create_label", "render_label", "print_label", "printer_status",
                      "list_templates", "list_serial_ports", "connect_serial",
                      "disconnect_printer", "read_rfid", "validate_firmware", "flash_firmware"]
        });
        return write_response(
            &mut stream,
            200,
            "application/json",
            info.to_string().as_bytes(),
        );
    }
    if method != "POST" || (target != "/mcp" && target != "/") {
        return write_response(&mut stream, 404, "text/plain", b"POST /mcp");
    }

    let mut content_length = 0usize;
    for line in headers.lines().skip(1) {
        if let Some((name, value)) = line.split_once(':') {
            if name.trim().eq_ignore_ascii_case("content-length") {
                content_length = value.trim().parse().unwrap_or(0);
            }
        }
    }
    if content_length > MAX_BODY {
        return write_response(&mut stream, 413, "text/plain", b"body too large");
    }
    let body_start = header_end + 4;
    while buffer.len() < body_start + content_length {
        let n = stream.read(&mut chunk)?;
        if n == 0 {
            break;
        }
        buffer.extend_from_slice(&chunk[..n]);
    }
    let body = &buffer[body_start..(body_start + content_length).min(buffer.len())];
    let request: Value = match serde_json::from_slice(body) {
        Ok(value) => value,
        Err(err) => {
            let response = json!({
                "jsonrpc": "2.0", "id": null,
                "error": {"code": -32700, "message": format!("parse error: {err}")}
            });
            return write_response(&mut stream, 400, "application/json", response.to_string().as_bytes());
        }
    };

    match dispatch(request, &state) {
        Some(response) => {
            write_response(&mut stream, 200, "application/json", response.to_string().as_bytes())
        }
        None => write_response(&mut stream, 202, "application/json", b""),
    }
}

fn find_header_end(buffer: &[u8]) -> Option<usize> {
    buffer.windows(4).position(|window| window == b"\r\n\r\n")
}

fn write_response(
    stream: &mut TcpStream,
    status: u16,
    content_type: &str,
    body: &[u8],
) -> std::io::Result<()> {
    let reason = match status {
        200 => "OK",
        202 => "Accepted",
        400 => "Bad Request",
        404 => "Not Found",
        413 => "Payload Too Large",
        431 => "Request Header Fields Too Large",
        _ => "Error",
    };
    let head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}

fn dispatch(request: Value, state: &PrinterState) -> Option<Value> {
    let id = request.get("id").cloned();
    let method = request.get("method").and_then(Value::as_str).unwrap_or("");
    let params = request.get("params").cloned().unwrap_or(Value::Null);
    // Notifications carry no id and expect no JSON-RPC response body.
    let id = id?;
    let result = match method {
        "initialize" => {
            let version = params
                .get("protocolVersion")
                .and_then(Value::as_str)
                .unwrap_or("2025-03-26");
            Ok(json!({
                "protocolVersion": version,
                "capabilities": {"tools": {}},
                "serverInfo": {"name": "niimbot-label-studio", "version": env!("CARGO_PKG_VERSION")}
            }))
        }
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({"tools": tool_definitions()})),
        "tools/call" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let arguments = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
            Ok(call_tool(name, &arguments, state))
        }
        other => Err((-32601, format!("method not found: {other}"))),
    };
    Some(match result {
        Ok(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
        Err((code, message)) => json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}}),
    })
}

fn tool_definitions() -> Value {
    json!([
        {
            "name": "list_templates",
            "description": "List built-in label templates (id, category, use case, size, dpi, element count). Use an id with create_label(template=...).",
            "inputSchema": {"type": "object", "properties": {}}
        },
        {
            "name": "create_label",
            "description": "Create and validate a label document JSON. Optionally start from a template id and/or supply size, values and elements. Units are millimetres; width is along the label, height across the print head for D11-style printers.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "template": {"type": "string", "description": "Template id from list_templates"},
                    "width_mm": {"type": "number"},
                    "height_mm": {"type": "number"},
                    "dpi": {"type": "integer"},
                    "print_rotation": {"type": "integer", "enum": [0, 90, 180, 270]},
                    "values": {"type": "object", "additionalProperties": {"type": "string"}},
                    "elements": {"type": "array", "items": {"type": "object"}}
                }
            }
        },
        {
            "name": "render_label",
            "description": "Render a label document to a PNG preview (returns image content plus dot size).",
            "inputSchema": {
                "type": "object",
                "properties": {"document": {"type": ["object", "string"]}},
                "required": ["document"]
            }
        },
        {
            "name": "print_label",
            "description": "Print a label document on the printer currently connected in the app (serial or BLE).",
            "inputSchema": {
                "type": "object",
                "properties": {"document": {"type": ["object", "string"]}},
                "required": ["document"]
            }
        },
        {
            "name": "printer_status",
            "description": "Return the connected printer snapshot (address, link, protocol, model code, serial, message) or null.",
            "inputSchema": {"type": "object", "properties": {}}
        },
        {
            "name": "list_serial_ports",
            "description": "List serial ports on this machine with OS description.",
            "inputSchema": {"type": "object", "properties": {}}
        },
        {
            "name": "connect_serial",
            "description": "Connect to a NIIMBOT printer over a classic serial port (e.g. COM11) and return its status.",
            "inputSchema": {
                "type": "object",
                "properties": {"port": {"type": "string"}},
                "required": ["port"]
            }
        },
        {
            "name": "disconnect_printer",
            "description": "Close the current printer connection.",
            "inputSchema": {"type": "object", "properties": {}}
        },
        {
            "name": "read_rfid",
            "description": "Read the RFID tag of the loaded paper roll.",
            "inputSchema": {
                "type": "object",
                "properties": {"tag": {"type": "string", "enum": ["paper", "ribbon"]}}
            }
        },
        {
            "name": "validate_firmware",
            "description": "Validate a local 0x18 NIIMBOT firmware file (header CRC, payload CRC, model, version, whole-image CRC32, chunk count) without contacting the printer.",
            "inputSchema": {
                "type": "object",
                "properties": {"path": {"type": "string", "description": "Local firmware .bin path"}},
                "required": ["path"]
            }
        },
        {
            "name": "flash_firmware",
            "description": "DANGEROUS: write a validated firmware file to the currently connected printer over serial/BLE. Refuses on model/version guard mismatches unless force=true. Requires confirm=true as an explicit safety check; the printer may restart or shut down and a wrong image can brick it.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": {"type": "string", "description": "Local firmware .bin path"},
                    "confirm": {"type": "boolean", "description": "Must be true to actually flash"},
                    "force": {"type": "boolean", "description": "Bypass model/version guard (dangerous)"}
                },
                "required": ["path", "confirm"]
            }
        }
    ])
}

fn text_result(text: impl Into<String>, is_error: bool) -> Value {
    json!({
        "content": [{"type": "text", "text": text.into()}],
        "isError": is_error
    })
}

fn document_arg(args: &Value) -> Result<String, String> {
    match args.get("document") {
        Some(Value::String(text)) => Ok(text.clone()),
        Some(value @ Value::Object(_)) => Ok(value.to_string()),
        _ => Err("missing `document` (object or JSON string)".to_string()),
    }
}

fn create_label(args: &Value) -> Result<String, String> {
    let mut doc: Value = if let Some(template_id) = args.get("template").and_then(Value::as_str) {
        let dir = templates_dir().ok_or("templates directory not found")?;
        let raw = std::fs::read_to_string(dir.join(format!("{template_id}.json")))
            .map_err(|err| format!("template {template_id} not found: {err}"))?;
        serde_json::from_str(&raw).map_err(|err| format!("invalid template JSON: {err}"))?
    } else {
        json!({
            "version": 1,
            "width_mm": args.get("width_mm").cloned().unwrap_or(json!(40.0)),
            "height_mm": args.get("height_mm").cloned().unwrap_or(json!(12.0)),
            "dpi": args.get("dpi").cloned().unwrap_or(json!(300)),
            "print_rotation": args.get("print_rotation").cloned().unwrap_or(json!(90)),
            "values": {},
            "elements": []
        })
    };
    let object = doc.as_object_mut().ok_or("label document must be an object")?;
    for key in ["width_mm", "height_mm", "dpi", "print_rotation"] {
        if let Some(value) = args.get(key) {
            object.insert(key.to_string(), value.clone());
        }
    }
    if let Some(values) = args.get("values").and_then(Value::as_object) {
        let entry = object
            .entry("values".to_string())
            .or_insert_with(|| json!({}));
        if let Some(map) = entry.as_object_mut() {
            for (key, value) in values {
                map.insert(key.clone(), value.clone());
            }
        }
    }
    if let Some(elements) = args.get("elements") {
        object.insert("elements".to_string(), elements.clone());
    }
    let json_text = serde_json::to_string_pretty(&doc).map_err(|err| err.to_string())?;
    let parsed = niimbot_render::Document::from_json_str(&json_text)
        .map_err(|err| format!("invalid label document: {err}"))?;
    niimbot_render::render(&parsed).map_err(|err| format!("render check failed: {err}"))?;
    Ok(json_text)
}

fn call_tool(name: &str, args: &Value, state: &PrinterState) -> Value {
    let outcome: Result<Value, String> = match name {
        "list_templates" => templates_index()
            .map(|index| {
                let templates: Vec<Value> = index
                    .get("templates")
                    .and_then(Value::as_array)
                    .map(|items| {
                        items
                            .iter()
                            .map(|item| {
                                json!({
                                    "id": item.get("id"),
                                    "category": item.get("category"),
                                    "usecase": item.get("usecase"),
                                    "width_mm": item.get("width_mm"),
                                    "height_mm": item.get("height_mm"),
                                    "dpi": item.get("dpi"),
                                    "elementCount": item.get("elementCount"),
                                    "tags": item.get("tags"),
                                })
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                text_result(serde_json::to_string_pretty(&json!({"templates": templates})).unwrap_or_default(), false)
            })
            .map(|text| text),
        "create_label" => create_label(args)
            .map(|json| text_result(json, false))
            .map_err(|err| err),
        "render_label" => document_arg(args)
            .and_then(|document| {
                let png = preview_png_base64(&document)?;
                let parsed = niimbot_render::Document::from_json_str(&document).map_err(|e| e.to_string())?;
                let rendered = niimbot_render::render(&parsed).map_err(|e| e.to_string())?;
                Ok(json!({
                    "content": [
                        {"type": "image", "data": png, "mimeType": "image/png"},
                        {"type": "text", "text": format!("{} x {} dots at dpi {}", rendered.width_px, rendered.height_px, parsed.effective_dpi())}
                    ],
                    "isError": false
                }))
            })
            .map_err(|err| err),
        "print_label" => document_arg(args)
            .and_then(|document| tauri::async_runtime::block_on(print_label_in(state, document)))
            .map(|message| text_result(message, false))
            .map_err(|err| err),
        "printer_status" => tauri::async_runtime::block_on(printer_status_snapshot(state))
            .map(|snapshot| text_result(serde_json::to_string_pretty(&snapshot).unwrap_or_else(|_| "null".into()), false))
            .ok_or_else(|| "not connected".to_string()),
        "list_serial_ports" => {
            niimbot_transport::serial::list_serial_port_details()
                .map(|ports| {
                    let items: Vec<Value> = ports
                        .into_iter()
                        .map(|port| {
                            json!({
                                "port": port.port_name,
                                "kind": port.kind,
                                "description": port.description,
                            })
                        })
                        .collect();
                    text_result(serde_json::to_string_pretty(&items).unwrap_or_default(), false)
                })
                .map_err(|err| err.to_string())
        }
        "connect_serial" => args
            .get("port")
            .and_then(Value::as_str)
            .ok_or_else(|| "missing `port`".to_string())
            .and_then(|port| tauri::async_runtime::block_on(connect_serial_in(state, port)))
            .map(|snapshot| text_result(serde_json::to_string_pretty(&snapshot).unwrap_or_default(), false)),
        "disconnect_printer" => {
            Ok(text_result(tauri::async_runtime::block_on(disconnect_printer_in(state)), false))
        }
        "read_rfid" => {
            let tag = args.get("tag").and_then(Value::as_str);
            tauri::async_runtime::block_on(read_rfid_in(state, tag))
                .map(|info| text_result(serde_json::to_string_pretty(&info).unwrap_or_default(), false))
        }
        "validate_firmware" => args
            .get("path")
            .and_then(Value::as_str)
            .ok_or_else(|| "missing `path`".to_string())
            .and_then(|path| read_firmware_input(path).map(|(info, _plan, _data)| info))
            .map(|info| text_result(serde_json::to_string_pretty(&info).unwrap_or_default(), false)),
        "flash_firmware" => (|| {
            let path = args
                .get("path")
                .and_then(Value::as_str)
                .ok_or_else(|| "missing `path`".to_string())?;
            if args.get("confirm").and_then(Value::as_bool) != Some(true) {
                return Err("flash_firmware requires confirm=true (this writes firmware and can brick the printer)".to_string());
            }
            let force = args.get("force").and_then(Value::as_bool).unwrap_or(false);
            tauri::async_runtime::block_on(flash_firmware_in(state, path, force))
                .map(|message| text_result(message, false))
        })(),
        other => Err(format!("unknown tool: {other}")),
    };
    match outcome {
        Ok(value) => value,
        Err(err) => text_result(err, true),
    }
}
