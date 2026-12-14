#!/usr/bin/env python3
"""Browse and download NIIMBOT's public template library (read-only).

Endpoints documented by the NIIMBOT community wiki (printers.niim.blue):
  GET  /api/industryTemplate/sizes
  POST /api/industryTemplate/categories   {languageCode,width,height,limit,page}
  POST /api/industryTemplate/page         {languageCode,width,height,limit,page}

The downloaded templates are NIIMBOT content: they are saved under the
git-ignored app/templates/ for personal use only. Do not commit them.

Examples:
  python cloud_templates.py sizes
  python cloud_templates.py categories
  python cloud_templates.py list --width 50 --height 30 --model 10039 --name black
  python cloud_templates.py download --width 50 --height 30 --model 10039 --limit 5
"""
from __future__ import annotations

import argparse
import gzip
import json
import re
import sys
import time
import urllib.request
from pathlib import Path

BASE = "https://print.niimbot.com/api"
HEADERS = {
    "niimbot-user-agent": "AppVersionName/999.0.0",
    "Content-Type": "application/json",
}
DEFAULT_OUT = Path(__file__).resolve().parent.parent.parent / "app" / "templates" / "cloud"


def get(path: str) -> dict:
    req = urllib.request.Request(BASE + path, headers=HEADERS)
    with urllib.request.urlopen(req, timeout=25) as resp:
        return json.load(resp)


def post(path: str, body: dict) -> dict:
    data = json.dumps(body).encode()
    req = urllib.request.Request(BASE + path, data=data, headers=HEADERS, method="POST")
    with urllib.request.urlopen(req, timeout=25) as resp:
        return json.load(resp)


def fetch_page(width: float, height: float, page: int, limit: int) -> dict:
    return post("/industryTemplate/page", {
        "languageCode": "en", "width": width, "height": height,
        "limit": limit, "page": page,
    }).get("data") or {}


def models_of(template: dict) -> list[str]:
    ids = template.get("machineIdList")
    if isinstance(ids, list) and ids:
        return [str(i) for i in ids]
    profile = template.get("profile") or {}
    return [m.strip() for m in str(profile.get("machineId", "")).split(",") if m.strip()]


def matches(template: dict, model: str | None, name: str | None) -> bool:
    if model and model not in models_of(template):
        return False
    if name and name.lower() not in str(template.get("name", "")).lower():
        return False
    return True


def iter_templates(width: float, height: float, total: int,
                   model: str | None, name: str | None):
    """Yield up to `total` matching templates, paging the API."""
    per_page = 50
    seen = 0
    page = 1
    got = 0
    while got < total:
        data = fetch_page(width, height, page, per_page)
        items = data.get("list") or []
        if not items:
            return
        for template in items:
            seen += 1
            if not matches(template, model, name):
                continue
            got += 1
            yield template
            if got >= total:
                return
        if seen >= int(data.get("total") or 0):
            return
        page += 1
        time.sleep(0.3)


def pull(out: Path) -> None:
    """One-off pull of the public metadata NIIMBOT serves (no telemetry)."""
    out.mkdir(parents=True, exist_ok=True)

    def save(name: str, payload) -> None:
        path = out / name
        path.write_text(json.dumps(payload, ensure_ascii=False, indent=2), encoding="utf-8")
        print(f"saved {path}")

    def fetch_json(url: str):
        req = urllib.request.Request(url, headers={"niimbot-user-agent": HEADERS["niimbot-user-agent"]})
        with urllib.request.urlopen(req, timeout=25) as resp:
            raw = resp.read()
        if raw[:2] == b"\x1f\x8b":  # some OSS objects are gzip even without Accept-Encoding
            raw = gzip.decompress(raw)
        return json.loads(raw.decode("utf-8"))

    save("template-sizes.json", get("/industryTemplate/sizes"))
    save("template-categories.json", post("/industryTemplate/categories", {
        "languageCode": "en", "width": 50, "height": 30, "limit": 10, "page": 1,
    }))

    for name, url in [
        ("hardware-list.json", BASE + "/hardware/list"),
        ("devices.json", "https://oss-print.niimbot.com/public_resources/static_resources/devices.json"),
    ]:
        try:
            save(name, fetch_json(url))
        except Exception as err:  # noqa: BLE001 - best effort pull
            print(f"skip {name}: {err}")

    for code in ("en", "zh_Hant", "zh-tw", "zh-Hant", "zh_TW"):
        url = ("https://oss-print.niimbot.com/public_resources/static_resources/"
               f"languagePack/{code}.json")
        try:
            save(f"lang-{code}.json", fetch_json(url))
        except Exception as err:  # noqa: BLE001
            print(f"skip lang {code}: {err}")

    try:
        categories = get("/labels/tube/categories")
        save("tube-categories.json", categories)
        materials = []
        for group in categories.get("data") or []:
            for item in (group.get("children") or []) if isinstance(group, dict) else []:
                code = item.get("consumableMaterial") or item.get("code")
                if code is not None:
                    materials.append(str(code))
        for code in dict.fromkeys(materials):
            try:
                save(f"tube-spec-{code}.json",
                     get(f"/labels/tube/spec-list?consumableCode={code}"))
            except Exception as err:  # noqa: BLE001
                print(f"skip tube {code}: {err}")
    except Exception as err:  # noqa: BLE001
        print(f"skip tube categories: {err}")


