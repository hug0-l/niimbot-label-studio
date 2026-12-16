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


def T(tid, cat, use, tags, w, h, dpi, values, elements, rotation=None):
    doc = dict(version=1, width_mm=w, height_mm=h, dpi=dpi,
               values=values, elements=elements)
    if rotation:
        doc["print_rotation"] = rotation
    return dict(id=tid, category=cat, usecase=use, tags=tags, document=doc)


# D11 Pro 40 x 12 mm set: physical landscape canvas (length on x, 12 mm
# printable width on y), 300 dpi, rotated 90 degrees for the print head.
LABEL_40X12 = [
    T("d11-40x12-name-badge", "d11-40x12", "name badge", ["text", "qr", "office"],
      40, 12, 300,
      {"name": "王小明", "title": "產品經理", "org": "星禾科技",
       "vcard": "https://example.com/u/wang"},
      [text(1.2, 1.0, 26, 4.6, "{name}", 3.4),
       text(1.2, 5.8, 26, 2.6, "{title}", 2.0),
       text(1.2, 8.4, 26, 2.4, "{org}", 1.8),
       qr(30.4, 1.4, 9.2, 9.2, "{vcard}", "L")], rotation=90),
    T("d11-40x12-name-tag", "d11-40x12", "visitor badge", ["text", "qr", "office"],
      40, 12, 300,
      {"name": "訪客 林小姐", "host": "接待：陳小姐", "org": "星禾科技",
       "code": "VIS-20261217-01"},
      [text(1.2, 1.0, 26, 4.6, "{name}", 3.4),
       text(1.2, 5.8, 26, 2.6, "{host}", 1.9),
       text(1.2, 8.4, 26, 2.4, "{org}", 1.8),
       qr(30.4, 1.4, 9.2, 9.2, "{code}", "M")], rotation=90),
    T("d11-40x12-cable-patch", "d11-40x12", "cable label", ["text", "qr", "cable"],
      40, 12, 300,
      {"cable": "PATCH-12-A", "from": "SW1 Gi1/0/12", "to": "PC-042", "vlan": "20"},
      [text(1.4, 1.6, 26, 4.0, "{cable}", 2.8),
       text(1.4, 5.6, 26, 2.4, "{from} 到 {to}", 1.8),
       text(1.4, 8.2, 26, 2.2, "VLAN {vlan}", 1.7),
       qr(31.0, 1.5, 8.8, 8.8, "{cable}", "M")], rotation=90),
    T("d11-40x12-cable-port", "d11-40x12", "patch panel", ["text", "qr", "cable"],
      40, 12, 300,
      {"port": "Gi1/0/12", "device": "SW1-Core", "peer": "PC-042",
       "url": "https://net.example.com/p/12"},
      [text(1.2, 1.0, 19, 4.4, "{port}", 3.2),
       text(1.2, 5.6, 19, 2.6, "{device}", 1.9),
       text(1.2, 8.2, 19, 2.4, "接到 {peer}", 1.7),
       qr(30.4, 1.4, 9.2, 9.2, "{url}", "L")], rotation=90),
    T("d11-40x12-asset-tag", "d11-40x12", "asset tag", ["text", "qr", "asset"],
      40, 12, 300,
      {"asset": "ASSET-0042", "serial": "SN-2026-0042", "owner": "MIS",
       "url": "https://assets.example.com/42"},
      [text(1.2, 0.9, 24, 3.4, "{asset}", 2.8),
       text(1.2, 4.5, 24, 2.6, "S/N {serial}", 1.8),
       text(1.2, 7.2, 24, 2.6, "保管 {owner}", 1.8),
       qr(30.4, 1.4, 9.2, 9.2, "{url}", "L")], rotation=90),
    T("d11-40x12-asset-warranty", "d11-40x12", "warranty", ["text", "qr", "asset"],
      40, 12, 300,
      {"product": "無線吸塵器", "bought": "2026-12-14", "serial": "VC-7781",
       "url": "https://warranty.example.com/VC-7781"},
      [text(1.2, 0.9, 24, 3.4, "{product}", 2.6),
       text(1.2, 4.5, 24, 2.4, "購買 {bought}", 1.8),
       text(1.2, 7.1, 24, 2.4, "序號 {serial}", 1.8),
       qr(30.4, 1.4, 9.2, 9.2, "{url}", "L")], rotation=90),
    T("d11-40x12-inventory-bin", "d11-40x12", "bin label", ["text", "datamatrix", "asset"],
      40, 12, 300,
      {"item": "M4x12 螺絲", "bin": "B-07", "qty": "500 支", "sku": "SKU-M4-12"},
      [text(1.2, 1.0, 24, 3.4, "{item}", 2.6),
       text(1.2, 4.6, 24, 2.6, "儲位 {bin}", 1.9),
       text(1.2, 7.3, 24, 2.4, "數量 {qty}", 1.8),
       dm(32.2, 2.2, 7.6, 7.6, "{sku}")], rotation=90),
    T("d11-40x12-storage-box", "d11-40x12", "storage box", ["text", "qr", "asset"],
      40, 12, 300,
      {"box": "A-03-12", "content": "露營用具", "note": "帳篷、睡袋", "code": "BOX-A03-12"},
      [text(1.2, 1.0, 24, 4.2, "{box}", 3.2),
       text(1.2, 5.4, 24, 2.6, "{content}", 2.0),
       text(1.2, 8.0, 24, 2.4, "{note}", 1.7),
       qr(30.4, 1.4, 9.2, 9.2, "{code}", "M")], rotation=90),
    T("d11-40x12-food-prep", "d11-40x12", "prep label", ["text", "qr", "food"],
      40, 12, 300,
      {"item": "生菜沙拉", "made": "2026-12-14", "expiry": "2026-12-16", "code": "FP-0042"},
      [text(1.2, 0.9, 24, 3.4, "{item}", 2.7),
       text(1.2, 4.5, 24, 2.4, "製作 {made}", 1.8),
       text(1.2, 7.1, 24, 2.4, "有效 {expiry}", 1.8),
       qr(30.4, 1.4, 9.2, 9.2, "{code}", "M")], rotation=90),
    T("d11-40x12-food-spice-jar", "d11-40x12", "spice jar", ["text", "food", "date"],
      40, 12, 300,
      {"spice": "黑胡椒粒", "opened": "2026-12-14", "best": "2027-12-14",
       "note": "開封後請密封，置於陰涼處"},
      [text(1.2, 1.0, 37.6, 4.0, "{spice}", 3.0, "center"),
       text(1.2, 5.3, 37.6, 2.4, "開封 {opened} · 賞味 {best}", 1.8, "center"),
       text(1.2, 7.9, 37.6, 2.4, "{note}", 1.7, "center")], rotation=90),
    T("d11-40x12-food-allergen", "d11-40x12", "allergen", ["text", "qr", "food"],
      40, 12, 300,
      {"item": "花生醬", "allergens": "花生、堅果", "batch": "2026-12-14", "code": "AL-0042"},
      [text(1.2, 0.9, 24, 3.4, "{item}", 2.6),
       text(1.2, 4.5, 24, 2.6, "過敏原：{allergens}", 1.8),
       text(1.2, 7.2, 24, 2.4, "批次 {batch}", 1.7),
       qr(30.4, 1.4, 9.2, 9.2, "{code}", "M")], rotation=90),
    T("d11-40x12-pharmacy-dose", "d11-40x12", "medicine", ["text", "qr", "pharmacy"],
      40, 12, 300,
      {"drug": "脈優錠 5mg", "dose": "每日 1 次，每次 1 粒", "note": "飯後服用", "code": "RX-AM5-001"},
      [text(1.2, 0.9, 24, 3.4, "{drug}", 2.6),
       text(1.2, 4.5, 24, 2.6, "{dose}", 1.8),
       text(1.2, 7.2, 24, 2.4, "{note}", 1.8),
       qr(30.4, 1.4, 9.2, 9.2, "{code}", "M")], rotation=90),
    T("d11-40x12-pharmacy-specimen", "d11-40x12", "specimen", ["text", "qr", "pharmacy"],
      40, 12, 300,
      {"patient": "王小明", "test": "血液常規 CBC", "collected": "2026-12-14",
       "code": "SP-20261214-001"},
      [text(1.2, 0.9, 24, 3.4, "{patient}", 2.8),
       text(1.2, 4.5, 24, 2.6, "{test}", 2.0),
       text(1.2, 7.2, 24, 2.4, "採集 {collected}", 1.7),
       qr(30.4, 1.4, 9.2, 9.2, "{code}", "L")], rotation=90),
    T("d11-40x12-retail-price", "d11-40x12", "price tag", ["text", "barcode", "retail"],
      40, 12, 300,
      {"name": "冷萃咖啡 400ml", "price": "$89", "was": "原價 $110", "sku": "N-0001"},
      [text(1.2, 0.7, 37.6, 2.8, "{name}", 2.0, "center"),
       text(1.2, 3.7, 15, 4.8, "{price}", 4.2),
       text(1.2, 8.5, 15, 2.2, "{was}", 1.4),
       bc(18.0, 4.2, 20, 4.6, "{sku}")], rotation=90),
    T("d11-40x12-retail-product", "d11-40x12", "product tag", ["text", "qr", "price", "retail"],
      40, 12, 300,
      {"name": "手工餅乾 250g", "price": "$350", "sku": "NIIM-0001",
       "code": "https://shop.example.com/p/NIIM-0001"},
      [text(1.2, 0.9, 24, 3.4, "{name}", 2.2),
       text(1.2, 4.3, 24, 4.4, "{price}", 3.4),
       text(1.2, 8.7, 24, 2.2, "{sku}", 1.5),
       qr(30.4, 1.4, 9.2, 9.2, "{code}", "L")], rotation=90),
    T("d11-40x12-logistics-parcel", "d11-40x12", "parcel label", ["text", "qr", "logistics"],
      40, 12, 300,
      {"order": "TW-20261214-0042", "route": "TPE 到 KHH", "carrier": "宅配通",
       "code": "https://t.example.com/TW0042"},
      [text(1.2, 0.9, 24, 3.4, "{order}", 2.2),
       text(1.2, 4.5, 24, 2.6, "{route}", 1.9),
       text(1.2, 7.2, 24, 2.4, "{carrier}", 1.8),
       qr(30.4, 1.4, 9.2, 9.2, "{code}", "L")], rotation=90),
    T("d11-40x12-codes-barcode", "d11-40x12", "barcode label", ["barcode", "codes"],
      40, 12, 300,
      {"code": "NIIM-40x12-001"},
      [bc(2.5, 1.8, 35, 5.8, "{code}"),
       text(2.5, 8.2, 35, 2.2, "{code}", 1.8, "center")], rotation=90),
    T("d11-40x12-codes-qr", "d11-40x12", "QR label", ["qr", "codes"],
      40, 12, 300,
      {"title": "掃我看菜單", "caption": "台中店 · 2F",
       "url": "https://menu.example.com/taichung"},
      [qr(1.4, 1.4, 9.2, 9.2, "{url}", "L"),
       text(12.4, 1.4, 26, 3.6, "{title}", 2.8),
       text(12.4, 5.4, 26, 2.6, "{caption}", 1.9),
       text(12.4, 8.2, 26, 2.2, "掃描 QR 看更多", 1.6)], rotation=90),
    T("d11-40x12-codes-serial", "d11-40x12", "serial label", ["text", "qr", "codes"],
      40, 12, 300,
      {"serial": "SN-000123", "date": "2026-12-14",
       "code": "https://example.com/s/SN-000123"},
      [text(1.2, 1.0, 24, 4.2, "{serial}", 3.0),
       text(1.2, 5.6, 24, 2.4, "製造 {date}", 1.8),
       text(1.2, 8.2, 24, 2.2, "NIIMBOT", 1.5),
       qr(30.4, 1.4, 9.2, 9.2, "{code}", "L")], rotation=90),
]

TEMPLATES = LABEL_40X12 + [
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
    ("d11-40x12", "D11 Pro 40 × 12", "D11 Pro 40 × 12 標籤組"),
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
