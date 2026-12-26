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

### 1.4 `0x8E` → `0x8F` — LabelPositioningCalibration handler `0x01017DC8`

Reply `0x8F` len 1, data[0] at `sp+6`: `01` accepted, `00` rejected.

Guards, all checked before the command byte (any failure → `0x8F [00]`):

* error word `[0x207EC+0x14]` bit 2 set (`lsls #0x1d; blt`) → reject;
* `[0x207EC+0x20]` byte ≠ 0 → reject;
* `0x10218A0()` (job state) ≠ 0 → reject;
* `0x101FDF4()` (timer active) ≠ 0 → reject;
* error word bit 0 (CoverOpen) set (`lsls #0x1f; beq continue`) → reject.

Command byte `data[0]` (`[r7+6]`):

| data[0] | action |
|---|---|
| `1` | `[0x20920+6] = 1`, `calibration_start` `0x1027440`, `arm_timer 0x10204A4(150, 1000, 0)`, reply `0x8F [01]` |
| `2` | `[0x20920+6] = 2`, same start/timer, reply `0x8F [01]` |
| `5` | `[0x20920+6] = 5`, same start/timer, reply `0x8F [01]` |
| `0` | `0x1025B8C()` (battery_percent_compute); returns 0 → reply `0x8F [01]` (no calibration start), else `0x8F [00]` |
| other | reply `0x8F [00]` (no side effect) |

`calibration_start` `0x1027440`: if `[0x200DC] == 0` → `[0x200DC]=1`,
`[0x200DC+8]=0` (u16), `[0x200DC+6]=0`. `calibration_reset` `0x1027458`:
`[0x200DC]=0`, `[0x200DC+4]=1`, `[0x200DC+2]=0`, `[0x200DC+3]=0`,
`memset(0x3CC36, 0x54)`. The 1/2/5 mode byte is stored at settings `+6`
(the byte the tag-ok path also writes the paper type into).

#### 1.4.1 Calibration state machine and where the result goes

* **Main-loop caller** `0x1018D3x` (around `0x1018D56`): when the step returns
  a non-zero result it is stored at `[0x200DC+8]` and then, depending on the
  mode byte `[0x20920+6]` and on `0x101E0F0()` (= `[0x2079E+3]`, the
  "known roll" flag set by the tag-ok path `0x101F158`: `1` when the tag
  serial matches the table at `0x1033E54`, which ends with `"END"`):

  | mode `[0x20920+6]` | `0x101E0F0() == 1` | else |
  |---|---|---|
  | `1` | `[0x20920+0x26] = result` | `[0x20920+0x18] = result` |
  | `5` | `[0x20920+0x0A] = result` | `[0x20920+0x1C] = result` |
  | `2` | (no store on this path) | — |

  After a non-zero result the caller runs `calibration_reset` (`0x1027458`).

* **Accessor** `0x101DC10` (get calibrated value): mode 1 → `+0x26` when
  `0x101E0F0()==1` else `+0x18`; mode 2 → `+0x1A`; mode 5 → `+0x0A` when
  `0x101E0F0()==1` else `+0x1C`; otherwise `0`.

* **Step** `0x101D8D8` (called from the main loop):
  * first call (`[0x200DC+3] == 0`): `memset(0x3CC36, 0x54)`, `[0x200DC+2]=0`,
    `[0x200DC+3]=1`, `[0x200DC+4]=1`;
  * exits when error-word bit 1 is set (`lsls #0x1e; bmi`) or `[0x200DC+3]==0`;
  * samples the optical ADC channels (`0x3CB12+0xA` and, when
    `0x101E0F0()==1`, the mean of `+0xA` and `+0x6`) into the u16 table
    `0x3CC36[ [0x200DC+2] ]` (index byte at `[0x200DC+2]`);
  * the `[0x200DC+4] == 1` branch uses sample windows of 10 (`% 10`) and
    `0x28` (40) entries, comparing adjacent values with the absolute
    difference helper `0x101DC4C` (thresholds `0xC8` = 200, `0x3C` = 60,
    `0x64` = 100) and the average helper `0x101D882` (bubble-sorts the n u16
    samples and returns the middle value);
  * the result (`u16`) is returned in `r0` and stored at `[0x200DC+8]`; the
    `0x4E2` (1250) threshold appears on the `0x101E0F0()==1` path.

