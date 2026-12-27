# R5 — RFID / consumable lock on the D11 Pro (firmware vs app)

Status: **static analysis complete + baseline print done (2026-12-25 21:24);
USB-CDC debug console verified live on COM5 and `#20001` bypass flag set
(2026-12-26, §2.7); firmware-patch flash attempted live 2026-12-27 — printer
ACKs `0x9D`/`0x9E` but keeps booting 4.28, so the patch is not active
(`d11pro_rfid_patch_image.md` §8); `niimbot unlock --port COM4 --console-port
COM5` and the per-job `--console-port` path verified live; live no-tag /
reused-tag tests still pending owner (physical paper swap).**

Question (owner, 2026-12-25): does the D11 Pro firmware itself refuse to print
without an original RFID-tagged roll (or with an exhausted counter), or is the
block only in the official app? If firmware blocks, is the check presence,
UID/barcode/capacity, or cryptographic authentication? What workarounds exist?

Device: D11 Pro, model `0x0213` (531), firmware **4.28**, classic SPP COM4.
Firmware image analysed: `local/firmware/D11_Pro_4.28.bin` (payload base
`0x01010000`, file header `0x1c`), same image that was flashed on 2026-12-17.

## 0. Answer in one paragraph

**The firmware blocks, not the app.** The D11 Pro 4.28 image has an RFID state
machine that selects the roll tag (NTAG213), sends `PWD_AUTH(0x12345678)`
(expects PACK `0x5555`), TEA-decrypts the 120-byte payload with a 16-byte key
held in RAM (`0x207a8`), checks two CRC32 values, and when the tag is
missing/unreadable (or the tag's used count exceeds its limit) it sets error
bit 19 of the printer error word (`0x207ec + 0x14`). `PrintStart`, `SetPageSize`
and `PrintQuantity` all call the error-code lookup `0x101e03c` first; on a
non-zero code they reply `0xDB In_PrintError <code>` (bit 19 → code **`0x14`
WriteRfidFail**) instead of the normal ACK and do not start a job. So the lock
is **tag presence + PWD_AUTH + TEA/CRC32 tag authenticity + counter limit**,
enforced in firmware; the payload-UUID vs chip-UID comparison is only a
fast-path, not a gate. The only firmware-side bypass found is a debug flag
(`[0x207ec+0xb] = 1`, set by the USB-CDC debug console command
`#20001 V04.01,D11_Pro-IB27010469*`, cleared at PrintEnd) that makes
`0x101e03c` return 0; it is not reachable over Bluetooth. The console itself
was verified live on COM5 (2026-12-26): the flag was set and read back via
`#10001`/`#20001:1` (§2.7).

## 1. Live baseline with the original T14x40 roll (tag present) **[live]**

Script: `local/r5_test.py orig` (log `local/hw_20261225/r5_orig.txt`), 144×80
"R5" test image, D110M_V4 sequence, 2026-12-25 21:24:44.

| Step | Request | Response |
|---|---|---|
| model / fw | `0x40 08` / `0x40 09` | `0x48 02 13` (531) / `0x49 04 1c` (4.28) |
| RfidInfo | `0x1A 01` | `0x1B` 39 B: UUID `88 1d 25 9b a3 1e 10 80`, barcode `08152233`, serial `PC0IB17312001558`, limit `00 ba` (186), used `00 38` (56), type `01` |
| RfidSuccessTimes | `0x54 01` | `0x64 00 30 00 30` (48) |
| PrintStatus | `0xA3 01` | `0xB3 00 01 64 64 15 16 00 00` |
| density / label type | `0x21 03` / `0x23 01` | `0x31 01` / `0x33 01` |
| **PrintStart** 9 B | `0x01 00 01 00 00 00 00 00 00 00` | **`0x02 01`** (accepted) |
| one-way PrintStatus | `0xA3 01` | (`0xB3 00 00 64 64 15 17 00 00`) |
| **SetPageSize** 13 B | `0x13 00 50 00 90 00 01 00 00 00 00 00 00 00` | **`0x14 01 00`** |
| 80 × `0x85` rows | — | (no error frames) |
| PageEnd | `0xE3 01` | `0xD3 00 4f 01`, `0xE4 01` |
| PrintStatus polls | `0xA3 01` | idle `00 00 64 64 14 c7 00 01` → `00 00 53 00 15 0a 00 01` → `00 00 64 00 15 16 00 01` → `00 00 64 1b 15 16 00 01` → **`00 01 64 64 15 16 00 01`** complete |
| PrintEnd / free | `0xF3 01` / `0xC3 01` | `0xF4 01` / `0xDD …` + `0xC4 01` |
| RfidInfo after | `0x1A 01` | used **`00 39` (57)**, `0x54` = `00 31 00 31` (49) |

One label printed, counter +1 (56 → 57). This is the control run.

## 2. Firmware analysis (firmware 4.28) **[static]**

### 2.1 Error word and error-code lookup

* Error bitmask word: RAM `0x207ec + 0x14` (`0x20800`). `0x101e054` returns
  **lowest set bit index + 1** (bit0→1, bit1→2, … bit19→`0x14`), 0 when clear.
  Names used in this repo (`analysis/lab/niimbot_lab.py` `PRINT_ERRORS`):
  1 CoverOpen, 2 LackPaper, 3 LowBattery, 4 BatteryException, 5 UserCancel,
  6 DataError, 7 Overheat, 8 PaperOutException, 9 PrinterBusy, 0x0a NoPrinterHead,
  0x0b TemperatureLow, 0x0c PrinterHeadLoose, 0x0d NoRibbon, 0x0e WrongRibbon,
  0x0f UsedRibbon, 0x10 WrongPaper, 0x11 SetPaperFail, 0x12 SetPrintModeFail,
  0x13 SetPrintDensityFail, **0x14 WriteRfidFail (bit 19 = `0x00080000`)**.
* `0x101e03c`: calls `0x101e054`; if `[0x207ec+0xb] == 1` it returns 0 (bypass
  of the whole error check). Otherwise returns the error code.
* Callers of `0x101e03c` that abort on non-zero and reply `0xDB`:
  * `PrintStart` `0x10183b4` at `0x1018402`; non-zero → `0xDB` len 1 data
    `[code]` built at `0x1018442` (no `0x02` reply is sent). Code 2 also logs
    the paper values at `0x1018418`–`0x101843e`.
  * `SetPageSize` `0x1018144` at `0x101814e` (reply built at `0x101815e`/`0x10181aa`).
  * `PrintQuantity` `0x10180e0` at `0x10180ec`.
* `PrintEnd` `0x10141fc` clears `[0x207ec+0xb]` if it was 1 (`0x1014274`–`0x101427a`).

### 2.2 RFID cache (`0x491c8`, roll tag; `+0x84` ribbon tag unused on D11 Pro)

The cache mirrors the decrypted tag region (`cache + 0xc` = decrypted offset 0):
tag-present `+0x08`, used count u16 `+0x0e`, limit u16 `+0x4e`, paper type
`+0x50`, UUID[8] `+0x14`, length-prefixed serial `+0x1c`, length-prefixed
barcode `+0x34`, CRC32 #2 `+0x80`. `RfidInfo 0x1A` (`0x101525c`) reads this
cache (returns data `00` when `+0x08 == 0`).

### 2.3 Tag read + authentication (`0x1024c3c`, `r0 = 0` roll / `1` ribbon)

0. **ISO14443A select + PWD_AUTH** (`0x1015d18` → `0x1015d78`):
   * `0x1015c74` / `0x1015e52` do the anticollision + SELECT (`0x93/0x95/0x97` +
     `0x20`/`0x70`) and store the UID blob in `cache[0..len)`: for the 7-byte
     NTAG213 UID this is `cache[0..7] = 88 UID0 UID1 UID2 UID3 UID4 UID5 UID6`
     (8 bytes, `out_len = 8`).
   * After the select loop `0x1015d18` calls `0x1015d78`, which sends
     **`PWD_AUTH` = `1B 12 34 56 78`** (built from immediates at
     `0x1015d9e`–`0x1015db2`, not a flash literal) and requires response
     length 2 with PACK bytes **`55 55`** (`0x1015dde`–`0x1015df0`). Any other
     answer → `0xF4` → read/verify fails. So the NTAG213 tags are provisioned
     with **password `0x12345678`, PACK `0x5555`** (matches the wiki's
     `PACK = 55 55 00 00` default at page 44).
1. Reads the 16-byte header (`0x1015d18`) into the cache.
2. Reads tag blocks 7/11/15/19/23/27/31 and block 5 (`0x1015df8`, `READ 0x30`)
   and **TEA-ECB decrypts** 8-byte chunks into the cache with `0x1018c40`
   (32 rounds, delta `0x9E3779B9`, initial sum `0xC6EF3720`) using the
   **16-byte key at RAM `0x207a8`** (`0x1018ca0` is the matching TEA encrypt).
3. Verifies two **CRC32** values with `0x101c5d0` (standard reflected CRC32,
   poly `0xEDB88320`, table at `0x1033a54`):
   * `crc32(cache + 0xc, 4) == *(u32 *)(cache + 0x10)`
   * `crc32(cache + 0x14, 0x6c) == *(u32 *)(cache + 0x80)`
   Mismatch → log (`0x310f`/`0x3010`) and return `0xf7` (fail).

So the full auth chain is: ISO14443A select → `PWD_AUTH(0x12345678)` must
return PACK `0x5555` → TEA-ECB payload → two CRC32s. `0x1024c3c` itself does
**not** compare the UID with the payload UUID (see §2.4).

This is exactly the wiki's "Label RFID tags" schema (NTAG213, pages 5–34
TEA-ECB encrypted; CRC32 of `0x00..0x03` at `0x04`; CRC32 of `0x08..0x73` at
`0x74`; `0x6c = 0x74 - 0x08`). **So the tag is authenticated with a symmetric
key (TEA) + CRC32, not just UID/barcode.**

