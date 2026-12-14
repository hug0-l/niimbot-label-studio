# Project decisions

Date: 2026-12-14

| # | Decision | Detail |
|---|---|---|
| D1 | Primary test device | NIIMBOT **D11 Pro** (owned). Other models: best-effort support via capability-driven code and a tested-model table. |
| D2 | v1 transport scope | **BLE only**. Wi-Fi (nety WebSocket) stays a research item until the endpoint/auth/message schema is recovered. |
| D3 | Starting point | **Python bleak packet lab first** (`bleak` + Pillow), to validate connect → status → test print on real hardware. Rust + Tauri product work starts after the lab proves the sequence. |

## Implications

- Protocol variants (PrintStart 1/2/7/9 bytes, SetPageSize 2/4/6/9/13/45 bytes) must be
  selected per model/protocol version; D11 Pro behavior comes first, everything else is
  guarded fallbacks with clear error messages.
- BLE GATT discovery should not hardcode UUIDs only: fall back to
  NOTIFY + WRITE_NO_RESPONSE heuristic (plan §3.1).
- The packet lab lives in the repo as a bring-up tool, not as the product.
