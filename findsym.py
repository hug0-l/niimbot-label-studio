import sys, glob, os
import lief

query = sys.argv[1]
files = sys.argv[2:] or sorted(glob.glob('libs/lib/arm64-v8a/*.so'))
for f in files:
    try:
        b = lief.parse(f)
    except Exception as ex:
        continue
    if b is None:
        continue
    hits = []
    for i in range(len(b.exported_symbols)):
        s = b.exported_symbols[i]
        if query in s.name:
            hits.append((s.value, s.name))
    if hits:
        print('==', os.path.basename(f))
        for v, n in hits:
            print(f'  {v:#x} {n}')
