#!/usr/bin/env python3
"""Generate the built-in label template set.

Each template is written as <id>.json next to this script, plus index.json with
category / use case / tags metadata so the editor gallery can sort and filter.
Run:  python build_templates.py
"""
from __future__ import annotations

import json
from pathlib import Path

OUT = Path(__file__).resolve().parent


def text(x, y, w, h, t, fs, align="left"):
    return dict(type="text", x_mm=x, y_mm=y, w_mm=w, h_mm=h, text=t,
                font_size_mm=fs, align=align)


def qr(x, y, w, h, d, ec="M"):
    return dict(type="qr", x_mm=x, y_mm=y, w_mm=w, h_mm=h, data=d, ec=ec)


def bc(x, y, w, h, d, sym="code128"):
    return dict(type="barcode", x_mm=x, y_mm=y, w_mm=w, h_mm=h, sym=sym, data=d)


def dm(x, y, w, h, d):
    return dict(type="datamatrix", x_mm=x, y_mm=y, w_mm=w, h_mm=h, data=d)


def img(x, y, w, h, path):
    return dict(type="image", x_mm=x, y_mm=y, w_mm=w, h_mm=h, path=path)


def T(tid, cat, use, tags, w, h, dpi, values, elements):
    return dict(id=tid, category=cat, usecase=use, tags=tags,
                document=dict(version=1, width_mm=w, height_mm=h, dpi=dpi,
                              values=values, elements=elements))


