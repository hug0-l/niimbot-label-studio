#!/usr/bin/env python3
"""Pull official NIIMBOT firmware for every model reachable via the public
firmware-check endpoint (download + validate only; this tool NEVER flashes).

How the cloud lookup works (see analysis/firmware_cloud_pull.md):

  * The app posts {machineName, firmVersion} to
    POST https://print.niimbot.com/api/firmware/machineCascadeDetail with
    headers  Content-Type: application/json  and  niimbot-user-agent: <UA>.
    Only *older* versions that have an upgrade path return a `data.url`
    (e.g. B1 6.25 -> 6.28; B1 5.24 -> no data).
  * Version numbers are discovered on the public mirror
    https://fw.niim.blue/stable/<model>/ (directory listing of *.bin), then
    the cloud API is probed from newest to oldest; for each version `a.bb`
    the `a.(bb-1)` candidate is also tried (the "one notch lower" variant).
  * The returned URL lives on oss-print.niimbot.com or
    jc-print.oss-cn-hangzhou.aliyuncs.com; the image is saved to
    local/firmware/<hardwareName>_<version>.bin with a .bin.txt sidecar and
    classified into cloud_manifest.json.

Image classification (classify_image):
  * "0x18" container: 0x1c-byte header + payload (+ optional trailing
    section). Header: sig 0x18, u32 payload_len, u32 payload CRC32,
    u32 extra_len, u32 extra_crc32, u16 version, u16 model, u32 header CRC32
    (over 0x00..0x17 with bytes 1..3 zeroed).
  * "raw": flat image; the first words usually are a Cortex-M vector table
    (SP, Reset, NMI, HardFault ...) -> base guess 0x08000000 / 0x00000000,
    or a Thumb veneer `ldr rX,[pc]; bx rX` (D11-family app image at
    0x01010000), or "other".

Usage:
  python analysis/lab/pull_all_firmware.py                  # all models, download
  python analysis/lab/pull_all_firmware.py --only B1 D11_H  # subset
  python analysis/lab/pull_all_firmware.py --no-download    # metadata only
  python analysis/lab/pull_all_firmware.py --offline        # re-classify local files, no network
  python analysis/lab/pull_all_firmware.py --refresh        # re-download existing files
"""
from __future__ import annotations

import argparse
import gzip
import hashlib
import json
import re
import struct
import time
import urllib.parse
import urllib.request
import zlib
from pathlib import Path

API_URL = "https://print.niimbot.com/api/firmware/machineCascadeDetail"
USER_AGENT = "AppVersionName/999.0.0"
FW_BASE = "https://fw.niim.blue"
ROOT = Path(__file__).resolve().parents[2]
OUT_DIR = ROOT / "local" / "firmware"
MANIFEST = "cloud_manifest.json"


# --------------------------------------------------------------------------- HTTP

def http_get(url: str, timeout: int = 25) -> bytes:
    req = urllib.request.Request(
        url,
        headers={"niimbot-user-agent": USER_AGENT, "Accept-Encoding": "gzip"},
    )
    with urllib.request.urlopen(req, timeout=timeout) as response:
        raw = response.read()
    if raw[:2] == b"\x1f\x8b":
        raw = gzip.decompress(raw)
    return raw


def fetch_metadata(machine: str, version: str, api: str = API_URL, timeout: int = 20) -> dict:
    body = json.dumps({"machineName": machine, "firmVersion": version}).encode()
    req = urllib.request.Request(
        api, data=body, method="POST",
        headers={"Content-Type": "application/json", "niimbot-user-agent": USER_AGENT},
    )
    try:
        with urllib.request.urlopen(req, timeout=timeout) as response:
            payload = json.load(response)
    except Exception as exc:  # network / JSON error -> treat as "no data"
        return {"error": str(exc)}
    return payload.get("data") or {}


def list_model_dirs(base_url: str = FW_BASE + "/stable") -> list[str]:
    html = http_get(base_url + "/").decode("utf-8", "replace")
    out = []
    for href in re.findall(r'href="([^"]+)"', html):
        if href.endswith("/") and not href.startswith(("?", "http", "/", "..")):
            out.append(urllib.parse.unquote(href.rstrip("/")))
    return sorted(set(out))


def list_versions(model_dir: str, base_url: str = FW_BASE + "/stable") -> list[str]:
    url = base_url + "/" + urllib.parse.quote(model_dir, safe="") + "/"
    try:
        html = http_get(url).decode("utf-8", "replace")
    except Exception:
        return []
    vers = []
    for href in re.findall(r'href="([^"]+\.bin)"', html):
        m = re.search(r"(\d+\.\d+)$", urllib.parse.unquote(href)[:-4])
        if m:
            vers.append(m.group(1))
    return sorted(set(vers), key=lambda v: tuple(int(x) for x in v.split(".")), reverse=True)


def version_candidates(versions: list[str]) -> list[str]:
    """Each version plus the `minor-1` variant (the API needs a from-version
    that still has an upgrade path; e.g. B1 6.25 works, 6.28 does not)."""
    out: list[str] = []
    for v in versions:
        a, b = v.split(".")
        for cand in (v, f"{a}.{int(b) - 1:02d}" if int(b) > 0 else None):
            if cand and cand not in out:
                out.append(cand)
    return out