**TEA key found [static]:** the 16 bytes at RAM `0x207a8` come from the
unpacked RAM init record 1 (`{src=0x01033F8C, dst=0x00020004, len=0x7C4}`
unpacked with `analysis/tools/fw_dispatch.py:unpack`; the key is at RAM
`0x207a8` = image offset `0x7a4`):

```
a1 cc 00 00  b7 72 00 00  58 67 00 00  c9 65 00 00
```

TEA key words (little-endian, as loaded by `0x1018c40`/`0x1018ca0`):
`k0 = 0x0000CCA1`, `k1 = 0x000072B7`, `k2 = 0x00006758`, `k3 = 0x000065C9`.
No other code writes `0x207a8` (the literal is referenced only by the two TEA
routines), and the second init record (`{src=0x0103420C, dst=0x207C8,
len=0x28B08, fn=0x101AA62}`) is a **BSS zero-fill** (`0x101AA62` is a
`memset(dst, 0, len)` loop), so the key is the boot-time constant above.

### 2.3.1 UID vs payload UUID (resolved) **[static]**

The payload starts at `cache + 0xc`; payload offset `0x08` is `cache + 0x14`.
For the NTAG213 (7-byte UID) the firmware's select (`0x1015d18`) leaves
`cache[0..7] = 88 UID0 UID1 UID2 UID3 UID4 UID5 UID6` (`out_len = 8`), which is
exactly the 8-byte "UUID" returned by `RfidInfo` (`88 1d 25 9b a3 1e 10 80`
for UID `1d 25 9b a3 1e 10 80`) and stored at payload `0x08..0x0f`.