def safe_name(template: dict) -> str:
    raw = f"{template.get('id')}_{template.get('name') or 'template'}"
    return re.sub(r"[^A-Za-z0-9._-]+", "_", raw)[:80].strip("_")


def describe(template: dict) -> str:
    size = f"{template.get('width')}x{template.get('height')}mm"
    dpi = template.get("paccuracyName")
    return (f"{template.get('id'):>10}  {str(template.get('name'))[:28]:<28} "
            f"{size:<12} {dpi or '?':>4}dpi  "
            f"{(template.get('elements') or []).__len__():>2} el  "
            f"models:{len(models_of(template))}")


def main() -> None:
    ap = argparse.ArgumentParser(description="NIIMBOT public template library browser")
    sub = ap.add_subparsers(dest="cmd", required=True)

    sub.add_parser("sizes", help="list printer series and label sizes")
    sub.add_parser("categories", help="list template categories")
    pull_cmd = sub.add_parser("pull", help="one-off pull of public metadata")
    pull_cmd.add_argument("--out", type=Path,
                          default=Path(__file__).resolve().parent.parent.parent / "local" / "cloud")

    for name in ("list", "download"):
        p = sub.add_parser(name, help=f"{name} templates")
        p.add_argument("--width", type=float, default=50)
        p.add_argument("--height", type=float, default=30)
        p.add_argument("--limit", type=int, default=10)
        p.add_argument("--model", help="printer model id, e.g. 10039 = D11 Pro")
        p.add_argument("--name", help="name substring filter")
        if name == "download":
            p.add_argument("--out", type=Path, default=DEFAULT_OUT)

    args = ap.parse_args()

    if args.cmd == "sizes":
        for series in (get("/industryTemplate/sizes").get("data") or []):
            sizes = ", ".join(f"{s['width']}x{s['height']}"
                              for s in series.get("sizes") or [])
            print(f"{series.get('seriesName')}: {sizes}")
        return

    if args.cmd == "pull":
        pull(args.out)
        return

    if args.cmd == "categories":
        def walk(nodes, depth=0):
            for node in nodes:
                print("  " * depth + str(node.get("name")))
                walk(node.get("childrens") or [], depth + 1)
        walk((post("/industryTemplate/categories", {
            "languageCode": "en", "width": 50, "height": 30, "limit": 10, "page": 1,
        }).get("data") or []))
        return

    if args.cmd == "list":
        for template in iter_templates(args.width, args.height, args.limit,
                                       args.model, args.name):
            print(describe(template))
        return

    out = args.out
    out.mkdir(parents=True, exist_ok=True)
    saved = 0
    for template in iter_templates(args.width, args.height, args.limit,
                                   args.model, args.name):
        path = out / f"{safe_name(template)}.json"
        path.write_text(json.dumps(template, ensure_ascii=False, indent=2), encoding="utf-8")
        saved += 1
        print(f"saved {path}")
    print(f"{saved} templates -> {out} (local only, do not commit)")


if __name__ == "__main__":
    try:
        main()
    except urllib.error.URLError as err:
        sys.exit(f"network error: {err}")