This is the label-gap/label-position measurement that feeds the settings
fields above; the exact meaning of the per-mode fields (`+0x18/+0x26/+0x1A/
+0x0A/+0x1C`) and how the host uses them is not decoded further here (the
host-side head offset is a separate column-ruler calibration).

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
| `0x0101D8D8` | `calibration_step()` | optical ADC sampling into `0x3CC36`, returns u16 result; §1.4.1 |
| `0x0101DC10` | `get_calibrated_value()` | per-mode settings field (`+0x18/+0x26`, `+0x1A`, `+0x0A/+0x1C`); §1.4.1 |
| `0x0101E0F0` | `known_roll_flag()` | `[0x2079E+3]` (tag serial matches the table `0x1033E54`); §1.4.1 |
| `0x0101D882` / `0x0101DC4C` | `median_of_samples()` / `abs_diff()` | sort + middle value; `|a-b|` u16 |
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
| `27` | `01017FA8` | `37` | SetAutoShutdownTime: data[0] 1..4 → `[0x20920+7]`, reply `0x37 [01]`; out-of-range → `0x37 [00]` (readback PrinterInfo `0x07` → `0x47` [value]) |
| `28` | `01017FE8` | `38` | PrinterReset: `0x1024B08` settings defaults + `0x10253C0` checksum/persist (flash `0x10FF000`); reply `0x38 [01]`, no reboot |
| `40` | `01014380` | `40+type` | PrinterInfo: `get_dev_info()`, `switch_jump` on type, `strncmp` prefix matching, `sprintf`, `memcpy`, `udivmod`; types 1..0x0F (see §1.2 of `d11pro_verified.md`) |
| `50` | `01015924` | `60` | telemetry stream start (§1.1) |
| `52` | `01013A44` | `62`/`63` | PrintingHistory: page `n`, 12-byte records at `0x2094C` (count `0x20948`) |
| `54` | `01016250` | `64` | RfidSuccessTimes: u16 BE `[0x20920+0x22]`, `[0x20920+0x24]`; live: +1 per `0x1A` RfidInfo read, stable idle |
| `58` | `0101CB04` | `68` | SoundSettings: request `[mode, target, value]` (data at frame `+6`): `mode 1` set, `mode 2` get; `target 1` BT sound `[0x20A40+8]`, `target 2` power sound `[0x20A40+9]`; value 0/1. Reply `0x68 [mode, target, 1]` (set) / `[2, target, value]` (get); any other mode/target/value → `0x00 01`. See §7.1. (Earlier live note `03 01 01 01` → `0x68 …` was a mis-record; `03 …` takes the fail path, consistent with the 2026-12-25 probe `0x00 01`.) |
| `59` | `0101DF44` | `69` | GetPaperInfo stub (`00 24 00 24`) |
| `5A` | `0101DF22` | `6A` | PrintTestPage stub (uninitialised stack byte) |
| `80` | `0101B590` | `81` | print session **arm** (§1.2; live: sets `[0x2080c]=1`, starts a session → feeds labels; not a query) |
| `82` | `0101B584` | — | PowerOff: `0x1020B4C` (plays `power_off_song`, loops) |
| `83` | `01012D10` | — | PrintBitmapRowIndexed: `(frame, out_status)`; row idx u16 BE at data[0..1], repeat data[5], payload = list of u16 BE dot positions from data[6] (count `(len-6)/2`); sets bit `7-(pos&7)` in an 18-byte temp row, then shifts by `(144-cols)/2` dots into the `0x22134` entry (`0x14` stride). Guards/commit: `0x1016034` error, `0x101DE80` nibble checksum, `0x1023C9C` row_commit, `0x10142B0` check-line, `0x101FB5C`, `0x10230C4` job_state_update; 16-byte reorder table at `0x3C6F4` (`0x22134+0x1A5C0`). See §7.3 |
| `84` | `010132D4` | — | PrintEmptyRow: same row pipeline without payload |
| `85` | `01014764` | — | PrintBitmapRow: row idx u16 BE data[0..1], counts data[2..4], repeat data[5], raw 1-bit bitmap bytes from data[6]; packed bit-wise into the `0x22134` entry (`0x14` stride = 18-byte row + u16 repeat at `+0x12`) at bit offset `(144-cols)/2`; `0x101DE80` checksum × repeat; `[0x3C834+0x30]` row index, wraps at `0x1518`. See §7.3 |
| `86` | `010142B0` | `D3` | PrinterCheckLine: error check (0/7 OK), replies `0xD3` 3 bytes (line/page), else `0xDB` |
| `8A` | `010149C0` | — | PrintBitmapRowDoubleColor: two row buffers at `[sp+0x3C]`/`[sp+0x40]`, `[0x207EC+0xC]=0x9388` |
| `8B` | `01023254` | `8C` | print session arm, data byte 1 (§1.2; live `0x8C 03` when already armed) |
| `8D` | `01015340` | — | PrintBitmapRowGray: data[0] = row type (`0x84` blank, `0x85` gray, `0x86` other), row idx u16 BE data[1..2], repeat data[3], 4-bit pixel bytes from data[4]; 72-byte nibble row at `[0x3C834+0x28]` + idx*`0x4A` (72 + 2 repeat), nibble-shifted by `(144-cols)/2` dots; `0x1016034`, `0x101DE80`, `0x1023C9C`, `0x10142B0`, `0x101FB5C`, `0x10230C4`. See §7.3 |
| `8E` | `01017DC8` | `8F` | LabelPositioningCalibration: guards + data 1/2/5 → `[0x20920+6]` + `calibration_start` + `arm_timer`, data 0 → `battery_percent_compute`; reply `0x8F [01]`/`[00]` — see §1.4 |
| `91` | `01011ACC` | — | FirmwareCrc: CRC32 frame; stores u32 BE data[0..3] into `[0x47740+4]`, sets `[0x47740+8]=1` (OTA state) |
| `92` | `01011AA8` | — | FirmwareCommit: sets `[0x47740+9]=1` (OTA commit flag) |
| `9B` | `01011B00` | `9A` | FirmwareChunk: CRC32 frame; index `[frame+0]` must equal `[0x47740]` (else reply `0x9A` with expected index). Chunk 0 carries the 0x1C-byte file header (data[0]=0x18 CRC length, data[4..7]=payload size, data[8..0xB]=payload CRC32, data[0x10..0x13]=(0), data[0x14..0x15]=version, data[0x16..0x17]=model, data[0x18..0x1B]=header CRC32): validated via CRC32 `0x101C5D0` and 4-entry model table `0x102A190` (`D11_H-`/`Fust_H-`/`D11S_H-`/`D11_Pro-`, u16 @+0xA = 0x210..0x213); failure → `[0x47740+8]=3`. Payload bytes appended to 0x100-byte staging buffer `0x20527` (count `[0x20628]`), flushed in 0x100 blocks to flash via `0x1020A34` (dest `[0x20510]+[0x20514]`). See §7.5 |
| `9C` | `01011EB8` | `9D` | FirmwareNoMoreChunks: flushes remaining staging bytes to primary `[0x20510]` and mirror `[0x2051C]` (`0x1020A34`/`0x1020A70`), persists state in `0x20920` (`0x10253C0`), verifies both flash images with CRC32 (`0x10209A8`) against `[0x204FC]`/`[0x20504]`; OK → `[0x47740+8]=2`, event `0x608`, `0x102532C`, reply `0x9D [1]`; fail → state 3, event `0x60A`, reply `0x9D [0]` (CRC32 frame via `0x101A3B4`). See §7.5 |
| `A3` | `0101C6A0` | `B3` | PrintStatus (§3) |
| `A4` | `0101C850` | `B4` | static 220/120 parameter (§1.3) |
| `A5` | `0101C888` | `B5` | PrinterStatusData: static 16-byte status (`0x3030 0x1518 0x00C8 0 0 0 0x0302 0x0B1A 0`) |
| `A6` | `0101CA00` | `B6` | Pause / resume: data[0] 1 → event `0x0604`, `[0x207EC+0xC]=0`, `pause_job` (`0x102248C`), `[0x204DC+3]=1`; data[0] 2 → event `0x0605`, `[0x207EC+0xC]=0x9388`, resume/`job_state_update` (`0x10230C4`); any other value → no action. Always replies `0xB6 [01]`; when busy (`[0x203BC] != 0`) sends `0xDB [05]` (`send_print_error(5)`) instead. (Earlier "A7" reply guess corrected from the handler.) |
| `AF` | `01023338` | `BF` | GetPrinterCapabilities: builds 110-byte TLV from `[0x47700]` capability struct + constants; the struct is a 0x30-byte values-only blob filled once at boot by `0x10234F8` (from init `0x10158BC`), no runtime writers. See §7.2 |
| `C1` | `0101405C` | `C2` | Connect: static `0xC2 [03]` (protocol v3) |
| `C3` | `0101C67A` | `C4` | PrinterFree: static `0xC4 [01]` |
| `DA` | `01012AD4` | `D0` | CancelPrint: if job idle (`[0x47484+0x24]==0` or `==+0x20`) → `print_job_reset` (`0x1020E64`), event log `0x0602`, `[0x203C0]=7`, reply `0xD0 [01]`; busy → `0xD0 [00]` |
| `DC` | `010150E4` | `DD`/`DF`/`DE`/`D9` | Heartbeat (§2) |
| `E3` | `01014084` | `E4` | PageEnd: checks `[0x203BC]` (busy flag) and `[0x203C0]` state 5/6; calls `value_to_state_code` (`0x1023090`), `remaining_feed_length`, `job_state_update`; sends `0xE4 [01]` + `0xD3` page-index event |
| `F3` | `010141FC` | `F4` | PrintEnd: `print_cache_free`/`alloc` (`0x101CB9C`/`0x101CC28`), `[0x203C0]=7`, event log `0x0603`, `print_job_reset`, clears `[0x207EC+0xB]` |
| `F5` | `01013DF0` | `F6` | StartFirmwareUpgrade: guards `get_job_state()==0`, `[0x204F0+1]`, `[0x2080C]`; sets `[0x207EC+0x1B]=1`, OTA state |