Two functions compare them with `memcmp` (`0x1010204`):

* `0x1024ef4` (read-verify-writeback) at `0x1024f3a`:
  `memcmp(cache, cache + 0x14, len)` where `len = [sp]` (8 from `0x1015d18`).
* `0x101f288` (bit6 handler) at `0x101f2c2`: same `memcmp(cache, cache + 0x14, len)`.

Behaviour on **match** vs **mismatch**:

* match → skip the TEA/CRC re-check and go straight to accounting
  (`0x1027518`) / writeback.
* mismatch → clear pending `[0x2079e+4] = 0`, call `0x1024c3c` (TEA + CRC32,
  which does **not** look at the UID), and if that returns 0 the tag is still
  accepted (`0x101f158` clears bit 19, `0x102758c` updates history) and the
  flow continues to accounting + writeback. Only when `0x1024c3c` also fails
  does the retry loop end with tag-present = 0.
* `0x101f1d8` (the path that sets bit 19) calls `0x1024c3c` directly and never
  runs the `memcmp`.

**Conclusion:** the UID/payload-UUID match is a consistency fast-path, not an
authentication gate. The authoritative checks are `PWD_AUTH(0x12345678)` →
PACK `0x5555`, TEA-ECB with the key in §2.3, and the two CRC32s. A cloned
NTAG213 with a **different UID** but the same decrypted payload (payload
`0x08..0x0f` still holding the original `88 + UID` bytes) and valid CRCs would
be accepted (it would take the mismatch → `0x1024c3c` → accept branch); it
only needs PWD `0x12345678` / PACK `0x5555` set on the clone.

### 2.4 Where bit 19 (`WriteRfidFail`) is set and cleared

* `0x101f1d8` (tag-fail/verify handler): calls `0x1024c3c` up to 3 times.
  * success (`r7 == 0` → `0x101f232`) → `0x101f158`;
  * failure → `[0x491c8+8] = 0`, `[0x207ec+0x27] = 0`, and **sets bit 19**
    (`0x101f22a`: `lsls r2, r2, #0x13` with `r2 = 1` → `0x80000`, OR into
    `[0x207ec+0x14]` at `0x101f22e`).
* `0x101f158` (tag-ok handler): sets tag-present `[0x491c8+8] = 1` and **clears
  bit 19** (`0x101f162`–`0x101f16a`, `bics` with `0x80000`), copies paper type
  into `[0x20920+6]`, sets `[0x491c8+0x6c..0x6e]` defaults.
* `0x1027518` (counter accounting, called from `0x1024ef4`): `used += pending`,
  writes the per-roll history record, and if `used > limit` (`[0x491c8+0x4e]`)
  **also sets bit 19** (`0x1027558`–`0x102755e`). → An exhausted roll is
  rejected with the same code `0x14`.
* `0x1024b2c` (RFID reset, called on connect / `RfidInfo` / status dump):
  tag-present = 0, pending = 0, **clears bit 19**.
* `0x1024ef4` (read-verify-writeback, roll and ribbon): header read, `0x1024c3c`
  verify, `0x101f158`, history update `0x102758c`, `0x1027518` accounting,
  `crc32(cache+0xc, 4)` → `cache+0x10`, TEA-encrypt `0x1018ca0` and write the
  updated counter blocks back to the tag (`0x1015f46`). This is the "chip
  counts prints" mechanism.

### 2.5 Triggers

* Main loop `0x1018b84` calls `0x1024dcc` on every tick (when `[0x20004] == 1`).
  `0x1024dcc` is the RFID state machine on byte `[0x2079e]`:
  bit0 → `0x101f1d8` (verify, sets/clears bit 19), bit6 → `0x101f288`,
  bit1/bit4 → re-read via `0x1024ef4` (failure only clears tag-present).
* 100 ms timer `0x1024e90` (called from the main loop at `0x1018bfe`): when
  `rfidMode` (`[0x2080c+2]` = `0x2080e`) is **3** → calls `0x1024c28` every
  10 ticks (1 s); when **2** → every 100 ticks (10 s). `0x1024c28` turns
  `[0x2079e]` bit4 into bit0, so the verify handler runs periodically.
