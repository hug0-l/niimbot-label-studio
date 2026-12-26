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
`YC3122`) and have no static/RAM dispatch table in the `u32 opcode / u32
handler|1 / u32 0` shape — except **B203 6.10**, which has a static 37-entry
table at VA `0x0801F79C` (same layout/opcode set as D110 13.15: `50 f5 c1
40 01 03 13 15 dc 1a 86 e3 f3 83 84 85 21 23 26 8e da 20 54 52 27 28 91
9b 9c 92 a3 a4 a5 c3 a6 80 82`) and the `jc_protocol` SDK strings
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
