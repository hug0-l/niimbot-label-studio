"""Extract URL / host / endpoint evidence from app_strings.txt (ASCII strings of libapp.so).

Usage: python extract_urls.py <app_strings.txt> [--context N]
Outputs a markdown-ish listing grouped by category.
"""
import re
import sys
import collections

path = sys.argv[1]
ctx = 3
if "--context" in sys.argv:
    ctx = int(sys.argv[sys.argv.index("--context") + 1])

lines = open(path, encoding="utf-8", errors="replace").read().splitlines()

url_pat = re.compile(r"(https?|wss?)://[^\s\"'<>)\]]+", re.I)
host_pat = re.compile(
    r"(?<![\w./-])((?:[a-z0-9-]+\.)+(?:com|cn|net|io|org|dev|saas|cloud|top|xyz|co)(?::\d+)?)",
    re.I,
)

urls = collections.Counter()
hosts = collections.Counter()
for l in lines:
    for m in url_pat.finditer(l):
        urls[m.group(0)] += 1
    for m in host_pat.finditer(l):
        hosts[m.group(1)] += 1

print("== URLs ==")
for u, c in sorted(urls.items()):
    print(f"{c:3d}  {u}")

print()
print("== bare hosts ==")
for h, c in sorted(hosts.items()):
    print(f"{c:3d}  {h}")

print()
print("== lines matching selected keywords ==")
kws = [
    "mqtt", "broker", "graphql", "websocket", "api.", "oss", "token",
    "login", "ble", "bluetooth", "hid", "usb", "serial", "encrypt", "sign",
    "nety", "dio",
]
for l in lines:
    ll = l.lower()
    if any(k in ll for k in kws):
        print(l[:400])