* `0x1024b9c` (paper sensor check; `0x1013464` returns 0 when paper is present)
  sets `[0x2079e]` bit4; it is called from the boot/init path (`0x101fa40`,
  reachable via the thunk at `0x10100ec`). The main loop then runs
  `0x1024dcc`, which consumes bit4 by calling `0x1024ef4` (read + verify +
  writeback, failure only clears tag-present).
* `rfidMode` is set by the USB-serial debug command `test rfidMode <1|2|3>`
  (`0x1026c00`: `'1'`→1, `'2'`→2, `'3'`→3, anything else→0; 0/1 never trigger
  the periodic verify). Because the 0x207C8..0x492D0 region is zero-filled at
  boot, **rfidMode defaults to 0**; only the debug console or `0x1024c28`
  callers (RfidInfo handler `0x101525c`, boot path `0x1014598`, tishi handler
  `0x101ef24`, `0x1025c38`, jig status dump `0x102637c`) trigger verification.
* The jig commands `test rfid1`/`test rfid2` (`0x1024768`) call `0x1023d62`
  (`0x1024b2c` reset + `0x101f1d8` forced verify) — a debug-console way to set
  bit19 when no tag is present.

### 2.6 The only firmware bypass found: `[0x207ec+0xb]` / `#20001` **[static]**

**Flag.** `[0x207ec+0xb] = 1` makes `0x101e03c` return 0 (checked at
`0x101e044`–`0x101e04a`), so `PrintStart`/`SetPageSize`/`PrintQuantity` skip the
`0xDB In_PrintError` abort. `PrintStart` also reads the flag at `0x101856e`:
when it is 1 it runs the extra init at `0x1018598` (`[0x207ec+0xc] = 0x9388`,
`[0x203c0] = 5`, zero `[sp]+0x30` and `[0x204dc+6]`) before replying `0x02`.
What it does **not** bypass: the remaining `PrintStart` guards at
`0x1018450`–`0x1018466` (`0x10218a0` → `[0x21d0c]`, `0x101fdf4` →
`[0x21cec+0x1c]`, `[0x204f1] == 1`) still abort with `0xDB` (data 0).

**Writers/readers (whole image):**
* set to 1 only at `0x1024484` (USB debug console, below);
* cleared to 0 at `0x101427a` in `PrintEnd` `0x10141fc` (`0x1014274`: if 1 → 0);
* read at `0x101e044` (`0x101e03c`) and `0x101856e` (`PrintStart`).

**How `#20001` is reached — USB CDC serial console only:**
* The console line buffer is `0x47750` (`0x101dc5c`); the byte ring is
  `0x48160` (head/tail at `0x20690`/`0x20694`, pop `0x101a60c`).
* The ring is fed by the **USB CDC OUT endpoint 0x01** (`0x1027c4c` sets up
  EP `0x81`/`0x01`/`0x82` and submits a 64-byte read into `0x48560`; the USB
  stack strings `YICHIP FS USB` are at `0x1019e88`). So it is the wiki's
  "USB serial debug commands" (USB connected, printer off / charge mode).
* The parser `0x10278cc` runs from the main loop (`0x101be58` ← `0x101f020` /
  `0x101fac0`); for each received line it checks `0x101d410` (starts with `#`)
  → `0x10240c0`, or `0x101d3b4` (starts with `test `) → `0x102637c`.
* `0x10240c0` handles `#10001`–`#20101`; the `#20001` branch at `0x102446a`
  parses the argument with `0x10260b4`, which requires the format
  **`V%02d.%02d,<name>`** (it checks `V04.`, two digits, `,`, then copies the
  rest up to `*`; the **last 10 chars** of that string must be `[A-Z0-9]`).
  It **overwrites the device-name field `[0x20818+4]`** with `%s` and persists
  it, then compares the name against the 4-entry prefix table at `0x102a190`
  (`D11_H-`, `Fust_H-`, `D11S_H-`, `D11_Pro-` → model code `0x0210`/`0x0211`/
  `0x0212`/`0x0213` written to `[0x2000c]`). With a valid argument it prints
  `#20001:1` and sets `[0x207ec+0xb] = 1`; the invalid branch prints
  `#20001:0` and leaves the flag unchanged. For this D11 Pro the string is
  **`#20001 V04.01,D11_Pro-IB27010469*`** (hardware `04 01` from PrinterInfo
  `0x0c`; the name must keep the `D11_Pro-` prefix — passing the bare serial
  `IB27010469` renames the printer to the serial, see §2.7).
* No path from the SPP/BLE frame router `0x1015848` (47-opcode dispatch table,
  §3.8 of `d11pro_verified.md`) to `0x10278cc` / `0x10240c0` exists: the only
  caller of `0x10278cc` is the main loop, and the only caller of `0x10240c0` is
  `0x10278cc`. So `#20001` cannot be triggered over Bluetooth; it needs the
  USB CDC console.
* No opcode in the 47-entry protocol dispatch table sets this flag.

### 2.7 Live: USB-CDC debug console on COM5, `#20001` sets the flag (2026-12-26) **[live]**

Owner connected USB-C: Windows enumerated `USB Serial Device (COM5)`
(`USB VID:PID=3513:0001 SER=00000000050C`) next to the classic SPP link COM4.
Log: `local/hw_20261225/com5_console.txt` (hex + text), helper
`local/hw_20261225/com5_session.py`. 115200 8N1, DTR/RTS on, lines end CRLF.

