# Cloud firmware pull — method, endpoint, list (2026-12-26)

Formalized tool: `analysis/lab/pull_all_firmware.py` (download + validate only;
it never flashes). Images and the manifest live in `local/firmware/`
(git-ignored): `<hardwareName>_<version>.bin`, a `.bin.txt` sidecar
(Version/Hardware/Description/URL/MD5/fromVersion) and `cloud_manifest.json`
(one record per queried `machineName`, incl. the not-found ones).

## 1. How the lookup works

The official app checks for a firmware update with a single public request:

```http
POST https://print.niimbot.com/api/firmware/machineCascadeDetail HTTP/1.1
Content-Type: application/json
niimbot-user-agent: AppVersionName/999.0.0

{"machineName": "<model>", "firmVersion": "<current version>"}
```

The response `data` carries `hardwareName`, `version`, `url`, `md5`,
`description`, `isUpdate`, … The `url` lives on `oss-print.niimbot.com` or
`jc-print.oss-cn-hangzhou.aliyuncs.com`; the download is a plain GET with the
same `niimbot-user-agent` header. The `md5` field is not a real file MD5 (for
D11 Pro it equals the whole-file CRC32 `49C96124`); do not use it as a hash.

Key behaviour discovered while pulling every model:

* The API only answers with a `url` when `firmVersion` is a version that
  still has an **upgrade path** to the current release. Passing the latest
  version usually returns no `data.url` (e.g. B1 `6.28` → nothing, `6.25` →
  `6.28`).
* Therefore the version numbers are discovered from the public mirror
  directory listing `https://fw.niim.blue/stable/<model>/` (`*.bin` file
  names), the list is sorted newest → oldest, and for each version `a.bb` the
  `a.(bb-1)` candidate is also tried (the "one notch lower" variant; bumping
  only the minor part). The probe stops at the first version that returns a
  URL; at most 24 candidates per model.
* Model directory names on the mirror are the same `machineName`s the API
  uses (`B1`, `B21-L2B`, `Hi-NB-D11`, …). Some models are only reachable
  through a variant name (e.g. `B21S` is not listed; `B21S-C2B` is).
* A second firmware host exists (`https://print.jc-test.cn/api/firmware/...`,
  staging) but was not needed for the 37 found models.

## 2. Results (41 machineName entries: 37 found + 4 not found)

`from` = the `firmVersion` that made the API return a URL; `size` = bytes.

| machineName | hardwareName | version | from | size | format |
|---|---|---|---|---|---|
| A20 | - | - | - | - | **not found** |
| A63 | A63 | 7.07 | 7.06 | 113556 | raw/vector-table |
| B1 | B1 | 6.28 | 6.25 | 136112 | raw/thunk-start |
| B1 Pro | B1 Pro | 2.18 | 2.17 | 329704 | 0x18 |
| B16 | B16 | 5.13 | 5.12 | 48712 | raw/vector-table |
| B18 | B18 | 3.54 | 3.53 | 88208 | raw/thunk-start |
| B2 Pro | B2 Pro | 2.13 | 2.11 | 276432 | 0x18 + extra 56272 |
| B203 | B203 | 6.10 | 6.09 | 137380 | raw/vector-table |
| B21 | B21 | 1.31 | 1.30 | 143076 | raw/vector-table |
| B21-C2B | B21-C2B | 40.39 | 40.36 | 118608 | raw/vector-table |
| B21-L2B | B21-L2B | 3.03 | 3.02 | 141580 | raw/vector-table |
| B21_Pro | B21_Pro | 3.13 | 3.12 | 121588 | 0x18 |
| B21S | - | - | - | - | **not found** |
| B21S-C2B | B21S-C2B | 40.39 | 40.36 | 118608 | raw/vector-table |
| B31 | B31 | 2.27 | 2.26 | 130160 | 0x18 |
| B32 | B32 | 7.07 | 7.06 | 113556 | raw/vector-table |
| B3S | B3S | 35.19 | 35.18 | 102740 | raw/vector-table |
| B3S_P | B3S_P | 3.15 | 3.13 | 216604 | 0x18 + extra 56272 |
| B4 | B4 | 1.21 | 1.20 | 296840 | 0x18 + extra 56272 |
| C1 | C1 | 3.18 | 3.12 | 122760 | 0x18 |
| D101 | D101 | 9.09 | 9.08 | 103252 | raw/thunk-start |
| D11 | D11 | 23.11 | 23.10 | 98876 | raw/thunk-start |
| D110 | D110 | 13.15 | 13.14 | 96792 | raw/thunk-start |
| D110_M | D110_M | 4.31 | 4.30 | 116544 | 0x18 |
| D11_H | D11_H | 4.28 | 4.27 | 148008 | 0x18 |
| Fust | - | - | - | - | **not found** |
| H1 | H1 | 3.13 | 3.12 | 100360 | raw/thunk-start |
| H1S | H1S | 3.13 | 3.12 | 100360 | raw/thunk-start |
| Hi-NB-D11 | Hi-NB-D11 | 12.18 | 12.17 | 50416 | raw/vector-table |
| K2 | K2 | 1.16 | 1.15 | 136516 | 0x18 |
| K3 | K3 | 5.07 | 5.04 | 268304 | 0x18 |
| K3_W | K3_W | 5.07 | 5.04 | 268304 | 0x18 |
| M2_H | M2_H | 1.54 | 1.50 | 238564 | 0x18 |
| M3 | M3 | 1.29 | 1.26 | 263220 | 0x18 |
| MP3K | MP3K | 4.10 | 4.09 | 262368 | 0x18 |
| MP3K_W | MP3K_W | 3.24 | 3.18 | 268108 | 0x18 |
| N1 | N1 | 5.11 | 5.10 | 94576 | raw/thunk-start |
| P18 | P18 | 2.15 | 2.14 | 237894 | raw/other |
| P1S | P1S | 2.15 | 2.10 | 237894 | raw/other |
| S6 | - | - | - | - | **not found** |
| Z401 | Z401 | 7.07 | 7.06 | 113556 | raw/vector-table |

