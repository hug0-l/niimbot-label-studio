"""Collect every http(s) host referenced in the APK assets, with the files that reference it."""
import collections
import os
import re
import sys

ROOT = (
    sys.argv[1]
    if len(sys.argv) > 1
    else r"C:\Users\hug0-l\AppData\Local\Temp\opencode\nb\xapk\base\apktool\assets"
)
PAT = re.compile(r"https?://([^/\s\"'\\]+)", re.I)
EXT = (".json", ".txt", ".js", ".xml", ".config")

counts = collections.Counter()
where = collections.defaultdict(set)
for dirpath, _dirnames, filenames in os.walk(ROOT):
    for fn in filenames:
        if not fn.lower().endswith(EXT):
            continue
        fp = os.path.join(dirpath, fn)
        try:
            data = open(fp, encoding="utf-8", errors="ignore").read()
        except OSError:
            continue
        for m in PAT.finditer(data):
            host = m.group(1).lower()
            counts[host] += 1
            where[host].add(os.path.basename(fp))

for host, n in sorted(counts.items()):
    print(f"{n:4d}  {host:48s}  {sorted(where[host])[:5]}")