* **The console works while the printer is ON** — COM4 SPP answered `0xA5` /
  `0x1A` at the same time. The wiki's "printer off / charge mode" is *not*
  required on 4.28.
* The console is silent on open (no boot banner); it answers only complete
  `#` / `test ` command lines. `#`-command replies carry a `*NN#` suffix:
  * `#10001*` → `#10001:V04.01,D11_Pro-IB27010469,1*39#`
  * `#10003*` → `#10003:4.28*18#`
* **`#20001` argument — the `*` terminator and the name prefix matter:**
  * `#20001 V04.01,IB27010469\r\n` → `#20001:0*39#` rejected (CR/LF lands in
    the copied 20-char window → last-10 `[A-Z0-9]` check fails, see §2.6)
  * `#20001 V04.01,IB27010469*\r\n` → `#20001:1*38#` accepted, flag set —
    **but the device name becomes `IB27010469`** (`#10001*` then answered
    `V04.01,IB27010469,1`) because `0x10260b4` sprints the argument into the
    persisted name field `[0x20818+4]`; the `D11_Pro-` prefix lookup that
    writes model code `0x0213` to `[0x2000c]` misses.
  * `#20001 V04.01,D11_Pro-IB27010469*\r\n` → `#20001:1*38#` accepted,
    flag set again and the name is restored (`#10001*` →
    `V04.01,D11_Pro-IB27010469,1`, last 10 chars `IB27010469` pass the check).
    **Use this form**; the earlier §2.6 proposal (bare serial) renames the unit.
* `test rfidMode [0|1|2|3]` — silent setter, no reply (`0x1026c00`); sent
  `1/2/3` then `0` (default restored).
* `test rfid1` → `rfid read success`, `paperType : 1`, `paperHeight : 40`,
  `tailHeight : 0`, `numOfPrint : 58`, `limitNum : 186`, `color lev: 160`
  (`0x1023d62` = `0x1024b2c` reset + `0x101f1d8` forced verify).
* `test rfid2` → `unsupported!` (not implemented in 4.28).
* `test get sensor` (GBK decoded):
  `F-V:4.28`, `bat_vol:8.33V,api:2251,adc:2008,lev:4`, `temp:22.13℃,api:131,adc:1086`,
  `hardware ver:B,api:204,adc:1120`, `up2 adc:1286`, `dw2 adc:1260`, `PWM:232`,
  `paper:1`, `ref paper out:1176`, `trans paper out:1835`, `seam:1434`,
  `trans:1400`, `twineSeam:1300`, `twineTrans:1300`, `color:160,change:0`,
  `lightAdmitting:2`, `bt status:未连接`, `usb status:已连接`,
  `cover status:盒盖关闭`, `paper status:有纸`, `error code id:00`.
* `test get rtc` → `time: 2026-12-26-22:8:47`.
* `test get current log len` → `当前事件个数: 77`; `test get all log` → 12832 B
  dump of 5 external-flash log files (addr `0x10dd000`/`0x10de000`/`0x10df000`/
  `0x10e0000`/`0x10e1000`, lengths 72/3928/184/1288/204, event counts
  18/982/46/322/51; records like `a30100b3` = event code + counter). New: a
  flash-resident event-log area at `0x10dd000+`.
* SPP state before/after (read-only): `RfidInfo 0x1B` uuid
  `88 1d 25 9b a3 1e 10 80`, used **58** / 186 (original roll tag still
  readable); `PrintStatus 0xB3` = `00 01 64 64 13 37 00 00`.

**Can the RFID check be unlocked without flashing? — Yes, via the console
`#20001` flag, with caveats.** `#20001:1` confirms `[0x207ec+0xb] = 1` was
written (`0x1024484` is the only writer); from there §2.6 applies:
`0x101e03c` returns 0 so `PrintStart`/`SetPageSize`/`PrintQuantity` skip the
`0xDB 14` abort on error bit 19. Caveats: the flag is cleared at `PrintEnd`
(`0x1014274`) and lost at power-off (RAM BSS) → re-send for every job; the
other `PrintStart` guards still apply; the console needs USB-C + a host PC
(not reachable over Bluetooth/SPP). The T1 no-tag print itself is still
pending: the roll tag is still readable (used 58), so the "no chip" state is
not active yet.

## 3. Live R5 tests — pending owner (physical paper swap)

Script: `local/r5_test.py <tag>` (full D110M_V4 job, logs every frame incl.
unsolicited `0xDB`, RfidInfo/`0x54`/PrintStatus/PrinterStatus before and after,
writes `local/hw_20261225/r5_<tag>.txt`). The script only needs COM4; the
paper/tag steps are physical.

| # | Setup (owner) | Run | What to record |
|---|---|---|---|
| T1 | Third-party / no-RFID paper loaded (or keep the roll and shield the RFID antenna with foil/paper so the tag cannot be read) | `python local/r5_test.py notag` | RfidInfo (expect tag-present 0), PrintStart reply (`0x02` vs `0xDB 14`), SetPageSize/PageEnd, PrintStatus, did it print? |
| T2 | Original T14x40 tag placed next to the third-party paper inside the antenna area (chip reused) | `python local/r5_test.py tagreuse` | same + RfidInfo + whether the counter on the original tag advanced |
| T2b (optional) | Wiki trick: close the lid with the original tag near the antenna, then remove the tag before printing | `python local/r5_test.py wikitrick` | same; tests whether the cached tag state allows printing after removal |
| T3 | Restore original roll | `python local/r5_test.py orig2` | confirm normal state (control) |