### 6.3 What is still not named

Everything that has a static anchor in the D11 Pro 4.28 image is now named
(§7: `0x58` layout, `0x47700` capability blob, row pixel packing for
`0x83`/`0x85`/`0x8D`, sound player, OTA chunk buffering and flash helpers).

What remains is **not in the image** or needs hardware/SDK material:

* **BLE stack** — not in the image (only `yc_bt_mult.c` glue at
  `0x1013F80`-`0x1014100`; the GATT record stream is decompressed RAM-init at
  `0x20150`-`0x20187`, see `d11_23.11_vs_d11pro_4.28.md` §3). Needs the
  Yichip YC3122 BLE SDK format or a live RAM trace on the BLE controller.
* **Other printer families** — need their own firmware images (only D11 23.11
  and D11 Pro 4.28 are on hand).
* **Hardware-only validations** — gray `0x8D` printout, `0x8E` calibration,
  `0x15` PrintQuantity, R5 tag swaps, head offset, USB-CDC `#20001` console,
  BLE bond behaviour across power cycles (`ROADMAP.md` "Later (needs
  hardware)").

No further offline work is queued; the remaining items are blocked on the
owner (hardware / images / SDK).

---

## 7. Deep-dive: formerly unnamed internals (2026-12-25, static)

All addresses are D11 Pro 4.28 payload VAs (base `0x01010000`).

