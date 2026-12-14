#!/usr/bin/env python3
"""Search binary files for ASCII strings matching a regex; print file, offset, string.

Usage:
  python search.py <regex> <file-or-glob> [<file-or-glob> ...] [--min N] [--max N] [--context N]

Examples:
  python search.py "uuid|characteristic" libs/lib/arm64-v8a/*.so
  python search.py "checksum|crc" libs/lib/arm64-v8a/libapp.so --context 60
"""
import re, sys, glob, os, argparse

ap = argparse.ArgumentParser()
ap.add_argument('pattern')
ap.add_argument('files', nargs='+')
ap.add_argument('--min', type=int, default=4)
ap.add_argument('--max', type=int, default=300, help='max hits per file')
ap.add_argument('--context', type=int, default=0, help='also print raw context bytes around hit')
args = ap.parse_args()

rx = re.compile(args.pattern.encode())
paths = []
for f in args.files:
    paths.extend(sorted(glob.glob(f)))

for p in paths:
    if not os.path.isfile(p):
        continue
    d = open(p, 'rb').read()
    seen = set()
    n = 0
    for m in re.finditer(rb'[ -~]{%d,}' % args.min, d):
        s = m.group(0)
        if not rx.search(s):
            continue
        key = s[:300]
        if key in seen:
            continue
        seen.add(key)
        print('%s %#x %r' % (p, m.start(), s[:400].decode('latin1')))
        if args.context:
            a = max(0, m.start() - args.context)
            b = min(len(d), m.end() + args.context)
            chunk = d[a:b]
            txt = ''.join(chr(c) if 32 <= c < 127 else '.' for c in chunk)
            print('    ctx: %s' % txt)
        n += 1
        if n >= args.max:
            print('... (%s truncated at %d hits)' % (p, args.max))
            break