Note: if the firmware rejects `PrintStart`, the script still sends the rest of
the sequence and logs the printer's `0xDB`/`0xB3` answers, so each step's
response is captured.

## 4. Workarounds (analysis)

1. **Reuse the original tag** (T2 / T2b): the firmware only needs a readable,
   authentic tag near the antenna; the paper itself has no electronics.
   Keeping the original tag beside third-party paper should print (and will
   consume the original counter). The wiki's "tag on the outer case, then
   remove it after lid close" trick relies on the cached tag state; test T2b
   will show whether 4.28 still re-verifies periodically (`rfidMode`).
2. **Clone the tag** (NTAG213): all three secrets are now known from the
   firmware:
   * `PWD_AUTH` password **`0x12345678`**, expected PACK **`0x5555`**
     (hard-coded at `0x1015d78`; set on the tag at page 43/44, see §2.3);
   * the 16-byte TEA key from the RAM init image:
     `k0=0x0000CCA1, k1=0x000072B7, k2=0x00006758, k3=0x000065C9`
     (bytes `a1 cc 00 00 b7 72 00 00 58 67 00 00 c9 65 00 00`, §2.3);
   * the two CRC32 values (public algorithm, table in firmware).
   A clone must accept `PWD_AUTH(0x12345678)` (PWD/PACK set on the clone) and
   carry the TEA-encrypted 120-byte payload (pages 5–34) with valid CRCs. The
   payload UUID (`88 + UID[0..6]`) does **not** have to match the clone's UID:
   the `memcmp` at `0x1024f3a`/`0x101f2c2` only short-cuts the TEA/CRC re-check,
   and a mismatch falls back to `0x1024c3c` which accepts any valid payload
   (§2.3.1). UID/barcode/serial alone are not enough — PWD_AUTH + TEA + CRC32
   are the gates.
3. **Firmware patch** (we already have a working `0xF5`/`0x90`–`0x9E` flash
   path and the 4.28 image): patch `0x101e03c` to `movs r0,#0; bx lr` (all
   print commands ignore the error word), or suppress the three bit-19 set
   sites (verify-fail `0x101f22a`–`0x101f22e`, accounting `0x1027558`–`0x1027562`,
   history sync `0x102763c`–`0x1027646`). **Built and statically verified
   offline** with `analysis/tools/fw_patch.py` (default `unlock` preset =
   3 bit-19 suppressions + `no_tag_writeback` `0x1024f76` `01 AD → 19 E0`,
   container CRCs recomputed, diff limited to the 4 patch sites + 2 CRC
   fields, CLI `firmware` dry-run + `--flash --mock` accepted): see
   `analysis/d11pro_rfid_patch_image.md`. Same builder is now a CLI subcommand:
   `niimbot firmware patch --preset unlock [--bump-version] [--flash …]`
   (Rust port, byte-identical output; dry-run default, `--flash` asks for
   confirmation) — §4.1. **Live flash attempted 2026-12-27** (owner-approved,
   SPP + BLE): `0x9D=1`, `0x9E=1`, watchdog reset, but the printer keeps
   booting the old 4.28 image (`0x40 09` = `04 1c`; also with a pure
   official 4.28 body + version bump) — see
   `analysis/d11pro_rfid_patch_image.md` §8. Patch route blocked; the
   USB-CDC console path (item 4) is the working unlock.
4. **USB-serial debug console `#20001`** **[live 2026-12-26, §2.7]**:
   `#20001 V04.01,D11_Pro-IB27010469*` sets `[0x207ec+0xb] = 1` (bypasses the
   error-word check only; cleared on PrintEnd; other PrintStart guards still
   apply). Reachable only through the USB CDC console (COM5, works with the
   printer ON, not over Bluetooth); the argument is written to the persisted
   name field, so keep the `D11_Pro-` prefix. The console also has
   `test rfidMode <1|2|3>` (silent set, §2.5) and `test rfid1` (works) /
   `test rfid2` (`unsupported!`). Software port: `niimbot unlock` and
   `niimbot print/image/batch --console-port COM5` — §4.1.
5. **Client-side bypass is pointless**: the block happens in the printer before
   any print job starts; the official app additionally runs its own RFID /
   `PrintStrategy` checks (see `analysis/cross_platform_plan.md` R5), so a
   patched app still cannot print without a valid tag.

### 4.1 Software ports in `niimbot-cli` (offline, no flash)

All three R5 findings are now available as `niimbot` subcommands (Rust, no
Python needed; tests in `rust/crates/niimbot-cli/tests/cli.rs`):

The Label Studio desktop app also exposes them (2026-12-27): `print_label` /
`print_batch` take an optional USB-CDC console port (unlock line re-sent
before every job, 1-bit and 16-level grayscale), the Print tab has an "RFID
unlock (USB-CDC console)" section (port, "unlock before every print" toggle,
"Send unlock now"), the Consumable panel warns at/over the roll limit
(`rollLimitState`), and the Device dialog adds the `0x54` counter, `0x58`
sounds and `0x28` printer reset. See `app/README.md` § Printing.

