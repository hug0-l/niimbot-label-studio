# Cloud firmware survey — static findings across 37 models (2026-12-26)

Companion to `analysis/firmware_cloud_pull.md` (how the images were pulled).
All results below are static and offline (`analysis/tools/fw_survey.py`,
`local/firmware/`); nothing was flashed and no hardware was used.

## 1. Container formats

### 1.1 The `0x18` container (16 models + the D11_Pro copy)

Header (little-endian), 0x1C bytes; payload mapped at `0x01010000` (YC group)
or `0x08000000` (vector-table-at-0 group):

| off | size | field | D11 Pro 4.28 | B2 Pro 2.13 |
|---|---|---|---|---|
| 0x00 | u8 | signature `0x18` | 0x18 | 0x18 |
| 0x01 | 3 | random (zeroed for header CRC) | `cc 1c dd` | `ff 8e 93` |
| 0x04 | u32 | payload length | 147980 (`0x2420c`) | 220132 (`0x35be4`) |
| 0x08 | u32 | payload CRC32 | `547746BB` | `69258f4c` |
| 0x0C | u32 | **extra length** | 0 | 56272 (`0xdbd0`) |
| 0x10 | u32 | **extra CRC32** | 0 | `5e05fa5b` |
| 0x14 | u16 | version (`100*major+minor`) | `0x01ac` (4.28) | `0x00d5` (2.13) |
| 0x16 | u16 | model / family id | `0x0210` (528) | `0x1b00` |
| 0x18 | u32 | header CRC32 (0x00..0x17, bytes 1..3 zeroed) | `1ae4e2a2` | `bdf723fa` |
| 0x1C | — | payload | 147980 B | 220132 B |

New findings vs the D11 Pro-only view:

* **Extra trailing section** (`0x0C`/`0x10`): only `B2 Pro 2.13`,
  `B3S_P 3.15`, `B4 1.21` have `extra_len = 0xdbd0` (56272 B) and
  `extra_crc32 = 0x5e05fa5b`. Verified `crc32(tail) == extra_crc32` and the
  tail is **byte-identical** in all three (sha256 `ebe2845e964088b2…`).
  It starts with its own Cortex-M vector table (SP `0x2000f898`, Reset
  `0x00000225`) and contains BLE ATT strings (`ATT_PDU_RecvCfm`,
  `ATT_PDU_RecvRpt`…), i.e. a second image (BLE stack / controller code)
  appended to the app payload. D11 Pro / D11_H have `extra_len = 0`, which
  matches the earlier finding that its BLE stack is not in the image.
* **Model field** (`0x16`) is a per-family firmware id, not the app's
  hardware code (`printerList.json` codes are e.g. 528/531 for D11):

| model field | image(s) | payload start |
|---|---|---|
| `0x0210` (528) | D11_H 4.28, D11_Pro 4.28 | SP `0x70000`, Reset `0x010100cd` |
| `0x0910` (2320) | D110_M 4.31 | SP `0x70000`, Reset `0x010100cd` |
| `0x1600` (5632) | B31 2.27 | SP `0x70000`, Reset `0x010100cd` |
| `0x1800` (6144) | K2 1.16 | SP `0x70000`, Reset `0x010100cd` |
| `0x0310` (784) | B21_Pro 3.13 | vector table @ `0x08000000` (SP `0x200351a8`) |
| `0x0110` (272) | B3S_P 3.15 | vector @ `0x08000000` (SP `0x20010168`) |
| `0x1b00` (6912) | B2 Pro 2.13 | vector @ `0x08000000` (SP `0x20011ed8`) |
| `0x1a00` (6656) | B4 1.21 | vector @ `0x08000000` (SP `0x200194f8`) |
| `0x1400` (5120) | C1 3.18 | vector @ `0x08000000` (SP `0x2000bbd8`; Reset `0x08002149`) |
| `0x1300` (4864) | K3 5.07, K3_W 5.07, MP3K 4.10, MP3K_W 3.24 | vector @ `0x08000000` (SP `0x2007eab8`/`0x2007e648`/`0x2007ec08`) |
| `0x1200` (4608) | M2_H 1.54 | vector @ `0x08000000` (SP `0x20012108`) |
| `0x1900` (6400) | M3 1.29 | vector @ `0x08000000` (SP `0x200153a0`) |
| `0x1001` (4097) | B1 Pro 2.18 | opaque payload (see below) |

* **B1 Pro 2.18** is the odd one out: the payload (329676 B) has entropy
  7.997 and no readable strings, starting with
  `a0 59 07 00 00 80 00 00 b8 5e 00 00 00 80 00 00 …` — an encrypted /
  compressed payload (the header CRCs are still valid). Not decoded.

### 1.2 Raw images