Notes:

* **Missing 4** (`A20`, `B21S`, `Fust`, `S6`): no working version candidate
  reached a URL. `B21S` is covered by `B21S-C2B`; `A20`/`Fust`/`S6` are not
  on the mirror's stable listing (or the API has no upgrade path for any
  mirrored version). Not retried with other version shapes.
* `D11_H 4.28` is byte-identical to the earlier `D11_Pro_4.28.bin` (same
  sha256; the cloud serves one D11_H/D11_Pro family image).
* `D11 23.11` is the same image as the pre-existing `local/firmware/D11_23.11.bin`
  used in `d11_23.11_vs_d11pro_4.28.md`.

### Identical files (same sha256)

| sha256 (first 16) | files |
|---|---|
| `a33c77aa2024217e` | `A63_7.07.bin`, `B32_7.07.bin`, `Z401_7.07.bin` |
| `d5c6e036b07d6307` | `B21-C2B_40.39.bin`, `B21S-C2B_40.39.bin` |
| `0c27177c295a315e` | `D11_H_4.28.bin`, `D11_Pro_4.28.bin` |
| `3f40e6c2f7bdcc68` | `H1_3.13.bin`, `H1S_3.13.bin` |
| `35c00d550f5e3dd1` | `K3_5.07.bin`, `K3_W_5.07.bin` |
| `41e399ba93b41996` | `P18_2.15.bin`, `P1S_2.15.bin` |

The tail section shared by `B2 Pro_2.13`, `B3S_P_3.15` and `B4_1.21`
(`extra`, 56272 bytes, sha256 `ebe2845e964088b2…`) is identical as well.

## 3. Format classes

| class | count | models |
|---|---|---|
| `0x18` container (13 plain + 3 with an extra trailing section) | 16 (+ D11_Pro copy of D11_H) | B1 Pro, B2 Pro, B21_Pro, B31, B3S_P, B4, C1, D110_M, D11_H, K2, K3, K3_W, M2_H, M3, MP3K, MP3K_W |
| `raw` / vector-table @ `0x08000000` | 9 | A63, B203, B21-C2B, B21-L2B, B21, B21S-C2B, B32, B3S, Z401 |
| `raw` / vector-table @ `0x00000000` | 2 | B16, Hi-NB-D11 |
| `raw` / thunk-start (D11-family app @ `0x01010000`) | 8 | B1, B18, D101, D110, D11, H1, H1S, N1 |
| `raw` / other (ASCII protocol image) | 2 | P18, P1S |

Details and what the headers contain: `analysis/firmware_cloud_survey.md`.

## 4. Reproduce

```powershell
python analysis\lab\pull_all_firmware.py --offline          # re-classify local files, no network
python analysis\lab\pull_all_firmware.py --only B1 D11_H   # probe+download a subset
python analysis\lab\pull_all_firmware.py                   # all models on the mirror (download)
python analysis\lab\pull_all_firmware.py --no-download     # metadata only
python analysis\tools\fw_survey.py                         # static survey (offline)
```

* `--only MODEL…` restricts the probe to those model directory names;
  `--max-tries` caps version candidates per model (default 24), `--delay`
  paces API calls (default 0.25 s), `--refresh` re-downloads existing files.
* Output files are written to `local/firmware/` (git-ignored); the manifest
  keeps not-found records and preserves earlier hits on re-run.
* This is one-off, user-initiated retrieval for interoperability research —
  no telemetry, no background requests, no flashing. Flashing any of these
  images is out of scope of the tool.
