import re, sys
p = sys.argv[1]
lo = int(sys.argv[2], 0)
hi = int(sys.argv[3], 0)
d = open(p, 'rb').read()
for m in re.finditer(rb'[ -~]{2,}', d[lo:hi]):
    print(hex(lo + m.start()), repr(m.group().decode('latin1')))
