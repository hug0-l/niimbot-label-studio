# R5 RFID lock — patched D11 Pro 4.28 image (built offline; live flash tried 2026-12-27, did NOT switch)

Date: 2026-12-26 (built) / 2026-12-27 (flash attempt). Status: **built and
statically verified offline; flashed live on 2026-12-27 (owner-approved) — the
printer ACKs every step (`0x9D=1`, `0x9E=1`, event `0x608`) but keeps booting
the old 4.28 image, so the patch is NOT active (§8). The working path is the
USB-CDC console flag `#20001` (`analysis/d11pro_rfid_r5.md` §2.7/§4.1).**

Builder: `analysis/tools/fw_patch.py` (pure Python + optional Capstone) or its
Rust CLI port `niimbot firmware patch` (`rust/crates/niimbot-cli`, byte-identical
output; dry-run by default, `--flash` asks for confirmation). Outputs
(git-ignored): `local/firmware/D11_Pro_4.28_rfid_unlock.bin` (default `unlock`
preset) and the variants listed in §5.

## 1. What the patches do

The D11 Pro 4.28 error word is `[0x207EC+0x14]`. `get_error_code()`
(`0x0101E03C`) maps its bits to error codes: bit 0 → 1, bit 1 → 2, …, bit 14 →
`0x0F`, **bit 19 (`0x00080000`, `WriteRfidFail`) → `0x14`**. `PrintStart`,
`SetPageSize`, `PrintQuantity` and `PrinterCheckLine` call it and abort with
`0xDB <code>` when it is non-zero (`0x101E03C` itself returns 0 when the
debug-console flag `[0x207EC+0xB]` is 1 — the USB-CDC `#20001` bypass, §2.6 of
`d11pro_rfid_r5.md`).

Bit 19 is written in exactly **three** places in the 4.28 payload (scan: every
`lsls rX, rX, #0x13` followed within 12 bytes by `str rX, [rY, #0x14]` →
`0x101F22E`, `0x102755E`, `0x1027644`; the two other writers of that word are
the `bics` clears `0x101F16A` and `0x1024B40`):

| # | name | VA | file off | orig → new | effect |
|---|---|---|---|---|---|
| 1 | `no_bit19_verify` | `0x0101F22C` | `0xF248` | `11 43` → `00 00` | `orrs r1, r2` → `nop`: tag-verify failure (`0x101F1D8`, 3× `0x1024C3C` failed) no longer ORs bit 19 into the error word; `str r1,[r0,#0x14]` writes the unchanged word |
| 2 | `no_bit19_account` | `0x01027558` | `0x17574` | `09 48` → `09 E0` | `ldr r0,=0x207EC` → `b 0x102756E` (`pop {r4,r5,r6,pc}`): accounting `0x1027518` (`used += pending`, `used > limit`) no longer sets bit 19 / logs `0x300E` |
| 3 | `no_bit19_sync` | `0x0102763C` | `0x17658` | `08 48` → `09 E0` | `ldr r0,=0x207EC` → `b 0x1027652` (`pop {r3,r4,r5,r6,r7,pc}`): history sync `0x102758C` (`used` vs limit) no longer sets bit 19 / logs `0x300D` |
| 4 | `no_tag_writeback` | `0x01024F76` | `0x14F92` | `01 AD` → `19 E0` | `add r5,sp,#4` → `b 0x1024FAC` (`mov r0,r4`, `r4=0` → return 0): `0x1024EF4` skips TEA re-encrypt + write blocks 5–6 (`0x1015F46`, the only caller) + readback (`0x1015DF8`) — the tag's `used` is never updated |
| (5) | `ignore_errorword` | `0x0101E03C` | `0xE058` | `10 B5 00 F0 09 F8` → `00 20 70 47 00 BF` | `push {r4,lr}; bl 0x101E054` → `movs r0,#0; bx lr; nop`: `get_error_code()` always 0 — blanket bypass of **all** error-word checks (also cover-open / paper-out). **Not in the default preset** |

Presets (`fw_patch.py list`):

| preset | patches | use |
|---|---|---|
| `unlock` (default) | 1 + 2 + 3 + 4 | surgical RFID unlock + no count write-back |
| `unlock_all` | 1 + 2 + 3 + 4 + 5 | same + blanket error-word bypass |
| `limit_only` | 2 + 3 | never block on the limit; count still written to the tag |
| `nowrite` | 4 | only stop writing the count to the tag |
| `errorword` | 5 | only the blanket error-word bypass |