# ----------------------------------------------------------------------- classify

def classify_image(blob: bytes) -> dict:
    """Classify a firmware blob without raising for non-0x18 images."""
    info: dict = {"size": len(blob), "sha256": hashlib.sha256(blob).hexdigest()[:16],
                  "md5_16": hashlib.md5(blob).hexdigest()[:8].upper()}
    if len(blob) >= 0x1C and blob[0] == 0x18:
        length, payload_crc, extra_len, extra_crc = struct.unpack_from("<IIII", blob, 4)
        version, model, header_crc = struct.unpack_from("<HHI", blob, 0x14)
        head = bytearray(blob[:24])
        head[1:4] = b"\0\0\0"
        header_ok = (zlib.crc32(bytes(head)) & 0xFFFFFFFF) == header_crc
        payload = blob[0x1C:0x1C + length]
        payload_ok = len(payload) == length and (zlib.crc32(payload) & 0xFFFFFFFF) == payload_crc
        extra = blob[0x1C + length:]
        extra_ok = None
        if extra_len:
            extra_ok = (len(extra) == extra_len and
                        (zlib.crc32(extra) & 0xFFFFFFFF) == extra_crc)
        info.update({
            "format": "0x18",
            "ok": bool(header_ok and payload_ok and (extra_ok is not False)),
            "header_crc_ok": header_ok,
            "payload_crc_ok": payload_ok,
            "version_u16": version,
            "version": f"{version // 100}.{version % 100:02d}",
            "model": model,
            "model_hex": f"0x{model:04x}",
            "payload_len": length,
            "extra_len": extra_len,
            "extra_crc": f"0x{extra_crc:08x}",
            "extra_crc_ok": extra_ok,
            "extra_sha256": hashlib.sha256(extra).hexdigest()[:16] if extra else None,
        })
        return info

    # raw image: guess the layout from the first words
    w = struct.unpack_from("<8I", blob, 0) if len(blob) >= 32 else ()
    info.update({"format": "raw", "ok": None, "head_words": [f"0x{x:08x}" for x in w[:4]]})
    if w and 0x20000000 <= w[0] < 0x20060000 and 0x100 <= (w[1] & ~1) < 0x10000000:
        # Cortex-M vector table: SP in SRAM, Reset is a Thumb address in flash
        reset = w[1] & ~1
        if 0x08000000 <= reset < 0x08200000:
            base = 0x08000000
        elif reset < 0x00080000:
            base = 0x00000000
        elif 0x01000000 <= reset < 0x01100000:
            base = 0x01000000
        else:
            base = None
        info.update({"raw_kind": "vector-table", "sp": f"0x{w[0]:08x}",
                     "reset": f"0x{reset:08x}", "base": f"0x{base:08x}" if base is not None else None})
        return info
    # Thumb veneer `ldr rX, [pc, #imm]; bx rX` (49 48 00 47 ...): D11-family
    # app image (no vector table; mapped at 0x01010000 per the D11 23.11 analysis).
    if len(blob) >= 4 and (w[0] & 0xF800) == 0x4800 and ((w[0] >> 16) & 0xFF00) == 0x4700:
        info.update({"raw_kind": "thunk-start", "base": "0x01010000"})
        return info
    info.update({"raw_kind": "other", "base": None})
    return info


# -------------------------------------------------------------------------- pull

def pull_one(m, versions, args, api: str) -> dict:
    cands = version_candidates(versions)[: args.max_tries] if versions else []
    if not cands:
        # no mirror listing: try common "one below" unknown -> skip
        return {"machineName": m, "found": False, "tried": []}
    tried = []
    for v in cands:
        tried.append(v)
        data = fetch_metadata(m, v, api=api)
        time.sleep(args.delay)
        if data.get("url"):
            return {"machineName": m, "from": v, "found": True, "data": data, "tried": tried}
    return {"machineName": m, "found": False, "tried": tried}


def save_image(m: str, fromver: str, data: dict, args) -> dict:
    hw = data.get("hardwareName") or m
    ver = data.get("version") or "unknown"
    url = data["url"]
    rec = {"machineName": m, "from": fromver, "hardwareName": hw, "version": ver, "url": url,
           "md5": data.get("md5"), "description": data.get("description"),
           "isUpdate": data.get("isUpdate")}
    stem = f"{hw}_{ver}"
    path = args.out / f"{stem}.bin"
    if args.no_download:
        print(f"{m:12} from {fromver:6} -> {hw:10} {ver:8} (metadata only)", flush=True)
        return rec
    if path.exists() and not args.refresh:
        blob = path.read_bytes()
    else:
        blob = http_get(url, timeout=40)
        path.write_bytes(blob)
    info = classify_image(blob)
    (args.out / f"{stem}.bin.txt").write_text(
        f"Version: {ver}\nHardware: {hw}\nDescription: {data.get('description', '')}\n"
        f"URL: {url}\nMD5: {data.get('md5', '')}\nfromVersion: {fromver}\n",
        encoding="utf-8",
    )
    rec.update({"validate": info, "saved": str(path)})
    print(f"{m:12} from {fromver:6} -> {hw:10} {ver:8} {info['size']:7} {info['format']:4} "
          f"{info.get('raw_kind', '') or ''} {'OK' if info.get('ok') else ''}", flush=True)
    return rec