# D11 Pro: 12 mm wide, 300 dpi. Wider labels: 30 mm, 203 dpi.
TEMPLATES = [
    # -- retail ------------------------------------------------------------
    T("retail-price-simple", "retail", "price tag", ["text", "qr", "price"],
      12, 10, 300, {"name": "有機鮮奶 936ml", "price": "$89", "code": "4710201000123"},
      [text(0.3, 0.2, 11.4, 2.0, "{name}", 1.6, "center"),
       text(0.3, 2.3, 11.4, 3.6, "{price}", 3.4, "center"),
       qr(3.4, 6.2, 5.2, 3.6, "{code}")]),
    T("retail-price-barcode", "retail", "price tag", ["text", "barcode"],
      12, 10, 300, {"name": "咖啡豆 250g", "price": "$350", "sku": "NIIM-0001"},
      [text(0.3, 0.2, 11.4, 2.0, "{name}", 1.6, "center"),
       text(0.3, 2.3, 11.4, 3.4, "{price}", 3.2, "center"),
       bc(0.6, 6.2, 10.8, 3.4, "{sku}")]),
    T("retail-product-qr", "retail", "product", ["text", "qr"],
      12, 10, 300, {"name": "陶瓷馬克杯", "code": "NIIM-CUP-001"},
      [text(0.3, 0.2, 11.4, 2.0, "{name}", 1.7, "center"),
       qr(1.6, 2.6, 8.8, 7.0, "{code}")]),
    T("retail-jewelry", "retail", "jewelry tag", ["text", "qr", "price"],
      12, 10, 300, {"item": "18K 金項鍊", "price": "$12,800", "code": "JY-0007"},
      [text(0.3, 0.2, 11.4, 2.0, "{item}", 1.6, "center"),
       text(0.3, 2.2, 11.4, 2.8, "{price}", 2.6, "center"),
       qr(3.4, 5.2, 5.2, 4.6, "{code}", "L")]),
    T("retail-discount", "retail", "discount tag", ["text", "barcode", "price"],
      30, 20, 203, {"title": "限時特價", "price": "$199", "was": "原價 $299", "sku": "4712345678901"},
      [text(1, 0.8, 28, 4, "{title}", 3.0, "center"),
       text(1, 5.2, 28, 7, "{price}", 6.5, "center"),
       text(1, 12.4, 28, 2.4, "{was}", 2.0, "center"),
       bc(3, 15.2, 24, 3.8, "{sku}")]),
    T("retail-shelf-bin", "retail", "shelf label", ["text", "barcode"],
      30, 20, 203, {"bin": "A-03-12"},
      [text(1, 2, 28, 8, "{bin}", 7, "center"),
       bc(2, 11, 26, 7, "{bin}")]),

    # -- logistics ---------------------------------------------------------
    T("logistics-address", "logistics", "shipping address", ["text", "qr"],
      30, 20, 203, {"name": "王小明", "line1": "台北市大安區復興南路一段 100 號 5 樓",
                    "line2": "02-2700-0000", "city": "106 Taipei",
                    "url": "https://maps.example.com/25.03,121.54"},
      [text(1, 1, 20, 4, "{name}", 3.2),
       text(1, 5.5, 20, 8, "{line1}\n{line2}\n{city}", 2.2),
       qr(22, 10, 7, 7, "{url}", "L")]),
    T("logistics-shipping-qr", "logistics", "parcel", ["text", "qr"],
      30, 20, 203, {"order": "TW-20261214-0042", "carrier": "黑貓宅急便", "url": "https://t.example.com/t/TW0042"},
      [text(1, 1, 28, 3, "{order}", 2.6, "center"),
       text(1, 4.4, 28, 2.6, "{carrier}", 2.2, "center"),
       qr(7.5, 8, 15, 10, "{url}", "M")]),
    T("logistics-parcel-dm", "logistics", "parcel", ["text", "datamatrix", "barcode"],
      30, 20, 203, {"tracking": "1Z999AA10123456784", "route": "TPE-TXG"},
      [text(1, 1, 28, 3, "{tracking}", 2.4, "center"),
       dm(2, 5, 10, 10, "{tracking}"),
       bc(14, 6, 14, 6, "{tracking}"),
       text(1, 16, 28, 3, "{route}", 2.4, "center")]),
    T("logistics-return", "logistics", "return label", ["text", "qr"],
      30, 10, 203, {"company": "Example 公司", "addr": "台北市信義區 5 段 7 號", "code": "RMA-0042"},
      [text(1, 0.8, 19, 3, "{company}", 2.6),
       text(1, 4, 19, 5, "{addr}", 2.0),
       qr(22, 1.5, 7, 7, "{code}", "L")]),

    # -- asset / industrial ------------------------------------------------
    T("asset-qr-dm", "asset", "asset tag", ["text", "qr", "datamatrix"],
      30, 20, 203, {"asset": "ASSET-0042", "serial": "SN-2026-0042", "owner": "MIS",
                    "url": "https://assets.example.com/42"},
      [text(1, 0.8, 28, 4, "{asset}", 3.4, "center"),
       qr(2, 6, 9, 9, "{url}"),
       dm(12.5, 6, 9, 9, "{serial}"),
       text(22.5, 6, 7, 3, "{serial}", 2.0),
       text(22.5, 10, 7, 3, "{owner}", 2.0)]),
    T("asset-equipment", "asset", "equipment", ["text", "barcode"],
      30, 20, 203, {"name": "空壓機 A1", "model": "GA-75", "code": "EQ-A1-001"},
      [text(1, 1, 28, 4, "{name}", 3.2, "center"),
       text(1, 5.5, 28, 3, "{model}", 2.4, "center"),
       bc(3, 10, 24, 8, "{code}")]),
    T("asset-warranty", "asset", "warranty", ["text", "qr"],
      30, 12, 203, {"product": "無線吸塵器", "date": "2026-12-14", "serial": "VC-7781"},
      [text(1, 0.8, 20, 3, "{product}", 2.6),
       text(1, 4.2, 20, 3, "購買日 {date}", 2.0),
       text(1, 7.6, 20, 3, "{serial}", 2.0),
       qr(22, 2, 7, 8, "{serial}", "L")]),
    T("asset-inventory", "asset", "inventory", ["text", "datamatrix"],
      30, 20, 203, {"item": "M4x12 螺絲", "bin": "B-07", "qty": "500", "code": "SKU-M4-12"},
      [text(1, 1, 20, 4, "{item}", 3.0),
       text(1, 5.5, 20, 3, "庫位 {bin}", 2.4),
       text(1, 9, 20, 3, "數量 {qty}", 2.4),
       dm(22, 6, 7, 7, "{code}")]),

    # -- cable -------------------------------------------------------------
    T("cable-patch", "cable", "cable label", ["text"],
      12, 10, 300, {"cable": "PATCH-12-A", "from": "SW1 Gi1/0/12", "to": "PC-042"},
      [text(0.3, 0.6, 11.4, 3.6, "{cable}", 2.6, "center"),
       text(0.3, 4.6, 11.4, 4.2, "{from}\n{to}", 1.5, "center")]),
    T("cable-panel", "cable", "patch panel", ["text", "barcode"],
      30, 10, 203, {"port": "Gi1/0/12", "peer": "PC-042"},
      [text(1, 0.8, 28, 4, "{port}", 3.6, "center"),
       text(1, 5, 28, 2.6, "{peer}", 2.0, "center"),
       bc(6, 7.4, 18, 2.2, "{port}")]),

    # -- pharmacy / medical ------------------------------------------------
    T("pharmacy-dose", "pharmacy", "medicine", ["text", "qr"],
      30, 12, 203, {"drug": "安普諾維膜衣錠 150mg", "dose": "每日一次，每次一錠", "code": "4712345678901"},
      [text(1, 0.8, 19, 4, "{drug}", 2.6),
       text(1, 5.5, 19, 4, "{dose}", 2.0),
       qr(21.5, 1.5, 8, 8, "{code}")]),
    T("pharmacy-specimen", "pharmacy", "specimen", ["text", "qr", "datamatrix"],
      30, 12, 203, {"patient": "王小明", "test": "CBC", "code": "SP-20261214-001"},
      [text(1, 0.8, 18, 3.2, "{patient}", 2.6),
       text(1, 4.2, 18, 3.2, "{test}", 2.4),
       qr(20, 1, 7, 7, "{code}"),
       dm(20.8, 7.6, 4, 4, "{code}")]),
    T("pharmacy-vial", "pharmacy", "vial", ["text", "qr", "date"],
      12, 10, 300, {"drug": "Amlodipine", "dose": "5mg", "date": "2026-12-14", "code": "AM5-001"},
      [text(0.3, 0.2, 11.4, 2, "{drug}", 1.7, "center"),
       text(0.3, 2.2, 11.4, 2, "{dose}", 1.8, "center"),
       text(0.3, 4.2, 11.4, 1.8, "{date}", 1.5, "center"),
       qr(3.6, 6.2, 4.8, 3.6, "{code}", "L")]),

    # -- food --------------------------------------------------------------
    T("food-prep", "food", "prep label", ["text", "qr", "date"],
      30, 20, 203, {"item": "生菜沙拉", "made": "2026-12-14", "expiry": "2026-12-16", "code": "FP-0042"},
      [text(1, 1, 28, 4, "{item}", 3.2, "center"),
       text(1, 6, 28, 3, "製作 {made}", 2.4, "center"),
       text(1, 9.5, 28, 3, "有效 {expiry}", 2.4, "center"),
       qr(10, 13, 6, 6, "{code}")]),
    T("food-allergen", "food", "allergen", ["text"],
      30, 12, 203, {"item": "巧克力蛋糕", "allergens": "含牛奶、蛋、小麥、大豆"},
      [text(1, 0.8, 28, 3.2, "{item}", 2.8, "center"),
       text(1, 4.6, 28, 5, "{allergens}", 2.2, "center")]),

    # -- office / event ----------------------------------------------------
    T("office-name-badge", "office", "name badge", ["text", "qr"],
      30, 20, 203, {"name": "王小明", "title": "軟體工程師", "org": "Example Corp",
                    "vcard": "https://example.com/people/wang"},
      [text(2, 2, 18, 5, "{name}", 4),
       text(2, 7.5, 18, 3, "{title}", 2.4),
       text(2, 11, 18, 3, "{org}", 2.4),
       qr(21, 6, 7, 7, "{vcard}", "L")]),
    T("office-meeting-tent", "office", "meeting tent", ["text"],
      30, 20, 203, {"name": "王小明", "dept": "研發部"},
      [text(1, 4, 28, 8, "{name}", 6, "center"),
       text(1, 13, 28, 4, "{dept}", 2.6, "center")]),

    # -- codes -------------------------------------------------------------
    T("codes-qr-only", "codes", "QR only", ["qr"],
      12, 10, 300, {"code": "https://example.com/42"},
      [qr(1.4, 1.4, 9.2, 7.2, "{code}")]),
    T("codes-barcode-only", "codes", "barcode only", ["barcode"],
      30, 10, 203, {"code": "NIIM-0001"},
      [bc(2, 2, 26, 6, "{code}")]),
    T("codes-datamatrix-only", "codes", "Data Matrix only", ["datamatrix"],
      12, 10, 300, {"code": "DM-0042"},
      [dm(2, 2, 8, 6, "{code}")]),
    T("codes-multi", "codes", "multi code", ["qr", "barcode", "datamatrix"],
      30, 20, 203, {"code": "NIIM-MULTI-001"},
      [text(1, 0.8, 28, 3, "{code}", 2.4, "center"),
       qr(2, 5, 8, 8, "{code}"),
       bc(12, 6, 16, 5, "{code}"),
       dm(13, 12, 6, 6, "{code}")]),
    T("codes-serial-batch", "codes", "serial batch", ["text", "qr", "date"],
      12, 10, 300, {"serial": "SN-000123", "date": "2026-12-14"},
      [text(0.3, 0.4, 11.4, 3.2, "{serial}", 2.4, "center"),
       text(0.3, 3.8, 11.4, 2.2, "{date}", 1.6, "center"),
       qr(3.2, 6.0, 5.6, 3.6, "{serial}")]),
]