* **USB-CDC console driver** (`niimbot-protocol::console`,
  `niimbot-transport::console::UsbConsole`, `niimbot unlock`):
  * 115200 8N1, DTR/RTS on, CRLF lines, 3 s reply timeout, `*NN#` reply
    checksum verified (XOR of the body after `#`).
  * `niimbot unlock --port COM4 --console-port COM5` reads model / serial /
    hardware version (`PrinterInfo 0x08/0x0b/0x0c`), builds
    `#20001 V04.01,D11_Pro-IB27010469*` (`console::unlock_line`) and expects
    `#20001:1*38#`. `--name … [--hw-version 04.01]` skips the SPP read;
    `--dry-run` prints the line only. A name without the `D11_Pro-` prefix
    is accepted by the firmware but renames the printer → the CLI warns.
  * `print` / `image` / `batch` take `--console-port COM5`: the line is sent
    before **every** job (the flag is cleared at PrintEnd). Live 2026-12-27:
    `niimbot unlock --port COM4 --console-port COM5` →
    `COM5: -> #20001 V04.01,D11_Pro-IB27010469*` / `<- #20001:1*38#`;
    `niimbot image --port COM4 --input local/test-144x472.png --console-port
    COM5` sent the line then printed (PrintStatus `00 01 64 64 15 16 00 00`,
    tag `used` 63 → 64).
  * Unit tests cover the live reply strings/checksums, the `*`/name rules
    (`V04.` literal, ≤ 20 chars, 10-char `[A-Z0-9]` tail), the framing
    buffer, and a fake `ConsoleLink` end-to-end with the mock printer.
* **Firmware patch** (`niimbot-protocol::firmware_patch`,
  `niimbot firmware patch`): Rust port of `fw_patch.py` — same 5 patches,
    5 presets, `--patch/--only/--bump-version`; recomputes payload + header
    CRC32 and verifies container CRCs + diff scope. Dry-run by default;
    `--flash` requires typing `flash` (or `--yes`). Output is byte-identical
    to the Python-built `D11_Pro_4.28_rfid_unlock*.bin` images (verified:
    payload `F1E5423E` / header `BCA87DF1` / whole `EC5B65A1`; `_all`
    `EE0DBC62`; `_v429` header `04141A94`). Live flash 2026-12-27: ACKed
    (`0x9D=1`, `0x9E=1`) but the printer stays on 4.28 → see
    `d11pro_rfid_patch_image.md` §8.
* **NTAG213 tag payload** (`niimbot-protocol::rfid_tag`, `niimbot rfid-tag`):
  Rust port of `rfid_tag_tool.py` — TEA-ECB with the `0x207A8` key, CRC32
    pair, layout accessors, `reset --new-uuid`, `make` (alias `clone`), 120
    bytes out (`--out` for an NFC writer). Cross-checked against the Python
    vector (`make 58 186 1 PC0IB17312001558 08152233 "88 1d 25 9b a3 1e 10 80"`
    → identical ciphertext; `reset --new-uuid` → identical ciphertext).
* **`niimbot rfid`** now prints `used <n> / limit <m>  (remaining <r>)` and
  warns at/over the limit (`0xDB 14 WriteRfidFail`); JSON adds `remaining`
  and `warnings`.

## 5. Wiki reference

`https://printers.niim.blue/other/rfig-tags/` documents the NTAG213 layout
(TEA-ECB encrypted pages 5–34, CRC32s) and the "tag near antenna then remove"
trick, and notes it "may not work on all models/firmware versions" and "will
not work with the official app, as the counter there is synchronized with the
cloud". Our firmware analysis matches that layout.

## 6. Resetting the RFID "used" counter — what is possible

**No protocol command resets it.** Firmware writers of the cache `used` field
(`0x491C8+0x0E`): `0x1027518` (accounting: `used += pending`, or `0xFFFF` on
overflow), `0x102758C` (history sync), and `0x1024C3C` (zero on CRC mismatch —
which also fails the tag). `PrinterReset 0x28` (`0x1024B08`) resets the
settings defaults only; `0x54`/`0x52` are read-only; the write-back path
(`0x1024EF4`) only writes `used + pending` to blocks 5–6.

The counter exists in two places:

1. **Tag payload** (pages 5–34, TEA-ECB, key `0x207A8`): `used` u16 LE at
   decrypted `0x02..0x03`, CRC32 #1 at `0x04..0x07`, CRC32 #2 at `0x74..0x77`.
2. **Printer history record** (settings block `0x20920`, persisted to flash
   `0x10FF000`; count `0x20948`, 12-byte records at `0x2094C`, keyed by the
   8-byte UUID at record+4). `0x102758C` (called on every tag-ok read) keeps
   `used = max(tag used, record used)` — so zeroing the tag with the **same
   UUID** is undone on the next read (`cache.used` is raised back to the
   record's value). Changing the payload UUID (any byte of `0x08..0x0F`, e.g.
   `0x80 → 0x81`) makes the lookup miss and a **new record** is appended with
   `used = 0` (the UID-vs-payload `memcmp` at `0x1024F3A` then falls back to
   the TEA/CRC verify at `0x1024C3C`, which does not check the UID — accepted).