## 2. Resulting behaviour (static analysis)

* **No tag / third-party roll without a chip:** `0x1024B9C` (paper-sensor check)
  → `0x1024DCC` → `0x1024EF4` fails at the ISO14443A select (`0x1015D18`) —
  failure only clears tag-present (`0x101F2F2` / `0x1024E2C`), no error bit;
  periodic verify `0x101F1D8` fails 3× and would set bit 19 at `0x101F22A` —
  patched away (1). `get_error_code()` stays 0 → `PrintStart` /
  `SetPageSize` / `PrintQuantity` / `PrinterCheckLine` pass, rows print.
  The other `PrintStart` guards (`0x10218A0`, `0x101FDF4`, `[0x204F1]`) are
  untouched and still apply.
* **Tag present (original roll):** first `0x1024EF4` reads the tag, history
  sync (`0x102758C`) and accounting (`0x1027518`) still run in RAM, but
  neither can set bit 19 (1–3), and the TEA re-encrypt + block 5–6 write +
  readback are skipped (4) → the tag's `used` byte on the chip stays frozen.
  The printer's own history record (flash-persisted, 12-byte records at
  `0x2094C`) can still grow, but it can no longer block printing.
* **Real errors still block** in the default `unlock` preset: cover open,
  paper out, overheat, etc. still set their error-word bits and `0x101E03C`
  still maps them, because patch 5 is not applied.
* **Not a counter reset:** the tag keeps its current `used` (186 limit, was
  58); the history record keeps its old max. Reuse the tag as-is or use
  `analysis/tools/rfid_tag_tool.py reset ... --new-uuid` for a true reset.

## 3. Container CRC recompute

The `0x18` firmware container is unchanged in size (148008 bytes = 0x1C header
+ 147980 payload):

* payload CRC32 (header `0x08..0x0B`, LE) = `crc32(payload)` over
  `file[0x1C:]`;
* header CRC32 (header `0x18..0x1B`, LE) = `crc32(header[0x00..0x17]` with
  bytes `0x01..0x03` zeroed`)`;
* signature `0x18`, payload length `147980`, version `0x01AC` (4.28), model
  `0x0210` (528) are unchanged (unless `--bump-version`).

`fw_patch.py build` does this and then runs `verify`:

```
ok    container CRCs valid (header + payload)
ok    no_bit19_verify @ VA 0x0101f22c file 0xf248: 11 43 -> 00 00
      disasm 0x0101f22c: 0000       movs r0, r0        (nop)
      disasm 0x0101f22e: 4161       str r1, [r0, #0x14]
      disasm 0x0101f230: f8bd       pop {r3, r4, r5, r6, r7, pc}
ok    no_bit19_account @ VA 0x01027558 file 0x17574: 09 48 -> 09 e0
      disasm 0x01027558: 09e0       b #0x102756e
ok    no_bit19_sync @ VA 0x0102763c file 0x17658: 08 48 -> 09 e0
      disasm 0x0102763c: 09e0       b #0x1027652
ok    no_tag_writeback @ VA 0x01024f76 file 0x14f92: 01 ad -> 19 e0
      disasm 0x01024f76: 19e0       b #0x1024fac
ok    diff limited to 15 byte(s): 4 patch site(s) + CRC fields
diff  0x0008..0x000b: bb 46 77 54 -> 3e 42 e5 f1     (payload CRC32)
diff  0x0018..0x001b: a2 e2 e4 1a -> f1 7d a8 bc     (header CRC32)
diff  0xf248..0xf249: 11 43 -> 00 00
diff  0x14f92..0x14f93: 01 ad -> 19 e0
diff  0x17575..0x17575: 48 -> e0
diff  0x17658..0x17659: 08 48 -> 09 e0
```

(Only the changed bytes are listed; `0x17574` stays `09`.)

## 4. Reproduce

```powershell
python analysis\tools\fw_patch.py list
python analysis\tools\fw_patch.py build --preset unlock --out local\firmware\D11_Pro_4.28_rfid_unlock.bin
python analysis\tools\fw_patch.py verify --image local\firmware\D11_Pro_4.28_rfid_unlock.bin
# other variants
python analysis\tools\fw_patch.py build --preset unlock_all --out local\firmware\D11_Pro_4.28_rfid_unlock_all.bin
python analysis\tools\fw_patch.py build --preset unlock --bump-version --out local\firmware\D11_Pro_4.28_rfid_unlock_v429.bin
```

