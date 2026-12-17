# MCP server (AI agent interface)

The desktop app hosts a small loopback MCP server while it is running:

- Endpoint: `POST http://127.0.0.1:39411/mcp`
- Transport: Streamable HTTP with JSON responses (stateless; POST JSON-RPC)
- Override port with `NIIMBOT_MCP_PORT`
- `GET http://127.0.0.1:39411/` returns a short JSON banner
- Set `NIIMBOT_TEMPLATES_DIR` when the app is not run from the source tree

Example client config:

```json
{
  "mcpServers": {
    "niimbot-label-studio": {
      "type": "http",
      "url": "http://127.0.0.1:39411/mcp"
    }
  }
}
```

## Tools

| Tool | Purpose |
|---|---|
| `list_templates` | List built-in templates (id, category, use, size, dpi, elements) |
| `create_label` | Build and validate a label JSON, optionally from a `template` id, with `values`, `elements`, size/dpi/rotation overrides |
| `render_label` | Render a label JSON to PNG (MCP image content + dot dimensions) |
| `print_label` | Print a label JSON on the printer currently connected in the app |
| `printer_status` | Connected printer snapshot, or an error when not connected |
| `list_serial_ports` | Serial ports with OS description |
| `connect_serial` | Connect to a NIIMBOT printer on a COM/tty port |
| `disconnect_printer` | Close the active connection |
| `read_rfid` | Read the loaded paper/ribbon RFID tag |
| `validate_firmware` | Validate a local `0x18` firmware `.bin` (header/payload CRC, version, model, chunks, whole-image CRC32) without contacting the printer |
| `flash_firmware` | Write a validated firmware file to the connected printer (serial/BLE). Requires `confirm=true`; refuses model/version guard mismatches unless `force=true` (dangerous) |

The server shares the app's `PrinterState` (same connection, print settings and
lock as the UI). It binds only to `127.0.0.1` and has no authentication, so it
is not reachable from other machines.