### 7.1 `0x58` SoundSettings request layout (`0x0101CB04`)

Request frame struct (same as `0x40`): cmd `+3`, len u16 `+4..5`, data `+6`.
The handler reads `data[0]` (`[r0+6]`), `data[1]` (`[r0+7]`) and `data[2]`
(`[r0+8]`): a 3-byte payload `[mode, target, value]`.

| mode | target | value | effect | reply data |
|---|---|---|---|---|
| `01` set | `01` BT sound | 0/1 | `[0x20A40+8] = value` | `68 01 01 01` |
| `01` set | `02` power sound | 0/1 | `[0x20A40+9] = value` | `68 01 02 01` |
| `02` get | `01` | — | — | `68 02 01 <[0x20A40+8]>` |
| `02` get | `02` | — | — | `68 02 02 <[0x20A40+9]>` |

Anything else (unknown mode, unknown target, set value > 1) replies `0x00 01`
(cmd 0, len 1, data `[01]`) — the exact frame the 2026-12-25 live probe saw
for `03 01 01 01`. `03` is not a valid mode, so the earlier
`0x58 03 01 01 01` → `0x68 …` record in `d11pro_verified.md` §1.7 was a
mis-transcription: the valid forms are `0x58 01 01 01` (set BT sound on) and
`0x58 02 01 00` (get). The stored bytes `[0x20A40+8]` / `[0x20A40+9]` are the
same flags the sound player checks (§7.4).