CATEGORIES = [
    ("retail", "Retail", "零售"),
    ("logistics", "Logistics", "物流"),
    ("asset", "Assets & inventory", "資產與庫存"),
    ("cable", "Cables & network", "線材與網路"),
    ("pharmacy", "Pharmacy & medical", "醫藥"),
    ("food", "Food", "食品"),
    ("office", "Office & events", "辦公與活動"),
    ("codes", "Codes only", "純條碼"),
]


def main() -> None:
    index = {"version": 1,
             "categories": [{"id": c, "name": {"en": e, "zh-TW": z}} for c, e, z in CATEGORIES],
             "templates": []}
    for t in TEMPLATES:
        doc = t["document"]
        (OUT / f"{t['id']}.json").write_text(
            json.dumps(doc, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
        index["templates"].append({
            "id": t["id"], "category": t["category"], "usecase": t["usecase"],
            "tags": t["tags"], "file": f"{t['id']}.json",
            "width_mm": doc["width_mm"], "height_mm": doc["height_mm"],
            "dpi": doc["dpi"], "elementCount": len(doc["elements"]),
        })
    (OUT / "index.json").write_text(
        json.dumps(index, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(f"wrote {len(TEMPLATES)} templates + index.json to {OUT}")


if __name__ == "__main__":
    main()
