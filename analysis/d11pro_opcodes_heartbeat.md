# D11 Pro 4.28 — undocumented opcodes, heartbeat/PrintStatus fields, RAM layout

Status: static analysis of `local/firmware/D11_Pro_4.28.bin` (payload base
`0x01010000`, file header `0x1c`). Follows up the "Remaining unknowns" list of
`analysis/d11pro_verified.md` §5. No hardware needed; live bytes quoted below
are from the 2026-12-25 COM4 SPP session (`local/hw_20261225/`).

## 1. Undocumented opcodes

### 1.1 `0x50` → `0x60` — telemetry push (start) / `0x61` = stop

Handler `0x01015924`:

| Step | Code | Meaning |
|---|---|---|
| set flag | `0x01015938` `[0x207ec+0x1c] = 1` | "telemetry stream active" |
| arm timer | `0x01015942` `0x10204a4(200, 1400, 0)` | timer struct `0x21cec`: `[+0x1e]=3` (type), `[+0x2]=1400`, `[+0xc]=200*0x18=4800` ticks, `[+0x1c]=1` (active) |
| reply | `0x60` len 8 | 4 × u16 BE from RAM `0x3cb12`: `[+4]`, `[+8]`, `[+6]`, `[+0xa]` |

Field names (from writers/readers):

* `0x3cb12+6` / `+0xa` — **battery ADC channel 1 / channel 2** (raw 12-bit):
  sampled by `0x101b4f0` (`0x10114d4(1)` → `+6`, `0x10114d4(2)` → `+0xa`,
  clamped to ≥ 0x400) and by `0x10256c0` (10× loop `0x101dfa8(1)/(2)`);
  `+0xa` × 330 >> 12 is the battery percentage used by the heartbeat (§2).
* `0x3cb12+4` / `+8` — no writer in the image (BSS zero); reserved/zero in
  the `0x60` reply.
* (`0x3cb12+0` / `+2` = temperature ch4/ch3 via `0x101dfa8(3)/(4)`; `+0xc` =
  `0x101dfa8(5)` = ch6 temperature; not part of the `0x60` reply.)

Streaming: the main loop `0x1018b84` checks `[0x207ec+0x1c]` at `0x1018bd2`.
While it is 1 and the timer is still active (`0x101fdf4` = `[0x21cec+0x1c]`
returns 1) it calls `0x1015fc0` at `0x1018bf4`, which builds the same 8-byte
`0x60` frame and pushes it every loop iteration. When the timer expires
(`0x10204e4` clears `[0x21cec+0x1c]` at `0x1020504`), the loop clears
`[0x207ec+0x1c]` and calls `0x1016008` → **`0x61` len 1 data `01`** (stream
end). So `0x50` = "start pushing battery telemetry (`0x60`) for a bounded
window", `0x61` = end marker. No `0x50` capture exists in the 2026-12-25 logs
(not sent during that session).

### 1.2 `0x80` → `0x81` and `0x8B` → `0x8C` — print-ready check / arm

`0x0101B590` (`0x80`) and `0x01023254` (`0x8B`) are the same routine with two
differences (0x8B requires request data byte `1`, and sets mode flag
`[0x20104]=1` instead of 0). Reply data is **one status byte** `r4`:

| Value | Condition (checked in order) |
|---|---|
| `0` | ready: `[0x203c0]` ∈ {0, 7} **and** `0x10218a0()` = `[0x21d0c]` == 0 **and** `[0x2080c]` == 0 **and** `(error_word & 0x93)` == 0 **and** `[0x204f1]` == 0 |
| `1` | error word bit 0 set (CoverOpen) |
| `2` | error word bit 1 set (LackPaper) |
| `3` | `0x10218a0()` != 0 (print-job state struct `0x21d0c` busy) |
| `8` | not ready for any other reason (state, `[0x2080c]`, error bits 0x93, `[0x204f1]`) |

On "ready": `[0x2080c] = 1` (session/armed flag), `[0x207ec+4] = 0`,
`[0x20104] = 0` (`0x80`) or `1` (`0x8B`). `0x8B` with a data byte other than
`1` replies cmd `0x00` len 1 data `01` (unsupported) instead of `0x8C`.