def merge_manifest(path: Path, records: list[dict]) -> list[dict]:
    prev: list[dict] = []
    if path.exists():
        try:
            prev = json.loads(path.read_text(encoding="utf-8"))
        except Exception:
            prev = []
    merged: dict[str, dict] = {}
    for r in prev if isinstance(prev, list) else []:
        merged[r.get("machineName") or r.get("hardwareName")] = r
    for r in records:
        key = r.get("machineName") or r.get("hardwareName")
        old = merged.get(key, {})
        if r.get("found") is False and old.get("found"):
            continue  # keep a previous hit
        if r.get("validate") is None and old.get("validate"):
            # metadata-only run: keep the local classification of the earlier download
            for keep in ("validate", "saved"):
                if keep not in r and keep in old:
                    r[keep] = old[keep]
        merged[key] = r
    out = sorted(merged.values(), key=lambda r: (r.get("machineName") or "").lower())
    path.write_text(json.dumps(out, ensure_ascii=False, indent=2), encoding="utf-8")
    return out


def offline_table(out_dir: Path) -> list[tuple[str, dict]]:
    """Re-classify every local/firmware/*.bin without touching the network."""
    seen = {}
    rows = []
    for p in sorted(out_dir.glob("*.bin")):
        if "rfid_unlock" in p.name:
            continue
        info = classify_image(p.read_bytes())
        rows.append((p.name, info))
        seen.setdefault(info["sha256"], []).append(p.name)
    print(f"{'file':28} {'size':>8} {'format':4} {'version':7} {'model':6} kind/base")
    for name, i in rows:
        print(f"{name:28} {i['size']:>8} {i['format']:4} {i.get('version', '-'):7} "
              f"{i.get('model_hex', '-'):6} {i.get('raw_kind', '') or ''} {i.get('base', '') or ''}")
    print("\nidentical files (same sha256):")
    for sha, names in seen.items():
        if len(names) > 1:
            print(f"  {sha}: {', '.join(names)}")
    return rows


def refresh_manifest(out_dir: Path, rows: list[tuple[str, dict]]) -> int:
    """Update validate/saved in cloud_manifest.json from the local files (no network)."""
    path = out_dir / MANIFEST
    if not path.exists():
        return 0
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except Exception:
        return 0
    by_file = {name: info for name, info in rows}
    n = 0
    for rec in data:
        hw, ver = rec.get("hardwareName"), rec.get("version")
        name = f"{hw}_{ver}.bin" if hw and ver else None
        if name and name in by_file:
            rec["validate"] = by_file[name]
            rec["saved"] = str(out_dir / name)
            rec.setdefault("found", True)
            n += 1
    path.write_text(json.dumps(data, ensure_ascii=False, indent=2), encoding="utf-8")
    return n


# ------------------------------------------------------------------------- main

def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--only", nargs="*", help="model dir names to probe (default: all on fw.niim.blue)")
    ap.add_argument("--out", type=Path, default=OUT_DIR, help="output directory (default local/firmware)")
    ap.add_argument("--api", default=API_URL, help="firmware-check endpoint")
    ap.add_argument("--base-url", default=FW_BASE + "/stable", help="version listing base")
    ap.add_argument("--no-download", action="store_true", help="metadata only, save nothing")
    ap.add_argument("--refresh", action="store_true", help="re-download files that already exist")
    ap.add_argument("--offline", action="store_true", help="re-classify local files, no network")
    ap.add_argument("--max-tries", type=int, default=24, help="max from-version candidates per model")
    ap.add_argument("--delay", type=float, default=0.25, help="seconds between API calls")
    args = ap.parse_args()

    if args.offline:
        rows = offline_table(args.out)
        n = refresh_manifest(args.out, rows)
        print(f"\nmanifest refreshed from local files: {n} record(s)")
        return

    args.out.mkdir(parents=True, exist_ok=True)
    dirs = list_model_dirs(args.base_url)
    if args.only:
        dirs = [d for d in dirs if d in set(args.only)] or list(args.only)

    results: list[dict] = []
    for m in dirs:
        versions = list_versions(m, args.base_url)
        hit = pull_one(m, versions, args, args.api)
        if not hit.get("found"):
            print(f"{m:12} not found (tried {hit['tried']})", flush=True)
            results.append({"machineName": m, "found": False, "tried": hit["tried"]})
            continue
        rec = save_image(m, hit["from"], hit["data"], args)
        rec["found"] = True
        results.append(rec)

    manifest = merge_manifest(args.out / MANIFEST, results)
    print(f"manifest: {args.out / MANIFEST} ({len(manifest)} entries)")


if __name__ == "__main__":
    main()