| class | models | first words / base |
|---|---|---|
| vector table @ `0x08000000` | A63 7.07, B32 7.07, Z401 7.07 (identical) | SP `0x20008320`, Reset `0x08002149`, HardFault `0x08004699` |
| | B203 6.10 | SP `0x2000fc20`, Reset `0x08002149` |
| | B3S 35.19 | SP `0x2000e5a0`, Reset `0x08002149` |
| | B21-C2B 40.39, B21S-C2B 40.39 (identical) | SP `0x200180e8`, Reset `0x08002351` |
| | B21 1.31 | SP `0x2000cb30`, Reset `0x08010145` |
| | B21-L2B 3.03 | SP `0x2000cb90`, Reset `0x08010145` |
| vector table @ `0x00000000` | B16 5.13 | SP `0x20001328`, Reset `0x000020d5` |
| | Hi-NB-D11 12.18 | SP `0x20001f68`, Reset `0x0000214d` (RTOS task names: `board_task`, `Print_task`, `protocol_decode_task`) |
| thunk-start (`49 48 00 47 …`, app @ `0x01010000`) | B1 6.28, B18 3.54, D101 9.09, D110 13.15, D11 23.11, H1 3.13, H1S 3.13, N1 5.11 | same 24-byte prefix; `ldr rX,[pc]; bx rX` veneers |
| other | P18 2.15, P1S 2.15 (identical) | starts `12 02 00 01 0a c0 05 bc …`; contains an ASCII protocol (`INQUIRY`, `VERSION`, `OK,RFID<%02x…><%s><%s><%s><%d><%d>`, `test rfid1`/`test rfid2`, `rfid read success`) |

The `0x08000000`-based images do not use the YC SDK strings (`yc_*.c`,
`YC3122`). No static handler table in the `u32 opcode / u32 handler|1 / u32 0`
shape was found in their flash. The one 12-byte look-alike in B203 6.10
(`0x0801F79C`, 37 entries, opcode sequence identical to D110 13.15: `50 f5 c1
40 01 03 13 15 dc 1a 86 e3 f3 83 84 85 21 23 26 8e da 20 54 52 27 28 91
9b 9c 92 a3 a4 a5 c3 a6 80 82`) has second-column values that point into
strings/data, not code (e.g. `0x080098C5` → `tus is 0x%x`, inside
`printer_status is 0x%x`), and no code reference to the table was found — so
it is **not** a handler table (the earlier "static 37-entry table" note is
retracted, see §7.1). B203 does carry the `jc_protocol` SDK strings
(`..\jc_protocol\protocol_upgrade_cmd_handle.c`, `..\user_driver\rfid_pro.c`).

## 2. The YC family (13 entries = 12 distinct images + the D11_Pro copy): RAM-init, dispatch tables, RFID

All 13 images built on the D11-Pro-style YC SDK (4 `0x18` containers with the
`0x70000/0x010100cd` startup + 8 raw thunk-start images: B1, B18, D101, D110,
D11, H1, H1S, N1) carry the same init-record format as D11/D11 Pro:

```
{src (0x01010000-based), dst (0x20000 or 0x20004), len (compressed), fn (LZ unpacker)}
```

Unpacking with the D11/D11 Pro LZ routine (`analysis/tools/d11_dispatch.py:
unpack`) yields a RAM image that contains the protocol **dispatch table** at
a per-model RAM address (entries `{u32 opcode, u32 handler|1, u32 0}`, 12 B):

| image | init record (payload off) | dst | len | dispatch VA | entries |
|---|---|---|---|---|---|
| D11_H 4.28 (= D11 Pro) | `0x23f6c` | `0x20004` | `0x7c4` | `0x20188` | 47 |
| D110_M 4.31 | `0x1c41c` | `0x20004` | `0x7a8` | `0x20184` | 45 |
| B31 2.27 | `0x1f8ac` | `0x20004` | `0x8cc` | `0x201f8` | 47 |
| K2 1.16 | `0x2114c` | `0x20004` | `0x3d78` | `0x2022c` | 47 |
| D11 23.11 | `0x17ff4` | `0x20000` | `0x4dc` | `0x2016c` | 39 |
| D110 13.15 | `0x177d4` | `0x20000` | `0x4b8` | `0x20160` | 37 |
| D101 9.09 | `0x19108` | `0x20000` | `0x504` | `0x20188` | 39 |
| B18 3.54 | `0x15628` | `0x20000` | `0x520` | `0x20154` | 39 |
| H1 3.13 / H1S 3.13 | `0x185b8` | `0x20000` | `0x5e0` | `0x20170` | 39 |
| N1 5.11 | `0x16ffc` | `0x20000` | `0x514` | `0x200f8` | 39 |
| B1 6.28 | `0x2114c` (+`dst=0x20638 len=0xe988` second record) | `0x20000` | `0x638` | `0x20218` | 41 |

### 2.1 Opcode-set differences vs D11 Pro 4.28

| image | n | opcodes this model has and D11 Pro doesn't | D11 Pro opcodes missing here |
|---|---|---|---|
| B31 2.27 | 47 | `0d 30 89` | `07 09 8a 8d` |
| K2 1.16 | 47 | `0d 87 89 a7` | `07 09 27 8d` |
| D110_M 4.31 | 45 | — | `8a 8d` |
| B1 6.28 | 41 | `30` | `05 07 09 59 5a 8d af` |
| D11 23.11 | 39 | `26 c7` | `05 07 09 59 5a 8a 8d a6 af c3` |
| D101 9.09 | 39 | `c7` | `05 07 09 59 5a 8a 8b 8d af` |
| B18 3.54 | 39 | `1c c7` | `05 07 09 59 5a 8a 8d a6 af c3` |
| N1 5.11 | 39 | `1c c7` | `05 07 09 59 5a 8a 8d a6 af c3` |
| H1 3.13 / H1S 3.13 | 39 | `2e 70` | `05 07 09 58 59 5a 8a 8b 8d af` |
| D110 13.15 | 37 | `c7` | `05 07 09 59 5a 8a 8b 8d a6 af c3` |

