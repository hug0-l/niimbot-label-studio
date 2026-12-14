"""List every URL in app_strings.txt with its line number, grouped by host."""
import collections
import re
import sys

PATH = (
    sys.argv[1]
    if len(sys.argv) > 1
    else r"C:\Users\hug0-l\AppData\Local\Temp\opencode\nb\app_strings.txt"
)
PAT = re.compile(r"(https?|wss?)://[^\s\"'<>)\]]+", re.I)

by_host = collections.OrderedDict()
with open(PATH, encoding="utf-8", errors="replace") as fh:
    for no, line in enumerate(fh, 1):
        for m in PAT.finditer(line):
            url = m.group(0)
            host = re.sub(r"^\w+://", "", url).split("/")[0].lower()
            by_host.setdefault(host, []).append((no, url))

for host in sorted(by_host):
    rows = by_host[host]
    uniq = sorted({u for _, u in rows})
    for u in uniq:
        first = next(n for n, x in rows if x == u)
        print(f"{host:50s} line {first:6d}  {u}")