### 7.2 `0x47700` capability struct (`0xAF` source)

* Filled once at boot by `0x010234F8`, called from init `0x010158BC`
  (sequence `0x102766C`, `0x1023AB4`, `0x1023D2C`, `0x101D39C`, `0x101C8E0`,
  `0x10234F8`). The literal `0x47700` appears only in `0x10234F8` and in the
  `0xAF` builder `0x1023338` (read-only) — there are no runtime writers.
* It is a 0x30-byte **values-only** blob in TLV order: the builder supplies
  each `id, len` constant and copies the value from the struct. The boot
  defaults equal the live `0xAF` output byte-for-byte:

| struct off | size | default | TLV id | TLV bytes |
|---|---|---|---|---|
| `+0x00` | 4 | `00 00 00 17` | `09` | `09 04 00 00 00 17` |
| `+0x04` | 1 | `00` | `01` | `01 01 00` |
| `+0x05` | 1 | `01` | `02` | `02 01 01` |
| `+0x06` | 1 | `00` | `03` | `03 01 00` |
| `+0x07` | 2 | `01 2c` | `04` | `04 02 01 2c` |
| `+0x09` | 1 | `01` | `05` | `05 01 01` |
| `+0x0a` | 2 | `04 00` | `06` | `06 02 04 00` |
| `+0x0c` | 2 | `05 01` | `07` | `07 02 05 01` |
| `+0x0e` | 2 | `05 01` | `08` | `08 02 05 01` |
| `+0x10` | 2 | `00 90` | `0a` | `0a 02 00 90` |
| `+0x12` | 2 | `09 60` | `0b` | `0b 02 09 60` |
| `+0x14` | 1 | `01` | `0c` | `0c 01 01` |
| `+0x15` | 1 | `02` | `0d` | `0d 01 02` |
| `+0x16` | 1 | `01` | `0e` | `0e 01 01` |
| `+0x17` | 1 | `03` | `0f` | `0f 01 03` |
| `+0x18` | 1 | `01` | `10` | `10 01 01` |
| `+0x19` | 2 | `04 01` | `11` | `11 02 04 01` |
| `+0x1b` | 1 | `00` | `12` | `12 01 00` |
| `+0x1c` | 2 | `00 00` | `13` | `13 02 00 00` |
| `+0x1e` | 1 | `03` | `14` | `14 01 03` |
| `+0x1f` | 1 | `00` | `15` | `15 01 00` |
| `+0x20` | 1 | `00` | `16` | `16 01 00` |
| `+0x21` | 1 | `01` | `17` | `17 01 01` |
| `+0x22` | 5 | `01 07 00 00 00` | `18` | `18 05 01 07 00 00 00` |
| `+0x27` | 1 | `01` | `19` | `19 01 01` |
| `+0x28` | 1 | `0f` | `1a` | `1a 01 0f` |
| `+0x29` | 1 | `02` | `1b` | `1b 01 02` |
| `+0x2a` | 1 | `00` | `1c` | `1c 01 00` |
| `+0x2b` | 1 | `00` | `1d` | `1d 01 00` |
| `+0x2c` | 2 | `00 00` | `1e` | `1e 02 00 00` |
| `+0x2e` | 2 | `05 b3` | `20` | `20 02 05 b3` |

* `0x47730` (PrinterLog, `0x05` handler) and `0x47740` (OTA control, §7.5)
  are separate structs right after it.

### 7.3 Row pixel packing (`0x83` / `0x85` / `0x8D`)