New opcodes not present in D11 Pro 4.28: `0x0D` (B31, K2), `0x1C` (B18, N1),
`0x2E`, `0x70` (H1/H1S), `0x30` (B31, B1), `0x87`, `0xA7` (K2), `0x89`
(B31, K2), plus the D11-only `0x26` and the `0xC7` connect variant.

Notes for D11 Pro:

* **`0x87` / `0xA7` exist only on K2 1.16** — the app's compression pair
  (absent from 4.28, as noted in `d11pro_verified.md` §4.9) is real on K2;
  the D11 Pro 4.28 dispatch table has no entry for them.
* `0x8A` (double-colour) and `0x8D` (gray) are **not** universal: present on
  D11 Pro, K2, B1; missing on B31, D110_M, D11, D110, D101, B18, H1/H1S, N1.
* `0xAF` (capabilities) exists only on the four `0x18` YC containers
  (D11_H, B31, D110_M, K2) — all raw D11-family images (B1, B18, D101, D110,
  D11, H1, H1S, N1) have no TLV capability response.
* Handler VAs are per-image; the table order differs (e.g. D11 Pro has 10
  more entries and a different opcode order than D11), so only the opcode
  set, not the order, is comparable.

### 2.2 RFID: the TEA key and PWD_AUTH are family-wide

* **TEA key** `a1 cc 00 00 b7 72 00 00 58 67 00 00 c9 65 00 00` (the D11 Pro
  `0x207a8` tag-payload key) is present in the **unpacked RAM-init of all 13
  YC images** (D11 Pro `0x207a8`, B31 `0x208ac`, D110_M `0x20788`, K2
  `0x23d58`, D11 `0x204bc`, D110 `0x20498`, D101 `0x204e4`, B18 `0x20504`,
  H1/H1S `0x205c4`, N1 `0x204f8`, B1 `0x20614`). It never appears in
  plaintext in the file itself (only after unpacking the RAM-init stream).
* **PWD_AUTH password `0x12345678`** is stored as four `movs` immediate
  stores (`0x12 0x34 0x56 0x78`) — not a literal — and the sequence is
  present in all 13 YC images (D11 Pro `0x1015d9e`) **and** in 13 further
  images of the other families (B2 Pro, B21_Pro, B4, C1, K3, K3_W, MP3K,
  MP3K_W, B21-C2B, B21S-C2B, Hi-NB-D11, P18, P1S), where the same code shape
  was verified in B2 Pro / B21_Pro / B4 / C1 / K3 / MP3K / B21-C2B. So the
  NTAG password (`0x12345678`, PACK `0x5555`) is used across families, not
  only on the YC models.
* **The YC TEA key is not found in plaintext** in the non-YC images (they
  have readable payloads, entropy 6.7–7.1): their tag payload crypto either
  uses a different key or another scheme — open question (needs RE).
* No BLE-stack code in most images: only B2 Pro/B3S_P/B4 carry the extra
  BLE section (§1.1); D11 Pro's BLE stack stays "not in the image".

## 3. Practical notes for the D11 Pro work

* The R5 tag-clone/reset recipe (`analysis/d11pro_rfid_r5.md` §4/§6,
  `analysis/tools/rfid_tag_tool.py`) — TEA key, PWD/PACK, CRC32 — is **not
  D11-Pro-specific**: the same TEA key is in every YC model and the same
  PWD_AUTH password appears across the other families as well (PACK „0x5555"
  check is the same code shape where verified).
* `0x87`/`0xA7` compression is a K2 feature, not 4.28 — the app's
  compression path only applies to models that advertise it.
* Capability / gray / double-colour support varies per model; the D11 Pro
  4.28 opcode table remains the reference for its profile.

## 4. Reproduce

```powershell
python analysis\tools\fw_survey.py                 # the tables above (offline)
python analysis\tools\fw_survey.py --json local\firmware\survey.json
```

`fw_survey.py` uses `analysis/lab/pull_all_firmware.py:classify_image` for the
container classification and `analysis/tools/d11_dispatch.py:unpack` for the
LZ RAM-init stream. All 37 images are in `local/firmware/` (git-ignored).

## 5. New YC-family opcodes named (2026-12-26, static)

Each handler below was disassembled from the image's dispatch-table entry
(payload base `0x01010000`), the reply/request bytes read from the code, and
cross-checked with the app-side names in `analysis/protocol.md` §5.4
(`0x1C` RfidInfo2, `0x70` Write tag) and `d11pro_verified.md` §3.8
(`0x0D` PrintQuality, `0x2E` SetVolume, `0x87` CompressCommand, `0xA7`
CompressImage).

