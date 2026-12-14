import sys, struct
import lief
from capstone import Cs, CS_ARCH_ARM64, CS_MODE_ARM

path = sys.argv[1]
start = int(sys.argv[2], 0)
size = int(sys.argv[3], 0)

b = lief.parse(path)
sym_by_addr = {}
for i in range(len(b.exported_symbols)):
    s = b.exported_symbols[i]
    if s.value:
        sym_by_addr.setdefault(s.value, s.name)
rel_by_got = {}
for r in b.relocations:
    if r.has_symbol:
        rel_by_got[r.address] = r.symbol.name

d = open(path, 'rb').read()
code = d[start:start+size]
md = Cs(CS_ARCH_ARM64, CS_MODE_ARM)
for ins in md.disasm(code, start):
    if ins.mnemonic == 'bl':
        target = int(ins.op_str.replace('#', ''), 16)
        name = sym_by_addr.get(target, '')
        if not name:
            # maybe PLT stub: decode got
            if target + 12 <= len(d):
                w1, w2, w3 = struct.unpack_from('<III', d, target)
                if (w1 & 0x9f00001f) == 0x90000010 and (w2 & 0xffc003ff) == 0xf9400211:
                    immlo = (w1 >> 29) & 3
                    immhi = (w1 >> 5) & 0x7ffff
                    imm = (immhi << 2) | immlo
                    if imm & (1 << 20):
                        imm -= 1 << 21
                    page = (target & ~0xfff) + (imm << 12)
                    got = page + ((w2 >> 10) & 0xfff) * 8
                    name = 'PLT:' + str(rel_by_got.get(got))
        print(f'{ins.address:#08x}  bl  {target:#08x}  {name}')