Field roles: `0x21d0c` is a 0xd4-byte print-job state block (zeroed by
`0x1020d48`), `[0x21d0c]` = job state/phase, `[0x21d0c+5]` = sub-state
(`0x1021894`); `[0x203c0]` = printer state byte (0/7 idle); `[0x2080c]` =
armed/session flag set by these two handlers; `[0x20104]` = mode flag read by
the template/row-setup path at `0x10178a4` (0 = 1-bit `0x85` rows, 1 = the
`0x8B`-armed variant); `[0x204f1]` = "print lock" checked by `PrintStart`
(`0x1018460`). These two opcodes are the newer "print session begin" pair
(pre-check + arm) that the 47-opcode table exposes next to the classic
`PrintStart 0x01`.

### 1.3 `0xA4` → `0xB4` — static 2-byte parameter

Handler `0x0101C850` (no RAM reads, no side effects): request data byte `2` →
`00 78` (120); data byte `1` or anything else → `00 DC` (220). It is a
constant lookup table only.

## 2. Heartbeat `0xDC` handler `0x010150E4` — exact `0xDD` / `0xD9` layout

Request byte = `[frame+6]` selects the reply: `1` → `0xDD` (10 B), `2` → `0xDF`
(12 zero bytes), `3` → `0xDE` (10 B, PrinterInfo), `4` → `0xD9` (11 B).

### `0xDD` (type 1), data = 10 bytes

| Off | Source | Meaning | Live |
|---|---|---|---|
| 0–1 | u16 BE `[0x207ec+8]` | **battery voltage, mV** (filtered/calibrated) | `1f e4` = 8164 mV (8.16 V, 2S pack) |
| 2–3 | u16 BE `[0x3cb12+0xa] * 330 >> 12` | battery **percentage** from ADC ch2 | `00 64` = 100 |
| 4–5 | same as 2–3 | same percentage (second copy) | `00 64` |
| 6 | constant `0x32` | 50 | `32` |
| 7 | `0x32 + [0x20090+0x1e] / 100` | 50 + `0x1025510()`/100 (signed 16-bit at `0x20090+0x1e`, live 2400 → 74) | `4a` |
| 8 | `[0x20090+0x1c]` bit2 ? 0 : 1 | status flag inverted (live 1 → bit2 clear) | `01` |
| 9 | `[0x207ec+0xa]` | **battery level 0..4** (0x101b62c thresholds 8/34/56/78; also clears/sets error bit2 LowBattery) | `04` |

`[0x207ec+8]` (the varying `0x1f88`..`0x1f92` in the old notes) is written by
`0x101c578` (caller: battery monitor `0x1025ee8`): input = `[0x20090+0x22]`
(ADC ch4 value via `0x101dfa8(3)` → `0x10115a8(4)`), 21-sample sliding average
(`0x10208ac` on table `0x3cb9c`), `× 3.7` float (0x406ccccd), calibration
offset subtraction (`0x101b550`, table `0x1032dac`), then a 16-sample moving
average (`0x101c520`). Values 8072..8082 mV idle, 8164 mV after charging —
i.e. the battery pack voltage in mV, slowly varying.

`[0x20090+0x1e]` is set by `0x1025aa8` from `0x1025510()` (a float-derived
counter; live 2400) and drives the "50 + value/100" heartbeat byte; it is not
the battery percentage.

### `0xD9` (type 4), data = 11 bytes

| Off | Source | Meaning | Live |
|---|---|---|---|
| 0–1 | u16 BE `[0x207ec+8]` | battery voltage mV | `1f e9` = 8169 mV |
| 2 | `[0x207ec+0xa]` | battery level 0..4 | `04` |
| 3 | `0x32 + [0x20090+0x1e]/100` | same as `0xDD` byte 7 | `4a` |
| 4 | error word bit 0 | **cover open** (1 = open) | `00` |
| 5 | error word bit 1 | **lack paper** (1 = no paper) | `00` |
| 6 | `[0x491c8+8]` | **roll tag present** (1 = present) | `01` |
| 7–10 | 0 | unused (ribbon fields) | `00 00 00 00` |

So the old note "lid byte 01 (inverted: 1 = closed) and charge level 04" was
wrong for `0xDD`: byte 8 is the inverted `[0x20090+0x1c]` bit2 flag and byte 9
is the battery level. In `0xD9` bytes 4/5/6 are the live cover/paper/tag
flags (inverted polarity: 1 = error/present).

## 3. `PrintStatus 0xA3` → `0xB3` handler `0x0101C6A0` — 8-byte layout

