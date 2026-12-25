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

**LIVE WARNING (2026-12-25, `d11pro_hw_20261225.md` §7):** `0x80 01` is **not
a passive query**. On the real D11 Pro it returned `0x81 00`, set
`[0x2080c]=1`, and the main-loop state machine `0x1025490` called `0x1016FE8`
(session start) — the printer then fed/printed a label. `0x8B 01` right after
returned `0x8C 03` (busy). `CancelPrint 0xDA`, `PrintEnd 0xF3` and
`PrinterFree 0xC3` did **not** clear job state `[0x21d0c]` (the only zeroing
paths are boot `0x10221A4 → 0x1020D48` and power-off `0x1020B4C → 0x102321C`);
a power cycle returned the printer to idle (`0xA3` state 0, `0x80` → `00`).
Do not send `0x80`/`0x8B` unless starting a job.

Also live: `0x54` (RfidSuccessTimes) is stable while idle and increments by 1
for every `0x1A` RfidInfo call (each call triggers one RFID read) — it is not
a print counter. Live `0x50 01` returned `0x60 00 00 00 00 05 12 04 e6`
(+4=0, +8=0, +6=ADC ch1 `0x512`, +0xa=ADC ch2 `0x4e6`); no repeated `0x60`
pushes were captured in the 3–6 s after the reply.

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

## 6. Protocol handler second-pass naming (D11 Pro 4.28)

Tool: `python analysis/tools/fw_callgraph.py` dumps the 47 handlers with their
BL callees. All VAs are Thumb (payload base `0x01010000`). "reply" is the
response command byte the handler builds (0xDB = `In_PrintError`).

### 6.1 Shared helpers named in this pass