### Option A — rewrite the tag with an NFC writer (true reset)

1. Read NTAG213 pages 5–34 (120 bytes) with a phone NFC app or USB reader
   (PWD_AUTH password `0x12345678`, PACK `0x5555`; the printer sends
   `PWD_AUTH` before every read, so the pages are likely read-protected).
2. `python analysis/tools/rfid_tag_tool.py reset <240-hex> 0 --new-uuid` (or
   `niimbot rfid-tag reset <240-hex> --used 0 --new-uuid`, same output) →
   decrypts (TEA key), sets `used = 0`, flips the last payload UUID byte
   (`0x0F`) so the printer's history-record lookup misses and a fresh record
   is created with `used = 0`, recomputes both CRC32s, re-encrypts and prints
   the new 120 bytes. (Without `--new-uuid` the printer's existing history
   record raises `used` back to its old max on the next read.)
3. Write pages 5–34 back (30 pages; keep page 43/44 PWD/PACK untouched).
4. On the next tag read the printer creates a fresh history record and the
   limit check (`used <= limit`) passes.

### Option B — firmware patches (ignore the counter / stop writing it to the tag)

Write-back trigger chain: the row pipeline (`0x1022DC2`) calls `0x1024BDC`,
which increments the pending counter `[0x2079E+4]` and sets `[0x2079E]` bit6
(verify only); page/job end (`0x1022F9A` / `0x1022FF0`) calls `0x1024EE0`,
which sets `[0x2079E]` bit1; the main-loop state machine `0x1024DCC` then
runs `0x1024EF4` ×3: verify (`0x1024C3C`) → `0x101F158` → history sync
`0x102758C` → accounting `0x1027518` (`used += pending`, `used > limit` →
bit 19) → CRC32 → TEA-encrypt → write blocks 5–6 (`0x1015F46`) → readback
`0x1015DF8` + `memcmp`.

**B1 — ignore the limit (never lock):** at `0x01027558` the code sets bit 19
(`WriteRfidFail`) when `used > limit`. Replace the first halfword (`ldr r0,
=0x207EC`, bytes `09 48`, file offset `0x17574`) with `b 0x102756E`
(`09 E0`); `0x102756E` is `pop {r4,r5,r6,pc}`, so the whole bit-19/log block
is skipped. The counter still rises but the printer never blocks on it.

**B2 — don't write the count to the tag:** at `0x01024F76` (`add r5, sp, #4`,
bytes `01 AD`, file offset `0x14F92`) replace with `b 0x1024FAC` (`19 E0`);
`0x1024FAC` is `mov r0, r4` with `r4 = 0` → returns 0 immediately, skipping
TEA re-encrypt + `0x1015F46` writes of blocks 5–6 + readback. The tag's
`used` is never updated. Note: accounting (`0x1027518`) and the per-UUID
history record (`0x102758C`) still run before this point, so the printer's
own record keeps counting and would still hit the limit check unless B1 is
also applied.

B1 + B2 = the printer neither writes the count to the tag nor ever blocks on
it. Flash via the existing `0xF5`/`0x90..0x9E` path (`niimbot firmware --flash
--port COM4 --force`, same tooling that flashed 4.27 → 4.28). Requires owner
go-ahead; verify with a label.

**Builder (2026-12-26, offline, not flashed):** `analysis/tools/fw_patch.py`
(or the Rust CLI port `niimbot firmware patch`, §4.1 — byte-identical output)
produces a patched 4.28 container with recomputed payload/header CRC32 and
verification (`list` / `build` / `verify`). The default `unlock` preset applies
the three bit-19 suppressions (`no_bit19_verify` `0x0101F22C` `11 43 → 00 00`,
`no_bit19_account` `0x01027558` `09 48 → 09 E0`, `no_bit19_sync` `0x0102763C`
`08 48 → 09 E0`) plus B2 (`no_tag_writeback` `0x01024F76` `01 AD → 19 E0`);
optional presets `unlock_all` (adds `ignore_errorword` `0x0101E03C`), `limit_only`,
`nowrite`, `errorword`, and `--bump-version` (4.29, for an equal-version flash
rejection). Details, manifest, flash and rollback steps:
`analysis/d11pro_rfid_patch_image.md`.

**No-flash equivalent of B2 (wiki trick):** let the printer read the tag at
cover-close (session start, `0x1024B9C` → bit4 → `0x1024EF4`), then remove
the tag before printing. At page end `0x1024EF4` fails at the first select
(`0x1015D18`) → no accounting, no write-back → the tag's `used` stays. Keep
the tag away until power-off / cover-open (the pending count lives in RAM and
would be written on the next successful `0x1024EF4`). Works while the tag's
`used <= limit` (now 58 / 186); avoid `0x1A` RfidInfo polls while the tag is
away (bit4→bit0 `0x1024C28` + `0x101F1D8` can set bit 19 on a failed verify).

### Not a reset

Neither B2 nor the wiki trick resets an existing count: the tag keeps its
current `used` (and an already over-limit tag is still rejected at read time,
`used > limit` → bit 19); the history record keeps the old max. They only
stop the count from growing (B1 additionally stops the printer from ever
blocking on it).