| Off | Source | Meaning |
|---|---|---|
| 0–1 | u16 BE `[0x207c8+8]` | completed page counter |
| 2 | `[0x207c8+2]` | print % |
| 3 | `[0x207c8+3]` | feed % |
| 4–5 | `0x101fbbc()` | **remaining label/paper length value** (u16, see below) |
| 6 | `0x101e03c()` or 5 if `[0x203bc]` != 0 | error code (0 = ok) |
| 7 | state: `0x10218a0()` normalised (0→1, 5→2) | printer/job state |
| 8 | 0 | — |
| 9 | `[0x207c8+6]` | job flag byte |

Bytes 4–5 are **not an ADC/sensor**: `0x101fbbc` (only caller: `0x101c7b8`) is
computed from the label template entry (`0x3c6f4` table, current index
`[0x3c854+0xd]`, fields `+0x22`/`+0x24`/`+0x26`/`+0x28`) and the feed/row
counters at `0x3c834+0x30`/`+0x34`/`+0x38`, returning `(r1 + r2 - 1)` (u16).
Live: `0x1516` (5398) at idle, dips while the paper feeds (`0x14c7`, `0x150a`,
`0x1477`, `0x14d0`, `0x1470`) and returns to `0x1516` when the page completes;
`0x05b1` right after the gray job. The handler may zero it (`r4 = 0`) when
`[0x207c8+0x1e] - page < 0x13` and `0x101db00() < 0x12`.

## 4. RAM layout / stack / GATT blob

* **Initial SP = `0x00070000`**: vector table word 0 (`0x01010000`) is
  `0x00070000`; startup `0x010100E4` does `ldr r0,=0x70000; mov sp,r0`, runs
  the init records (`0x01010F34`), then jumps to `0x0101F9F4` (main). The
  stack grows down from `0x70000`; RAM ends at `0x70000` (448 KB) and the BSS
  init record ends at `0x492D0` (0x207C8 + 0x28B08), leaving `0x492D0..0x70000`
  (~158 KB) for heap/stack.
* Init records: `0x01033F6C {src=0x1033F8C, dst=0x20004, len=0x7C4,
  fn=0x1011356}` (compressed RAM init, includes the TEA key at `0x207A8`),
  then `0x01033F7C {src=0x103420C, dst=0x207C8, len=0x28B08, fn=0x101AA62}`
  (BSS zero-fill; `0x101AA62` is a `memset(dst,0,len)` loop).
* Feature-flag table: `0x01033F34` → pointer `0x01033EB1`, one byte per index
  (bit 0 read by `0x01010F60`).
* **GATT blob** at `0x01033F70`..: header `04 00 02 00 c4 07 00 00 56 13 01 01
  0c 42 03 01`, then a packed record stream starting `0x01033F80` (`c8 07 02 00
  08 8b 02 00 62 aa 01 01 01 44 12 4c 12 02 d0 09 9a a4 02 01 c5 06 02 01 cb
  36 6e 10 01 10 09 1e 20 51 02 2c ff 29 50 02 3c 10 0a 21 07 7d 07 14 04 0e
  04 01 03 fc 12 2a 10 16 10 ...`). The NIIMBOT BLE service UUID appears in
  on-air byte order at `0x01033FD2`: `9f 9f 10 0f c1 58 bd 32 b6 9e 4c 21 9c
  c9 d6 f8 be` (= reversed `bef8d6c9-9c21-4c9e-b632-bd58c1009f9f`), followed by
  repeated `0c 32 <lo> 4b <hi> ...` records (the characteristic/descriptor
  entries). No code literal points into the blob (the Yichip BLE stack locates
  it via its own table), and the record encoding is a compact Yichip format
  rather than a flat attribute table — full decode still needs the Yichip SDK
  format; only the header, the service UUID and the repeated record pattern
  are confirmed.

## 5. Function-level names pinned down (app / router / driver)