| VA | Name | Evidence |
|---|---|---|
| `0x01015794` | `send_frame(frame)` | every handler ends with it |
| `0x0101573C` | `frame_write()` | router-side low-level writer |
| `0x01015848` | `packet_router()` | opcode dispatch + `0x90..0x9F` OTA special case |
| `0x0101570C` | `dispatch_opcode()` | 47-entry table lookup |
| `0x0101E03C` / `0x0101E054` | `get_error_code()` / `error_word_to_code()` | §2.1 |
| `0x0101E0E8` | `get_main_state()` → `0x207EC` | `ldr r0,=0x207EC; bx lr` |
| `0x010144E8` / `0x01017E80` | `set_error_bit()` / `write_error_flags_log()` | §2.1 |
| `0x0101F94C` | `event_log_push(evt_hi, evt_lo)` | appends `(hi<<16)|lo` to ring at `0x20AA0` (count at `[0x20AA0]`, 4-byte slots), caps count*4 at `0x1000`, stores at `[[0x20010]+4]+8` |
| `0x01010182` | `memset(dst, len)` | — |
| `0x01010150` | `memcpy(dst, src, len)` | — |
| `0x010101DA` | `strlen(s)` | — |
| `0x01010258` | `strncmp(a, b, n)` | PrinterInfo prefix matching |
| `0x01010204` | `memcmp(a, b, n)` | §2.3.1 |
| `0x010100FC` | `udivmod(n, d)` → r0=q, r1=r | heartbeat / history / RTC |
| `0x01010128` | `div100(n)` helper | heartbeat `0x32 + n/100` |
| `0x0101A89E` | `switch_jump(inline_table, idx)` | inline table after the BL (D11: `0x10223E6`) |
| `0x0101A824` | `sprintf(buf, fmt, ...)` | — |
| `0x01010278` | `snprintf(buf, fmt, ...)` | — |
| `0x0101DB40` | `get_dev_info()` → `0x47456` | `ldr r0,=0x47456; bx lr` |
| `0x0101DB00` | `paper_list_index_delta()` | `([0x3C854+0xC] - [0x3C854+0xD]) mod 20` |
| `0x0101FB5C` | `remaining_feed_length()` | §3 |
| `0x0101FBBC` | `remaining_label_length()` (u16) | PrintStatus bytes 4–5, §3 |
| `0x010218A0` / `0x01021894` | `get_job_state()` / `get_job_substate()` | `[0x21D0C]` / `[0x21D0C+5]` |
| `0x010230C4` | `job_state_update()` | `[0x21D0C+6]=0`, `[0x21D0C+4]=1` |
| `0x0102248C` | `pause_job()` | `[0x21D0C+4]=0`, `[0x21D0C+5]=3` |
| `0x01020E64` | `print_job_reset()` | clears job flags / timer event (CancelPrint, PrintEnd) |
| `0x01020E08` | `set_print_cache_profile(mode)` | mode 1 → `0xB1A` (2842), mode 3 → `0x5B3` (1459), else `0x1518` (5400); matches `0xB5` fields |
| `0x01016034` | `send_print_error(code)` | builds `0xDB` len 1 `[code]` |
| `0x0101CB9C` / `0x0101CC28` | `print_cache_free(key)` / `print_cache_alloc(key, size)` | 12-byte slots at `0x40CA8` (key u16), buffers `0x42D68`/`0x43B68` |
| `0x01023C9C` | `row_commit()` | template `+0x28` vs r0; sets `[0x207C8+0x1C]=1` (row handlers) |
| `0x0101DE80` | `nibble_checksum(buf, len)` | nibble table `0x102A4AE` |
| `0x01023090` | `value_to_state_code(v)` | 0x28..0x32→3, 0x33..0x3C→4, 0x3D..0x46→5, 0x47..0x50→6, 0x51..0x5A→7, else 8 |
| `0x01027440` / `0x01027458` | `calibration_start()` / `calibration_reset()` | `[0x200DC]` + 0x54-byte buffer `0x3CC36` |
| `0x01025B8C` | `battery_percent_compute()` | ADC ch2 → `[0x20818+0x34]` |
| `0x01015B74` / `0x01015988` / `0x01013E9C` | `rtc_set_datetime(y,m,d,h)` / `rtc_read_datetime()` / `is_leap_year(y)` | PrinterConfig2 item 8/2; days table `0x102A3C6` |
| `0x010204A4` / `0x010204E4` / `0x0101FDF4` | `arm_timer()` / timer ISR state machine / `timer_active()` | §1.1 |

### 6.2 The 47 handlers

