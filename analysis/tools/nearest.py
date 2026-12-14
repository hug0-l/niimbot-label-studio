import sys
import lief
b = lief.parse(sys.argv[1])
targets = [int(x, 0) for x in sys.argv[2:]]
syms = []
for i in range(len(b.exported_symbols)):
    s = b.exported_symbols[i]
    if s.value and s.size:
        syms.append((s.value, s.value + s.size, s.name))
syms.sort()
for t in targets:
    best = None
    for a, e, n in syms:
        if a <= t < e:
            best = (a, e, n)
            break
    print(hex(t), '->', best if best else 'no containing symbol')