| op | model(s) | handler VA | app name | handler behaviour (static) |
|---|---|---|---|---|
| `0D` | B31 2.27 | `0x0101F278` | PrintQuality | reply `0D` len 2 data `[02, <v>]`, `v = [0x20B24+6]` |
| `0D` | K2 1.16 | `0x0101F44C` | PrintQuality | same, `v = [0x23FD0+6]` |
| `1C` | B18 3.54 | `0x0101479C` | RfidInfo2 (0x1C→0x1D) | reply cmd `0x1D`; if tag-present `[0x2785C+8] != 0` copies UUID (8 B, `+0x14`), serial/string (`+0x34`, strlen), barcode (`+0x1C`) — same field shape as D11 Pro `0x1A` RfidInfo |
| `1C` | N1 5.11 | `0x0101A2C4` | RfidInfo2 | same shape, tag cache `0x29ABC` |
| `2E` | H1 3.13 / H1S 3.13 | `0x0101C6A2` | SetVolume | request `data[0]` 0..3 → `0x10118A6(v)` (`(v*5) or 0xE0` → `0x101183A`) + store `[0x20824+4] = v`; reply `3E` len 1 data `[01]` (ok) / `[00]` (value > 3) |
| `30` | B31 2.27 | `0x01024FB8` | (undocumented) | reply cmd `0x30`; `data[0]==2` → reply data = `02 06` + string `"BR8051"` (`0x102508C`); `data[0]==3` → `sprintf("%c%02d", [0x208F8+0x19], f(0x10270F0))`; else reply `[01 00]` |
| `30` | B1 6.28 | `0x01020ADC` | (undocumented) | same shape (own `"BR8051"` string + `%c%02d`) |
| `70` | H1 3.13 / H1S 3.13 | `0x0101C864` | Write tag (0x70→0x71) | reply cmd = `data[0]+0x70`; `data[0]==1` → reply `71` len 1 data `[<[0x20824+4]>]` (the same byte SetVolume `0x2E` writes); else `0x00 01` |
| `87` | K2 1.16 | `0x0101300C` | CompressCommand | args `(r0,r1,r2=out)`: u16 BE seq from `data[0..1]` must equal `[0x238AC+0x30]+1` (or 0 when counter 0); `0x1020A98(data+2, len-2, 0x238AC+0x2C, 0)`; ok → `[0x2046C]=1`, `[0x238AC+0x30]=seq`, state `[0x2387E]=0`; error → `[0x2046C]=0`, state 2; returns 1 |
| `89` | K2 1.16 | `0x01012E0C` | (undocumented) | reply **`0x88`** len 13 status snapshot: u16 BE `[0x238AC+0x30]`, byte `[0x238AC+0x32]`, u16 `[0x23D7C+8]`, bytes `[0x23D7C+2..3]`, u16 from `0x101F474()`, u8 from `0x101F530()`, state 0..2 from `0x1022B68()`, `00 00` |
| `89` | B31 2.27 | `0x01012E18` | (undocumented) | stub `movs r0,#1; bx lr` (2 bytes just before the `0x83` PrintBitmapRowIndexed handler at `0x01012E1C`) — always acks |
| `A7` | K2 1.16 | `0x0101309C` | CompressImage | same shape as `0x87` (seq check + `0x1020A98`, state `[0x2046C]`) |

Notes:

* The two K2 compression handlers (`0x87`/`0xA7`) are **not** a plain
  "decompress into a buffer": they check a sequence number against
  `[0x238AC+0x30]+1` and feed `0x1020A98` — the same pattern as a chunked
  receive path. The `0x89` handler replies `0x88` with a 13-byte counter
  snapshot (including the same `[0x238AC+0x30]` u16 and the state 0..2 from
  `0x1022B68()`), so the K2 trio `0x87/0x89/0xA7` is a
  compressed/windowed image-transfer group.
* `0x30` is undocumented in the app notes: it returns a board/version string
  (`"BR8051"` for sub-command 2 and a `"%c%02d"` formatted value for
  sub-command 3) on B31 2.27 and B1 6.28 (the two newest YC builds).
* `0x70` on H1/H1S is the `0x70→0x71` pair the app docs call "Write tag", but
  the H1 handler only reads the volume byte `[0x20824+4]` back for
  `data[0]==1`; there is no tag write in this handler.
* `0x0D` reply data is `[02, <value>]` (len 2) on B31/K2; `0x30` replies are
  `[02, 06] + "BR8051"` or a `%c%02d` string.

### 5.1 Frame-struct variants found while reading these handlers

The request/reply *struct* layout (not the wire frame, which is always
`55 55 cmd len data bcc AA AA`) differs across the YC family:

| image(s) | request `data[0]` at | reply len / data | evidence |
|---|---|---|---|
| D11_H / D11 Pro 4.28 | `[frame+6]` | len u16 at `+4..5`, data at `+6` | `0x40` handler `0x101438E`; `send_frame` `0x1015794` (`ldrh [r5,#4]`, copy from `r5+6`) |
| B31 2.27 | `[frame+6]` | len u8 at `+4`, data at `+5` | `0x40` `0x1014D36`, `0x21` `0x101824C`; `send_frame` `0x10159E0` |
| K2 1.16 | `ldr r0,[frame+8]; ldrb r0,[r0]` (pointer) | len u8 at `+4`, data at `+5` | `0x40` `0x1015286`; `send_frame` `0x1016800` |
| B1 6.28 | `[frame+8]` | len u32 at `+4..7` (`str`), data at `+8` | `0x40` `0x101ECF6`; `0x30` reply `str r5,[sp,#4]` |
| D11 23.11, D101 9.09, D110 13.15, D110_M 4.31, B18 3.54, H1/H1S 3.13, N1 5.11 | `[frame+5]` | len u8 at `+4`, data at `+5` | `0x40` handlers `0x101BE8A`, `0x101B8B0`, `0x101B944`, `0x1014512`, `0x1013F18`, `0x101C76A`, `0x1019E70`; B18 `0x1C` / H1 `0x2E` replies write data at `sp+5` |