Rust CLI equivalent (same byte-for-byte result; dry run writes only the local
file, `--flash` asks for confirmation or takes `--yes`):

```powershell
cd rust
cargo run -p niimbot-cli -- firmware patch --list
cargo run -p niimbot-cli -- firmware patch --preset unlock
#   -> ..\local\firmware\D11_Pro_4.28_rfid_unlock.bin (byte-identical to fw_patch.py:
#      payload F1E5423E, header BCA87DF1, whole EC5B65A1)
cargo run -p niimbot-cli -- firmware patch --preset unlock --bump-version
cargo run -p niimbot-cli -- firmware patch --preset unlock --flash --port COM4 --force   # type 'flash'
cargo run -p niimbot-cli -- firmware patch --preset unlock --flash --mock --yes
```

`build` refuses to run if the source bytes at a patch VA differ from the
expected original (wrong firmware version) and fails if any byte outside the
patch sites + CRC fields + (optional) version field differs from the original.

Validated with the repo tooling (offline, no printer involved):

```powershell
cd rust
cargo run -p niimbot-cli -- firmware --file ..\local\firmware\D11_Pro_4.28_rfid_unlock.bin
#   header: signature 0x18, version 4.28 (raw 428 / 0x01ac), model 528 (0x0210)
#   validated: 148008 bytes total, 147980 payload bytes, payload CRC32 ok, header CRC32 ok
#   transfer plan: whole-image CRC32 EC5B65A1, 741 chunk(s) x <= 200 bytes
cargo run -p niimbot-cli -- firmware --file ..\local\firmware\D11_Pro_4.28_rfid_unlock.bin --flash --mock
#   flashing ... 741 chunks, whole-image CRC32 EC5B65A1 as version 4.28
#   firmware commit accepted (FirmwareResult 0x9e = 1).
```

## 5. Image manifest (local, not committed)

| file | version | payload CRC32 | header CRC32 | whole-file CRC32 | size |
|---|---|---|---|---|---|
| `D11_Pro_4.28.bin` (original) | 4.28 | `547746BB` | `1AE4E2A2` | `49C96124` | 148008 |
| `D11_Pro_4.28_rfid_unlock.bin` (`unlock`) | 4.28 | `F1E5423E` | `BCA87DF1` | `EC5B65A1` | 148008 |
| `D11_Pro_4.28_rfid_unlock_all.bin` (`unlock_all`) | 4.28 | `F3B39BFD` | `EE1AE48B` | `EE0DBC62` | 148008 |
| `D11_Pro_4.28_rfid_unlock_v429.bin` (`unlock --bump-version`) | 4.29 | `F1E5423E` | `04141A94` | `EC5B65A1` | 148008 |

Note: the whole-file CRC32 does not change when only the header changes
(recomputed header CRC compensates the version byte), so the `unlock` and
`v429` variants share `EC5B65A1`; the printer's `0x91` whole-image CRC check
therefore accepts either.

## 6. Flash procedure (owner only — NOT done here)

Prerequisite: original 4.28 image and `local/firmware/D11_Pro_4.28_rfid_unlock.bin`
on disk; printer idle on COM4 (SPP), no label needed for the transfer itself.
The printer answers `0x9A` chunk requests and `0x9D` after the last chunk (see
`firmware_d11pro.md` "Flashing protocol").

```powershell
cd rust
cargo run -p niimbot-cli -- firmware --file ..\local\firmware\D11_Pro_4.28_rfid_unlock.bin --flash --port COM4 --force
```

`--force` is needed because the patched image keeps version 4.28 (equal to the
printer's current 4.28; the CLI's version guard only allows strictly newer).
If the printer rejects the equal-version flash (it answers `In_FirmwareResult
0x9E = 0`), build the bumped variant and flash it without `--force`:

```powershell
python analysis\tools\fw_patch.py build --preset unlock --bump-version --out local\firmware\D11_Pro_4.28_rfid_unlock_v429.bin
cd rust
cargo run -p niimbot-cli -- firmware --file ..\local\firmware\D11_Pro_4.28_rfid_unlock_v429.bin --flash --port COM4
```

The printer 0x9B handler does not compare versions (it checks the header CRC32,
the model u16 against the 4-entry table `0x102A190`, and the payload CRC32 at
`0x9C`), so equal-version should be accepted; the variant exists only as a
fallback.

After the flash (power-cycle, then over COM4):

