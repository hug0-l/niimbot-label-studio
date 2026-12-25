# R5 — RFID / consumable lock on the D11 Pro (firmware vs app)

Status: **static analysis complete + baseline print done (2026-12-25 21:24);
live no-tag / reused-tag tests pending owner (physical paper swap).**

Question (owner, 2026-12-25): does the D11 Pro firmware itself refuse to print
without an original RFID-tagged roll (or with an exhausted counter), or is the
block only in the official app? If firmware blocks, is the check presence,
UID/barcode/capacity, or cryptographic authentication? What workarounds exist?

Device: D11 Pro, model `0x0213` (531), firmware **4.28**, classic SPP COM4.
Firmware image analysed: `local/firmware/D11_Pro_4.28.bin` (payload base
`0x01010000`, file header `0x1c`), same image that was flashed on 2026-12-17.

## 0. Answer in one paragraph

**The firmware blocks, not the app.** The D11 Pro 4.28 image has an RFID state
machine that reads the roll tag (NTAG213), TEA-decrypts its data with a 16-byte
key held in RAM, checks two CRC32 values, and when the tag is missing/unreadable
(or the tag's used count exceeds its limit) it sets error bit 19 of the printer
error word (`0x207ec + 0x14`). `PrintStart`, `SetPageSize` and `PrintQuantity`
all call the error-code lookup `0x101e03c` first; on a non-zero code they reply
`0xDB In_PrintError <code>` (bit 19 → code **`0x14` WriteRfidFail**) instead of
the normal ACK and do not start a job. So the lock is **tag presence + TEA/CRC32
tag authenticity + counter limit**, enforced in firmware. The only firmware-side
bypass found is a debug flag (`[0x207ec+0xb] = 1`, set by the USB-serial debug
command `#20001`, cleared at PrintEnd) that makes `0x101e03c` return 0.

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

1. Reads the 20-byte header (`0x1015d18`) into the cache.
2. Reads tag blocks 7/11/15/19/23/27/31 and block 5 (`0x1015df8`) and
   **TEA-ECB decrypts** 8-byte chunks into the cache with `0x1018c40`
   (32 rounds, delta `0x9E3779B9`, initial sum `0xC6EF3720`) using the
   **16-byte key at RAM `0x207a8`** (`0x1018ca0` is the matching TEA encrypt).
3. Verifies two **CRC32** values with `0x101c5d0` (standard reflected CRC32,
   poly `0xEDB88320`, table at `0x1033a54`):
   * `crc32(cache + 0xc, 4) == *(u32 *)(cache + 0x10)`
   * `crc32(cache + 0x14, 0x6c) == *(u32 *)(cache + 0x80)`
   Mismatch → log (`0x310f`/`0x3010`) and return `0xf7` (fail).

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

### 2.6 The only firmware bypass found

* `[0x207ec+0xb] = 1` makes `0x101e03c` return 0, so `PrintStart`/`SetPageSize`/
  `PrintQuantity` skip the error check.
* Written only at `0x1024484` inside the **USB-serial debug console** command
  handler `0x10240c0`: command `#20001` → prints `#20001:1` and sets the flag
  (the `#20001:0` branch does not clear it; `PrintEnd` `0x101427a` clears it).
  The console is the wiki's "USB serial debug commands" (USB connected, printer
  off / charge mode); whether the D11 Pro exposes it over its USB-C port is
  untested.
* No opcode in the 47-entry protocol dispatch table sets this flag.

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
2. **Clone the tag** (NTAG213): needs
   * the 16-byte TEA key — **now extracted** from the RAM init image:
     `k0=0x0000CCA1, k1=0x000072B7, k2=0x00006758, k3=0x000065C9`
     (bytes `a1 cc 00 00 b7 72 00 00 58 67 00 00 c9 65 00 00`, see §2.3), and
   * the NTAG213 4-byte `PWD_AUTH` password (page 43; `test unlock chip` /
     `test get chip lock` debug commands; may be default/per-batch), and
   * the two CRC32 values (public algorithm, table in firmware).
   UID/barcode/serial alone are not enough — the TEA + CRC32 check fails.
   The payload UUID is `0x88 + UID[0..5]`; whether the firmware cross-checks it
   against the chip UID is not yet verified.
3. **Firmware patch** (we already have a working `0xF5`/`0x90`–`0x9E` flash
   path and the 4.28 image): patch `0x101e03c` to `movs r0,#0; bx lr` (all
   print commands ignore the error word), or NOP the bit-19 OR at `0x101f22a`
   and the limit branch at `0x1027558`–`0x102755e`. Recompute the firmware
   container CRC32 (our `pull_firmware.py` already validates it) before flashing.
   Untested; requires owner go-ahead and a label for verification.
4. **USB-serial debug console `#20001`**: sets the bypass flag without flashing
   (cleared on PrintEnd). Only useful if the D11 Pro exposes the debug console
   on USB in charge mode; untested.
5. **Client-side bypass is pointless**: the block happens in the printer before
   any print job starts; the official app additionally runs its own RFID /
   `PrintStrategy` checks (see `analysis/cross_platform_plan.md` R5), so a
   patched app still cannot print without a valid tag.

## 5. Wiki reference

`https://printers.niim.blue/other/rfig-tags/` documents the NTAG213 layout
(TEA-ECB encrypted pages 5–34, CRC32s) and the "tag near antenna then remove"
trick, and notes it "may not work on all models/firmware versions" and "will
not work with the official app, as the counter there is synchronized with the
cloud". Our firmware analysis matches that layout.