So the D11 Pro 4.28 `len u16 @+4..5 / data @+6` reply struct is **not**
universal: the same-generation models (D11 23.11, D110, D101, D110_M, B18,
H1/H1S, N1) use a 1-byte length and data at `+5`, B31 2.27 keeps the D11 Pro
request offset but the 1-byte reply length, K2 moves the request data behind
a pointer at `+8`, and B1 6.28 uses a 32-bit length with data at `+8`.

## 6. Remaining offline items

* Non-YC (switch-based) images: the `tbb/tbh` switches are inventoried (§8)
  but the binary opcode → handler map of the `jc_protocol` SDK images (B203,
  A63/B32/Z401, B21*, B3S) is still unresolved — no opcode-indexed table or
  switch was found; needs a deeper trace of the logging-heavy frame handler.
* B1 Pro 2.18: the chunk container is parsed (§7.2) but the chunk payload is
  still high-entropy (compressed/encrypted; no matching codec in the other
  images, §8.5).
* P18/P1S 2.15: the image layout and the ASCII command set are listed (§7.3);
  the command → handler mapping is not traced (string references not found via
  literal/ADR/movw, §8.3).
* B16 5.13 / Hi-NB-D11 12.18 (`0x00000000`, no `tbb/tbh`): only layout and
  the Hi-NB-D11 RTOS task strings (§8.4); no protocol table found.

## 7. Non-YC images: table scan, B1 Pro container, P18/P1S (2026-12-26)

### 7.1 Handler-table scan (`analysis/tools/fw_table_scan.py`)

The non-YC images were scanned for `{u32 opcode, u32 handler|1, u32 0}`
(12-byte) and `{u32 opcode, u32 handler|1}` (8-byte) runs of >= 8 entries,
plus `tbb/tbh` switch tables (case count from the preceding `cmp rX, #imm`):

| image(s) | base | 12B tables | 8B tables | tbb/tbh | largest switches (cases) |
|---|---|---|---|---|---|
| A63, B32, Z401 7.07 (identical) | `0x08000000` | 0 | 0 | 23 | 42, 25, 16, 16, 16, 14, 14, 12 |
| B203 6.10 | `0x08000000` | 1 (not a handler table) | 0 | 23 | 42, 20, 16, 14, 14, 12, 11, 11 |
| B3S 35.19 | `0x08000000` | 0 | 0 | 24 | 42, 22, 20, 16, 15, 14, 12, 11 |
| B21-C2B, B21S-C2B 40.39 (identical) | `0x08000000` | 0 | 0 | 28 | 48, 24, 18, 17, 16, 14, 13, 13 |
| B21-L2B 3.03 | `0x08000000` | 0 | 0 | 16 | 23, 19, 13, 12, 11, 11, 11, 10 |
| B21 1.31 | `0x08000000` | 0 | 0 | 16 | 20, 19, 19, 13, 12, 11, 11, 10 |
| B16 5.13 | `0x00000000` | 0 | 0 | 0 | — |
| Hi-NB-D11 12.18 | `0x00000000` | 0 | 0 | 0 | — |

Findings:

* The **B203 6.10 "37-entry table" at `0x0801F79C`** (12-byte entries, opcode
  column identical to D110 13.15's table) is **not** a dispatch table: its
  second-column values (`0x080098C5`, `0x0800775D`, `0x080079E9`, …) point
  into strings/data, and no code reference to the table address was found
  (no literal, no ADR). It is something else (its opcode-shaped first column
  only repeats the D110 opcode list — possibly a per-command metadata table).
* The `0x08000000` images use **`tbb/tbh` switch dispatch** (16–28 switches
  per image, up to 48 cases; e.g. B21-C2B 0x0800A75A 0x30-way, the 42-way
  `tbh` at 0x08001A1E in B203/A63/B3S indexed by a RAM byte `[r6+1]`, and
  11-state frame-parser `tbb`s at 0x08016186/0x0801599E in B203).
* B16 5.13 and Hi-NB-D11 12.18 (base `0x00000000`, small RTOS images) have no
  `tbb/tbh` switches at all — a different code base (Hi-NB-D11 strings:
  `board_task`, `Print_task`, `protocol_decode_task`).

### 7.2 B1 Pro 2.18 payload = chunked container (structure decoded, content opaque)

`B1 Pro_2.18.bin` is a valid `0x18` container (payload 329,676 B = `0x507CC`,
header CRCs ok) whose payload has entropy 7.997. Its structure is:

```
payload (file 0x1C):
  +0x00  u32 total_uncompressed = 0x000759A0 (481,696)   = sum of all uncomp_len
  +0x04  u32 chunk_size         = 0x00008000 (32,768)
  +0x08  chunk 0, then chunk 1, ... 15 chunks in total, each at offset P:
         u32 comp_len      (P+0)   next chunk is at P + comp_len + 4
         u32 uncomp_len    (P+4)   0x8000 for chunks 1..14, 0x59A0 for the last
         data              (P+8)   comp_len - 4 bytes (the last 4 of the span
                                   are a 4-byte suffix, e.g. `c1 c6 ff 0f`)
```

Walk (verified: ends exactly at the payload end `0x507CC`, `sum(uncomp_len)
== 0x759A0`):

| # | off | comp_len | uncomp_len |
|---|---|---|---|
| 1 | `0x8` | `0x5EB8` | `0x8000` |
| 2 | `0x5EC4` | `0x5E4C` | `0x8000` |
| 3 | `0xBD14` | `0x5F0C` | `0x8000` |
| 4 | `0x11C24` | `0x60A4` | `0x8000` |
| 5 | `0x17CCC` | `0x5AD8` | `0x8000` |
| 6 | `0x1D7A8` | `0x5D24` | `0x8000` |
| 7 | `0x234D0` | `0x5C64` | `0x8000` |
| 8 | `0x29138` | `0x5F18` | `0x8000` |
| 9 | `0x2F054` | `0x59AC` | `0x8000` |
| 10 | `0x34A04` | `0x5CC4` | `0x8000` |
| 11 | `0x3A6CC` | `0x6180` | `0x8000` |
| 12 | `0x40850` | `0x5DB8` | `0x8000` |
| 13 | `0x4660C` | `0x33EC` | `0x8000` |
| 14 | `0x499FC` | `0x36A8` | `0x8000` |
| 15 | `0x4D0A8` | `0x3720` | `0x59A0` |

(next chunk offset = offset + comp_len + 4; sum of comp_len = `0x50788`.)

The chunk bytes are still uniform (entropy 7.997): not zlib/gzip, raw DEFLATE,
LZMA, zstd or the YC RAM-init LZ; an LZ4 block would need a 2-byte offset
within the first 13 literal bytes and does not fit either — so the payload is
likely **compressed + encrypted** (or an unknown codec). The decompressor
lives in the bootloader, not in this container → content remains opaque
offline.

### 7.3 P18 2.15 / P1S 2.15 (identical) — different family, ASCII command protocol

* 237,894 B (`0x3A146`), no `0x18` header, no Cortex-M vector table at 0.
* First 20 bytes: `12 02 00 01 0a c0 05 bc ac de 00 02 96 74 3c 0e 08 53 28 36`
  (`0x01000212 0xBC05C00A 0x0200DEAC 0x0E3C7496 0x36285308`), then at `0x14` a
  table of `0x0801xxxx` pointers (`0x08010149, 0x08010151, 0x08010153, …`
  with repeated `0x08010163` slots and gaps) — superficially a vector/handler
  table, but the pointed region (`0x08010148`) is not Thumb code (data).
  Readable Thumb code exists from about `0x08000200` (base `0x08000000`).
* Contains an **ASCII command protocol** (not the binary `55 55` frame):
  ` INQUIRY` (0x37CD), ` VERSION` (0x37E5), ` OK,VERSION<V%d.%02d><V%d.%02d>`
  (0x37F1), `ERROR,VALUE?` (0x381A), ` OK,STATUS` (0x5185), `ERROR,STATUS`,
  ` OK,VALUE<%d>` (0xAF79), ` ERROR,VALUE<%d>` (0xAED1), `ERROR,%s`,
  ` OK,GENERAL`/`ERROR,GENERAL`, ` OK,INSTANT`/`ERROR,INSTANT`,
  ` ERROR,PRINT`, ` ERROR,UPDATE`, ` OK,RFID`/`ERROR,RFID`,
  `RFID<%02x%02x%02x%02x%02x%02x%02x%02x><%s><%s><%s><%d><%d>YY` (0x1AE62,
  the same 8-byte UUID + barcode + serial + capacity + used fields as the
  binary RfidInfo) and `RFID<0000000000000000>YY` (0x1AEA2),
  `OK,INQUIRY<0` (0x10A9C), `@OK,INQUIRY<` (0x1AEF5).
* Debug console commands (like the YC jig console): `test flash`, `test sram`,
  `test motor pre/back/printer/carbon turn ... speed %dus`, `test get sensor`,
  `test rfid1`/`test rfid2`, `rfid read success`/`rfid read failed`.
* The `0x12345678` PWD_AUTH movs pattern is present (from the survey).

So P18/P1S is a different device family: an ASCII/text command protocol
`<CMD>` → `OK,<CMD><...>` / `ERROR,<CMD>` over the same kind of serial link,
with an RFID text readout and a `test` console. The command → handler mapping
was not traced yet.

## 8. Non-YC switches and P18/P1S references: what the static scan resolves (2026-12-26)

### 8.1 Switch inventory (`analysis/tools/fw_switch_map.py`)

Every `tbb`/`tbh` in the `0x08000000` images was decoded (case count from the
preceding `cmp rX, #imm`, case targets from the inline offset table, the
default target from the branch after the table):

| image(s) | switches | largest switches (va, kind, cases, distinct non-default targets) |
|---|---|---|
| A63 / B32 / Z401 7.07 | 23 | `0x0800140E` tbb 42 cases (12 distinct); `0x0800CEFA` tbh 25 (25); `0x0800C87A` tbb 16 (15); `0x0800A8B4` tbb 16 (14) |
| B203 6.10 | 23 | `0x08001A1E` tbh 42 (14); `0x08012324` tbh 20 (20); `0x0800B756` tbb 16 (5); `0x080063A0` tbb 14 (10) |
| B3S 35.19 | 24 | `0x0800150A` tbb 42 (12); `0x0800C3CE` tbh 22 (19); `0x0800B5F2` tbb 20 (16); `0x08006A4A` tbb 16 (5) |
| B21-C2B / B21S-C2B 40.39 | 28 | `0x0800A75A` tbb 48 (32); `0x0801148E` tbh 24 (24); `0x0800887C` tbb 18 (18); `0x08008952` tbb 17 (17) |
| B21-L2B 3.03 | 16 | `0x08013C20` tbh 23 (23); `0x08010986` tbh 19 (19); `0x08009A64` tbb 13 (10) |
| B21 1.31 | 16 | `0x08013DF8` tbb 20 (20); `0x08015F0A` tbh 19 (19); `0x08010C2E` tbb 19 (19) |
| B16 5.13, Hi-NB-D11 12.18 | 0 | — (no `tbb/tbh` at all) |

### 8.2 What the biggest switches dispatch on (not opcodes)

* **42-case `tbh`** (B203 `0x08001A1E`, A63 `0x0800140E`, B3S `0x0800150A`):
  bound by `cmp r1, #0x2a`; `r1` is a RAM byte (`ldrb r1, [r6, #1]`, `r6 =
  fp + 0xa`, `fp = [0x20000196]` in B203) — a **state / protocol-type**
  selector, not the frame opcode. Most cases collapse onto the default
  (`0x08002CFA` → `b 0x08002F10`; 14 distinct non-default targets in B203).
* **48-case `tbb`** (B21-C2B / B21S-C2B `0x0800A75A`): immediately preceded by
  an ASCII-digit parse (`c - 0x30 <= 9`, `r1 = r1*10 + digit`) — a **text /
  console command** dispatcher (numeric command index), not the binary
  opcode map.
* **20/23/24/25-case all-distinct switches** (e.g. B203 `0x08012324`, B21
  `0x08013DF8`, B21-L2B `0x08013C20`, A63 `0x0800CEFA`): switch on RAM state
  bytes (B203 `0x08012324` reads `[0x2000CBC4]` and touches `0x40010814`), so
  they are hardware/print state machines.
* **B203 `55 55` frame parser** (`jc_protocol`): byte-level state machine on
  `[r4+0x109]` (states `0..0x0A`, 11-case `tbb` at `0x08016186` and
  `0x0801599E`); `cmp r5, #0x55` at `0x080159D6`, `0x08015A52`, `0x080161A2`,
  `0x080161E0` and `cmp r5, #0xAA` at `0x08015BA8`, `0x08015C36`, `0x080163BC`,
  `0x0801644C`; on `0xAA` it sets state `0x0A` (`0x080163E4`); the per-byte
  loop tail is `ldr r0,[sp,#0x14]; cmp r6,r0; blo.w 0x08016176`
  (`0x080164AE`). Logging (`%d,%s,line:%04d, …`) dominates the paths.
* **Opcode → handler map: not found.** After (a) the 12-byte/8-byte table scan
  (`fw_table_scan.py`), (b) decoding every `tbb/tbh` case target and its
  dispatch value, and (c) clustering `cmp rX, #imm8` against the D110/D11 Pro
  opcode set (hits are repeated per-handler `if` checks like `01 03 20`, no
  single opcode-indexed switch), the non-YC binary command dispatch stays
  **unresolved**: it is not table-driven in the scanned shapes (likely a
  compare chain inside a logging-heavy function, or a pointer table not
  addressed by literal/ADR).

### 8.3 P18/P1S: string → handler references not found

Scans for references to the ASCII command strings (`0x37CD` INQUIRY, `0x37E5`
VERSION, `0x1AE62` RFID<...>, `0x10A9C` OK,INQUIRY<0) found **no** literal
word (`base + offset`), no `ADR`, and no `movw/movt` (#0x37CD/#0x37E5) in the
image; the image's 82 in-image pointers (`0x0801F108`, `0x0801EB67`,
`0x0802F108`, …) do not touch the string area. So the P18/P1S command →
handler mapping stays unresolved (the string base may be relocated at runtime
or addressed through a table we have not located).

### 8.4 B16 5.13 and Hi-NB-D11 12.18 (`0x00000000` vector table)

* Both are small images (48,712 / 50,416 B), no `tbb/tbh`, no `{op, handler}`
  table, no `yc_*.c` strings.
* Hi-NB-D11 carries RTOS task-name strings (`board_task`,
  ` sensor_reporting_Task`, ` Print_task`, ` protocol_decode_task`), a
  `D11-1357246888` name and `HardwareFault` / `AT+NAME=?` — an RTOS firmware
  (different SDK from the `jc_protocol` / YC ones).
* B16 5.13 strings are mostly code noise (no protocol strings found).

### 8.5 B1 Pro chunk codec — no match in the other images

A scan of every local image for a *chained* `{u32 len, u32 0x8000}` layout
(next header at `P + len + 4`) finds only B1 Pro (chain of 14 steps; plain
`0x8000` constants elsewhere are unrelated). None of the other families
(YC RAM-init `{src,dst,len,fn}` records; non-YC switch images) carries a
decompressor or a matching chunk container, so there is no codec candidate to
borrow — the B1 Pro chunk payload stays opaque offline.

## 9. ADR reference pass: P18 command handlers, B203 `yc_1021w` (2026-12-26)

### 9.1 Root cause of the "no references" result and the fix

Thumb `adr` immediates are **PC-relative**: capstone reports the raw immediate,
so the target must be computed as `((addr + 4) & ~3) + imm` (and, for the
P18 image, `(addr + 4) + imm` when PC is not 4-aligned matched the literals).
Earlier scans compared the raw immediate against absolute addresses and found
nothing. Verified on a known case: `0x080159E8 adr r0, #0x310` →
`0x08015CFC` = `..\jc_protocol\protocol_common.c`.

New tool: `analysis/tools/fw_strrefs.py` — resolves both `adr` and
`ldr rX,[pc,#imm]` literal references to strings (`--str NAME` or `--all`).

### 9.2 P18/P1S command → code sites

P18 base is `0x08000000` (no vector table at 0; first bytes `12 02 00 01 …`).
Helpers: `memcpy` `0x0800016C`, `strlen` `0x080001EA`, `memcmp` `0x080001F8`,
`sprintf` path `0x080028EE`, frame/response send `0x080027CE`.

| string (file off) | ADR site(s) | what the code does |
|---|---|---|
| `INQUIRY\r\n` (0x37CE) | `0x080033DA` (n=9) | `memcmp(buf, …)` → INQUIRY branch `0x080033E6…0x08003450` |
| `VERSION` (0x37E6) | `0x0800345E` (n=7) | builds `OK,VERSION<V%d.%02d><V%d.%02d>` (`0x0800347E` → format at 0x37F2) via `0x080028EE`, appends `YY`/`YN` + `\r\n` |
| `VALUE` (0x3812) | `0x08003530` (n=5) | VALUE command compare |
| `ERROR,VALUE?\r\n` (0x381A) | `0x08003594` | VALUE error reply |
| `OK,RFID\r\n` (0x5CE9) | `0x08005988` | RFID reply block around `0x080059xx` |
| `ERROR,RFID\r\n` (0x5CF6) | `0x080059CC` | RFID error reply |
| `PRINT<%d><%d><%d>YY` (0x1AE42) | `0x0801AADA` | second handler block at `0x0801Axxx` |
| `…ID<0000000000000000>YY` (0x1AEA4) | `0x0801AB70` | all-zero RFID placeholder reply |
| `…QUIRY\r\n` (0x1AEC8) | `0x0801AB94` | INQUIRY text (second block) |
| `…DATE\r\n` (0x1AEE8) | `0x0801ABC4` | DATE reply |
| `…,INQUIRY<` (0x1AEF8) | `0x0801AC14` | INQUIRY reply suffix |

Caveat: for some sites the computed ADR target lands 1–3 bytes inside the
literal (e.g. `0x08005988` → 0x5CEC = `,RFID\r\n`; `0x080059CC` → 0x5CF8 =
`ROR,RFID\r\n`; `0x08003530` → 0x3814 = `LUE`), while at sites where PC was
not 4-aligned the non-aligned base matched exactly (`INQUIRY\r\n`, `VERSION`,
`PRINT<…>`). The string ↔ code-site mapping is unambiguous by proximity, but
the exact ADR base convention of this image still needs one confirmation.

### 9.3 B203 (`yc_1021w` SDK + jc_protocol layer)

ADR hits in B203:

* `0x080087CC` → 0x08008864 `%d,%s,line:%04d,  cmd locked!!` and
  `0x080087D4` → 0x08008888 `cmd locked!!` — in the send-frame routine around
  `0x080087xx` (it also logs `temp buff is full` at 0x08008850 and
  `..\yc_1021w\yc_1021w.c`). That routine: checks a cmd-lock flag and the
  temp-buffer fullness, logs and returns 0 on failure; the success path builds
  a frame (`[sp]=r5`, `[sp+1]=[r4+1]`, `[sp+2]=[r4+2]`, payload = `[r4+4]`
  length `[r4+2]` via `0x0800016C` memcpy) and calls `0x0800CB20`.
* `..\yc_1021w\yc_1021w.c` is the only `yc_*` path string in the
  `0x08000000` images (B203 only) — the other switch images (A63/B32/Z401,
  B3S, B21*) have no `yc_*.c`/`..\` path strings, so B203 is the one that
  carries the Yichip `yc_1021w` SDK on top of jc_protocol.

### 9.4 Status after this pass

* P18/P1S: command/response string → code-site map now known (table above);
  INQUIRY and VERSION bodies read (memcmp → sprintf → send); the RFID/VALUE/
  PRINT/UPDATE bodies and the full command dispatch are not fully decoded.
* B203: SDK identified (`yc_1021w`), send-frame guard located; the binary
  opcode dispatch is still not isolated (no opcode-indexed table/switch).