1. `0x40 09` → `0x49 04 1c` (4.28) or `04 1d` (v429) — firmware accepted.
2. `0xA3 01` → `0xB3` idle, error 0; `0x1A 01` → `RfidInfo` still readable.
3. Print a label **without** any tag (third-party roll or original roll with the
   tag shielded): expect `PrintStart 0x02`, rows accepted, label fed, error 0.
4. Print with the original tag: `RfidInfo` `used` must stay at its old value
   (e.g. `58`) after the job (B2), and `0x54`/history may rise without blocking.
5. Rollback: flash the original `D11_Pro_4.28.bin` the same way (same-version
   flash, `--force`; or keep the v429 → 4.28 original as a downgrade, `--force`).

## 7. Risks / open questions (untested on hardware)

* The three bit-19 patches and the write-back skip are verified statically and
  with the mock printer up to the transfer plan; the actual print behaviour
  without a tag has not been exercised on the device (needs one label).
* `unlock_all` (`ignore_errorword`) disables **all** error-word gating in
  `PrintStart`/`SetPageSize`/`PrintQuantity`/`PrinterCheckLine`, including
  cover-open and paper-out — prefer `unlock` unless a specific non-RFID error
  bit still blocks.
* The official app's own RFID checks (`PrintStrategy`) are unaffected; this is a
  printer-side unlock. The CLI/lab print path does not check RFID.
* If the printer rejects an equal-version image, use `--bump-version` (§6).
* Gray `0x8D` rows remain unvalidated on hardware (unrelated to this patch).

## 8. Live flash attempt 2026-12-27 — protocol accepts, boot does not switch

Owner approved flashing; device connected (COM4 SPP + COM5 USB-CDC). Log:
`local/hw_20261225/r5_flash_run_20261227.log` (+ `ble_ver_poll.log`,
`ble_flasher.py`, `full_length_prints_20261227.log`).

| # | Transport | Image | Steps | After reset / power-cycle |
|---|---|---|---|---|
| 1 | SPP COM4 `--force` | `D11_Pro_4.28_rfid_unlock.bin` | 741 chunks, `0x9D=1`, `0x9E=1`, event `0x608`, watchdog reset | `0x40 09` = `04 1c` (4.28). Test print 144x80 OK (page complete) but tag `used` 58 → 59 (console `test rfid1`) → `no_tag_writeback` not active |
| 2 | SPP COM4 | `D11_Pro_4.28_rfid_unlock_v429.bin` (4.29) | same | `0x40 09` = `04 1c` — not 4.29, also after owner power cycles (cable on / cable off) |
| 3 | SPP COM4 | official 4.28 body + version bumped to 4.29, no code patches (`D11_Pro_4.28_orig_v429.bin`, header CRC `a25885c7`, whole CRC `49C96124`) | same | `0x40 09` = `04 1c` |
| 4 | **BLE** (bleak GATT, MTU 244, `local/hw_20261225/ble_flasher.py`) | `D11_Pro_4.28_rfid_unlock_v429.bin` | 741 chunks, ~280 s, `0x9D=1`, `0x9E=1` | `0x40 09` = `04 1c` |

Also: polling `0x40 09` over BLE every 0.2 s during an SPP flash to catch a
short "trial boot" of the new image — the BLE link is silent during OTA, then
`04 1c`; no `04 1d` ever seen.

What is known about the OTA path (static): `0x9B` writes the payload to a
staged flash area via `0x1020A34` (range check `0x1060000..0x07EC010B` ->
staged base >= `0x01060000`); `0x9C` flushes and verifies the flash CRC
(`0x10209A8`, event `0x608`, reply `0x9D [1]`); after `0x92` the OTA thread
(`0x1013D26`..) sends `0x9E [1]`, sets `[0x20A3C] = 0xAAAA`, persists the
settings block (`0x10253C0` -> flash `0x10FF000`), calls `0x10252E0` (first
check: `[0x207C9] == 1`, else returns early), then `0x1016F88` (WDT unlock +
`[0xFAA80]` -> watchdog reset). At boot `0x101FA40` -> `0x101BA70` writes
`[0x20A3C] = 0xBBBB`. No reader of the `0xAAAA` marker exists in this image, so
the boot switch (if any) lives in the bootloader / another image, or is keyed
on a field not yet identified.

Outcome: **the firmware-patch route is blocked**; the device stays on the
original 4.28 (fully functional). The chosen working path is the USB-CDC
console flag (`#20001`), verified live 2026-12-27 via
`niimbot unlock --port COM4 --console-port COM5` (reply `#20001:1*38#`) and
`niimbot image ... --console-port COM5` (flag line sent before the job, print
complete).