Shared 1-bit row buffer: `0x22134`, entries of `0x14` bytes (`0x12` = 18-byte
144-dot row + u16 repeat at `+0x12`), row index in `[0x3C834+0x30]` (wraps at
`0x1518` = 5400). Head width from `[0x207C8+0xE]` (dots, 144); horizontal shift
`s = (144 - cols) / 2` dots (computed at `0x10147F4`: `((0x90 - cols) << 15) >> 16`).

* **`0x85` PrintBitmapRow** (`0x1014764`): data[0..1] = row index u16 BE
  (`rev16`), data[2..4] = per-segment counts (not read by this handler),
  data[5] = repeat (stored at `[entry+0x12]`; `[0x207C8+0x18] += repeat`),
  data[6..] = raw 1-bit pixel bytes, `n = len - 6`. Each pixel byte `px` is
  OR-ed into the entry at bit offset `s`:
  `entry[(s>>3)+i] |= px >> (s&7)` and
  `entry[(s>>3)+i+1] |= px << (8 - (s&7))` (bounds-checked against `0x12`,
  `0x1014818`-`0x101486A`); when `s&7 == 0` the memcpy fast path at
  `0x10148DC` is used. If `[0x204DC+4] != 0`, the nibble checksum
  (`0x101DE80(entry, 0x12)`) × repeat is accumulated into `[0x204DC+0xC]`.
  Next expected row `[0x204DA] = idx + repeat`; then `row_commit`
  (`0x1023C9C`).
* **`0x83` PrintBitmapRowIndexed** (`0x1012D10`, args `(frame, out_status)`):
  same row buffer, but the payload after the 6-byte header is a list of
  **u16 BE dot positions** (`r5 += 2`, loop `0x1012DDA`); each position sets
  bit `7 - (pos & 7)` in an 18-byte stack temp row, which is then shifted
  left by `s` dots into the `0x22134` entry (`0x1012E16`-`0x1012E6A`).
  Payload length = `(frame+4) - 6`. Also uses a 16-byte reorder table at
  `0x3C6F4` (`0x22134 + 0x1A5C0`; `+0x26` = order index, `+0x28` = u16 row
  number) to commit out-of-order rows in sequence.
* **`0x8D` PrintBitmapRowGray** (`0x1015340`): data[0] = row type
  (`0x84` blank, `0x85` gray, `0x86` other), data[1..2] = row index u16 BE
  (`rev16`), data[3] = repeat, data[4..] = 4-bit pixel bytes. Gray row buffer
  `[0x3C834+0x28]`, stride `0x4A` (72-byte 144-dot 4-bit row + 2-byte
  repeat), index `[0x3C834+0x30]`. Pixel byte `px` at byte `i` is OR-ed as a
  nibble stream: `buf[i] |= px >> 4`, `buf[i+1] |= px << 4`, at nibble offset
  `s = (144 - cols)/2` dots (`s>>1` bytes + the odd/even nibble path at
  `0x101547C`); blank row (`0x84`) fills the 0x48-byte row with `(n<<4)|n`
  via `0x1010174`, `n = data[4]`; repeat is stored at `[entry+0x48]`.

### 7.4 Sound player (`0x101B7A4` / `0x101B768` / `0x101210C`)

* `0x101B7A4(asset_name)`: request-play wrapper. State at `0x20020`:
  `[+0]` = active, `[+2]` = busy. If busy → return (dropped). Asset filter:
  `bt_concected_song` (`0x102A26E`) / `bt_no_concected_song` (`0x102A2BE`)
  require `[0x20A40+8] != 0`; `power_on_song` (`0x102A1CE`) / `power_off_song`
  require `[0x20A40+9] != 0` (same bytes as `0x58`). Then sets
  `[0x20020]=1`, `[+2]=1` and the request slot at `0x20038`: `[+0]=5` (type),
  `[+1]=0`, `[+4]=asset_name` pointer.
* `0x101B768()`: returns `[0x20020+2]` (busy) — polled in wait loops.
* `0x101210C()`: writes `0x5937` to `0x000F0008` — the YC3122 WDT kick
  register (`yc_wdt.c`: `0x000F0000` control, bit 5 enable / bits 4:0 reload
  in `0x101A6F4` / `0x101A758`); called inside long loops (e.g. the flash CRC
  read `0x10209A8`) to avoid a watchdog reset.