| Op | Handler | Reply | Semantics / named internals |
|---|---|---|---|
| `01` | `010183B4` | `02` | PrintStart: error check → job guards (`0x10218A0`, `0x101FDF4`, `[0x204F1]`) → `set_print_cache_profile` (`0x1020E08`), resets `[0x207C8+0x1C/8/0x1E]`, `print_cache_free`/`alloc` (`0x101CB9C`/`0x101CC28`), event log `0x0601`; clears `[0x207EC+0xB]` flag path (§2.6) |
| `03` | `010146F4` | `04` | PageStart: static ack (no state change) |
| `05` | `0101C914` | `06` | PrinterLog: reads log buffer at `0x47730` (count `[0x47730+0xC]`; if 0 clears struct and replies empty), else copies up to 0xC8 bytes |
| `07` | `010250E8` | `08` | PrinterConfig2: item `[+4]` = 8 → RTC set (year 1970..2100, month 1..12, day by `0x102A3C6`, hour 0..23, min/sec 0..59; `is_leap_year` → `rtc_set_datetime`); item 2 → `rtc_read_datetime` |
| `09` | `0101F050` | `0A` | GetKeyFunction: key index `[+4]`, sub `[+6]`; reads key/function table at `0x20A40` |
| `0B` | `0101DE08` | `0C` | AntiFake: 60-byte page `data-1` of the string at `0x2083D` (length via `strlen`, clamped to 0x3C) |
| `13` | `01018144` | `14` | SetPageSize: error check; stores rows/cols/copies, resets `[0x3C834+0x30]`, `paper_list_index_delta` |
| `15` | `010180E0` | `16` | PrintQuantity: error check; sets copies / page counter |
| `1A` | `0101525C` | `1B` | RfidInfo: `0x1024B2C`/`0x1024C28`/`0x1024DCC` (RFID reset/bit/verify), copies UUID/serial/barcode/capacity/used/type from `0x491C8` |
| `20` | `010150C0` | `30` | PrintClear: static ack `0x30 [01]` |
| `21` | `01018024` | `31` | SetDensity: guards `get_job_state()==0`, `timer_active()==0`, `[0x47484+0x24]` vs `+0x20`; range 1..5; stores density |
| `23` | `01018310` | `33` | SetLabelType: same guards; accepts 1/2; stores label type |
| `27` | `01017FA8` | `37` | SetAutoShutdownTime: range 1..4 → `[0x20920+7]` |
| `28` | `01017FE8` | `38` | PrinterReset: `0x1024B08` settings defaults + `0x10253C0` checksum/persist (flash `0x10FF000`) |
| `40` | `01014380` | `40+type` | PrinterInfo: `get_dev_info()`, `switch_jump` on type, `strncmp` prefix matching, `sprintf`, `memcpy`, `udivmod`; types 1..0x0F (see §1.2 of `d11pro_verified.md`) |
| `50` | `01015924` | `60` | telemetry stream start (§1.1) |
| `52` | `01013A44` | `62`/`63` | PrintingHistory: page `n`, 12-byte records at `0x2094C` (count `0x20948`) |
| `54` | `01016250` | `64` | RfidSuccessTimes: u16 BE `[0x20920+0x22]`, `[0x20920+0x24]`; live: +1 per `0x1A` RfidInfo read, stable idle |
| `58` | `0101CB04` | `68` | SoundSettings: data 1 → BT sound `[0x20A40+8]`, data 2 → power sound `[0x20A40+9]` (values 0/1); live probe 2026-12-25 returned `0x00 01` for `03 01 01 01` variants — request layout not matched live (open) |
| `59` | `0101DF44` | `69` | GetPaperInfo stub (`00 24 00 24`) |
| `5A` | `0101DF22` | `6A` | PrintTestPage stub (uninitialised stack byte) |
| `80` | `0101B590` | `81` | print session **arm** (§1.2; live: sets `[0x2080c]=1`, starts a session → feeds labels; not a query) |
| `82` | `0101B584` | — | PowerOff: `0x1020B4C` (plays `power_off_song`, loops) |
| `83` | `01012D10` | — | PrintBitmapRowIndexed: `0x1016034` error path, `0x101DE80` nibble checksum, `0x1023C9C` row_commit, `0x10142B0` check-line, `0x101FB5C`, `0x10230C4` job_state_update |
| `84` | `010132D4` | — | PrintEmptyRow: same row pipeline without payload |
| `85` | `01014764` | — | PrintBitmapRow: same pipeline + `0x101DE80` checksum |
| `86` | `010142B0` | `D3` | PrinterCheckLine: error check (0/7 OK), replies `0xD3` 3 bytes (line/page), else `0xDB` |
| `8A` | `010149C0` | — | PrintBitmapRowDoubleColor: two row buffers at `[sp+0x3C]`/`[sp+0x40]`, `[0x207EC+0xC]=0x9388` |
| `8B` | `01023254` | `8C` | print session arm, data byte 1 (§1.2; live `0x8C 03` when already armed) |
| `8D` | `01015340` | — | PrintBitmapRowGray: gray row pipeline (`0x1016034`, `0x101DE80`, `0x1023C9C`, `0x10142B0`, `0x101FB5C`, `0x10230C4`) |
| `8E` | `01017DC8` | `8F` | LabelPositioningCalibration: guards + data 1; `calibration_start`, `arm_timer`, `battery_percent_compute` |
| `91` | `01011ACC` | — | FirmwareCrc: stores CRC/size from `[+6]`/`[+8..9]` into `[0x47740+4]`, sets `[0x47740+8]=1` (OTA state) |
| `92` | `01011AA8` | — | FirmwareCommit: sets `[0x47740+9]=1` (OTA commit flag) |
| `9B` | `01011B00` | — | FirmwareChunk: checks `[0x47740]` seq vs `[frame]`; replies `0x9A`/`0x9C` state frames, buffers chunks |
| `9C` | `01011EB8` | — | FirmwareNoMoreChunks: finalises OTA (uses `0x20920` settings block, `0x205F4` OTA struct) |
| `A3` | `0101C6A0` | `B3` | PrintStatus (§3) |
| `A4` | `0101C850` | `B4` | static 220/120 parameter (§1.3) |
| `A5` | `0101C888` | `B5` | PrinterStatusData: static 16-byte status (`0x3030 0x1518 0x00C8 0 0 0 0x0302 0x0B1A 0`) |
| `A6` | `0101CA00` | `A7` | Pause: data 1 → `pause_job` (`0x102248C`), `[0x207EC+0xC]=0`, `[0x204DC+?]`; data 2 → resume path (`0x10230C4`); `send_print_error(5)` if busy |
| `AF` | `01023338` | `BF` | GetPrinterCapabilities: builds 110-byte TLV from `[0x47700]` capability struct + constants (head width `00 90`, 300 dpi, gray `05 B3`, …) |
| `C1` | `0101405C` | `C2` | Connect: static `0xC2 [03]` (protocol v3) |
| `C3` | `0101C67A` | `C4` | PrinterFree: static `0xC4 [01]` |
| `DA` | `01012AD4` | `D0` | CancelPrint: if job idle (`[0x47484+0x24]==0` or `==+0x20`) → `print_job_reset` (`0x1020E64`), event log `0x0602`, `[0x203C0]=7`, reply `0xD0 [01]`; busy → `0xD0 [00]` |
| `DC` | `010150E4` | `DD`/`DF`/`DE`/`D9` | Heartbeat (§2) |
| `E3` | `01014084` | `E4` | PageEnd: checks `[0x203BC]` (busy flag) and `[0x203C0]` state 5/6; calls `value_to_state_code` (`0x1023090`), `remaining_feed_length`, `job_state_update`; sends `0xE4 [01]` + `0xD3` page-index event |
| `F3` | `010141FC` | `F4` | PrintEnd: `print_cache_free`/`alloc` (`0x101CB9C`/`0x101CC28`), `[0x203C0]=7`, event log `0x0603`, `print_job_reset`, clears `[0x207EC+0xB]` |
| `F5` | `01013DF0` | `F6` | StartFirmwareUpgrade: guards `get_job_state()==0`, `[0x204F0+1]`, `[0x2080C]`; sets `[0x207EC+0x1B]=1`, OTA state |

### 6.3 What is still not named

The handler *entry* functions and the shared helpers above are named; what
remains unnamed is the deeper internals of a few subsystems whose code is
generic or data-driven and has no distinguishing strings:
* the sound/beep player (`0x101B7A4` takes an asset name such as `key_song`
  / `tishi_note`; `0x101B768` is polled in the wait loop, `0x101210C` is
  called inside that loop);
* the OTA chunk buffering internals behind `0x1011B00` / `0x1011EB8`
  (`0x205F4` OTA struct, flash write helpers);
* the print-row data path inside `0x1012D10`/`0x1014764`/`0x1015340`
  (row buffer layout at `0x22134`, `0x3C834` feed counters) — the entry
  points and their guards are named, the per-row pixel packing is not traced
  to the byte level;
* the `0x10233338` capabilities builder source struct `0x47700` (fields
  written by connect/boot code, not traced field-by-field);
* the BLE stack (not in the image, see `d11_23.11_vs_d11pro_4.28.md` §3).
These are generic code without further static anchors; no hardware or SDK
evidence is available to name them further.