| VA | Name | Evidence |
|---|---|---|
| `0x0101F9F4` | main entry (after init) | thunk `0x010100EC` → it; calls `0x101EF24`, loop `0x101BE58` + `0x1018B84` |
| `0x0101BE58` | per-loop task chain | calls `0x10124D4`, `0x101C018`, `0x10278CC` (console) |
| `0x01018B84` | main loop tick (10 ms / 100 ms / 1 s timers) | calls RFID state machine, battery, print status |
| `0x01015848` | packet router (opcode dispatch) | special cases `0x50`, `0x8E`, `0xF5`, `0x90..0x9F`, `0xDC` |
| `0x0101570C` | dispatch via 47-entry table | index from `0x203D0` |
| `0x01015794` | frame send / reply builder | used by every handler |
| `0x0101573C` | low-level frame write | — |
| `0x0101E0E8` | `get_main_state()` → `0x207EC` | `ldr r0,=0x207EC; bx lr` |
| `0x0101E03C` | `get_error_code()` (bypassable) | `0x101E054` + `[0x207EC+0xB]` |
| `0x0101E054` | error-word → lowest-set-bit+1 | bit0..19 |
| `0x010144E8` | set/clear error bit helper | `0x1013A04`, `0x1017E80` |
| `0x01017E80` | error-flag write + log/beep helper | — |
| `0x010218A0` / `0x01021894` | `get_job_state()` / `get_job_substate()` | `[0x21D0C]` / `[0x21D0C+5]` |
| `0x0101FDF4` | `timer_active()` → `[0x21CEC+0x1C]` | used by main loop + `0x50` stream |
| `0x010204A4` | `arm_timer(delay, period, arg)` | timer struct `0x21CEC` |
| `0x010204E4` | timer state machine | clears `[0x21CEC+0x1C]` |
| `0x010150E4` | heartbeat `0xDC` handler | builds `0xDD/0xDF/0xDE/0xD9` |
| `0x01015924` | `0x50` telemetry-stream start | §1.1 |
| `0x01015FC0` / `0x01016008` | push `0x60` / end `0x61` | §1.1 |
| `0x0101B590` / `0x01023254` | `0x80` / `0x8B` print-ready check | §1.2 |
| `0x0101C850` | `0xA4` static parameter | §1.3 |
| `0x0101C6A0` | PrintStatus `0xA3` handler | §3 |
| `0x0101FBBC` | remaining-label-length calculator | §3 |
| `0x0101C578` | battery voltage filter (mV) | §2 |
| `0x0101C520` | 16-sample moving average | ring `0x3CC18` |
| `0x0101B62C` | battery level update (0..4, error bit2) | thresholds 8/34/56/78 |
| `0x0101B4F0` | battery/temperature periodic sampler | ADC ch1/ch2 + temp ch3/4 |
| `0x0101DB14` | fuel-gauge level lookup (table `0x1032DD8`) | returns level 0..4 |
| `0x010114D4` | `adc_read(channel)` | `ADC_GetResult_Shift`, yc_adc.c |
| `0x010115A8` | calibrated ADC conversion (ch → value) | table `0x3CD2C` |
| `0x0101DFA8` | sample ch 1..5 (battery/temp) | `0x10114D4` + `0x10115A8` |
| `0x01010F34` | run init records (`0x1033F6C`/`0x1033F7C`) | startup |
| `0x01010F58` | feature-flag table getter | `[0x1033F34]` |
| `0x010278CC` | USB CDC console line parser | `#…` → `0x10240C0`, `test …` → `0x102637C` |
| `0x010240C0` | `#…` console command handler | `#10001`..`#20101` |
| `0x0102637C` | `test …` jig command handler | `test rfid1/2`, `rfidMode`, … |
| `0x0101A5E8` / `0x0101A60C` | console ring available / pop | ring `0x48160` |
| `0x0101DC5C` | console line buffer getter → `0x47750` | — |
| `0x01015D18` | ISO14443A select + `PWD_AUTH` | §2.3 of `d11pro_rfid_r5.md` |
| `0x01015D78` | `PWD_AUTH(0x12345678)` | expects PACK `0x5555` |
| `0x01015DF8` / `0x01015F46` | tag READ `0x30` / WRITE `0xA2` | 16-byte / 4-byte block ops |
| `0x01018C40` / `0x01018CA0` | TEA decrypt / encrypt | key `0x207A8` |
| `0x0101C5D0` | CRC32 (reflected, table `0x1033A54`) | — |
| `0x01024C3C` | tag verify (TEA + 2×CRC32) | — |
| `0x01024EF4` | tag read-verify-writeback | — |
| `0x0101F1D8` / `0x0101F158` | tag fail (sets bit19) / tag ok (clears bit19) | — |
| `0x01027518` | counter accounting (+ limit check → bit19) | — |
| `0x0102758C` | printing-history record update | — |