* `0x101B778`: `0x10187E8(0x000F0C00, 8, 0)` (peripheral/timer stop) then
  `0x101B708`, which calls `0x1013514(3, 4, 0x80)` and `0x10137E0(3, 4)`
  (pin/GPIO helper — the beeper output line).

### 7.5 OTA chunk buffering (`0x9B` / `0x9C`, flash helpers)

State blocks:
* `0x47740` OTA control: `+0` expected chunk index u16, `+4` u32 CRC32 from
  `0x91`, `+8` state (1 = CRC received, 2 = verified, 3 = error), `+9` commit
  flag (`0x92`).
* `0x204F4` OTA context (0x30 bytes): `+0` header length / payload offset
  (`0x18` → +4 = `0x1C`), `+4` payload size (u32), `+8` payload CRC32 (u32),
  `+0x10` mirror CRC32 (u32), `+0x14` version u16, `+0x16` model u16,
  `+0x18` header CRC32 u32, `+0x1C` flash dest base, `+0x20` bytes written,
  `+0x28` mirror dest base, `+0x2C` mirror bytes written.
* `0x20514` flags: `+4` size non-zero, `+5` all bytes received, `+0x10`
  state, `+0x11` mirror done, `+0x12` started.
* `0x20527` staging buffer, 0x100 bytes; fill count at `[0x20628]`
  (`0x205F4+0x34`).

`0x9B` (`0x1011B00`, CRC32 frame):
1. `index = [frame+0]` u16 vs `[0x47740]`; mismatch → reply `0x9A` with the
   expected index (retransmit request).
2. index 0 → parse the 0x1C-byte image header from data[0..0x1B] into
   `0x204F4` (file format: `[0]=0x18` CRC length, `[4..7]` payload size,
   `[8..0xB]` payload CRC32, `[0x14..0x15]` version `0x01AC`, `[0x16..0x17]`
   model `0x0210`, `[0x18..0x1B]` header CRC32). Checks: CRC32 of the
   normalized 0x18-byte struct (`0x101C5D0`) vs the header CRC; model u16
   against the 4-entry table `0x102A190` (`D11_H-` 0x210, `Fust_H-` 0x211,
   `D11S_H-` 0x212, `D11_Pro-` 0x213); any failure → `[0x47740+9]=1`,
   `[0x47740+8]=3`.
3. Payload bytes (`len - 0x1C` for chunk 0, `len` otherwise) are appended to
   the `0x20527` staging buffer; whenever it reaches 0x100 bytes it is
   written to flash at `[0x20510] + [0x20514]` by `0x1020A34` (0x100-byte
   blocks), then `[0x20514] += 0x100`, `[0x20628] = 0`.
4. After accepting a chunk: reply `0x9A` with `index + 1` and set
   `[0x47740] = index + 1`.

`0x9C` (`0x1011EB8`):
1. Flush the remaining `[0x20628]` bytes to the primary region (`[0x20510]`)
   and, once, to the mirror (`[0x2051C]`, flag `[0x20525]`).
2. Persist state into the settings block `0x20920` via `0x10253C0`
   (checksum/persist, flash `0x10FF000`).
3. Verify both flash regions: CRC32 over flash (`0x10209A8` = 0x100-byte
   reads + `0x101C5F8` running CRC, WDT-kicked) equals `[0x204FC]` (primary)
   and `[0x20504]` (mirror).
   * OK → `[0x47740+8]=2`, event log `0x0608`, `0x102532C`, reply `0x9D [1]`.
   * fail → `[0x47740+8]=3`, event log `0x060A`, reply `0x9D [0]`.
   The reply is a CRC32 frame built by `0x101A3B4`
   (`FF 55 55 cmd idx:u16 len data crc32:u32 AA AA`).

Flash helpers: `0x1020A34(dest, src, len)` = range check (`0x1060000` ..
`0x07EC010B`, state at `[0x20010]`) then `cpsid i` + `0x101D2B8` (SPI flash
program); `0x1020A70` = erase/write path used by the final flush.
