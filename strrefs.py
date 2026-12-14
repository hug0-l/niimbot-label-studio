import sys, struct
from capstone import Cs, CS_ARCH_ARM64, CS_MODE_ARM

path = sys.argv[1]
start = int(sys.argv[2], 0)
size = int(sys.argv[3], 0)
d = open(path, 'rb').read()
md = Cs(CS_ARCH_ARM64, CS_MODE_ARM)
insns = list(md.disasm(d[start:start+size], start))
# track adrp reg -> page
pages = {}
for ins in insns:
    ops = ins.op_str
    if ins.mnemonic == 'adrp':
        reg = ops.split(',')[0].strip()
        imm = int(ops.split('#')[1], 0)
        pages[reg] = imm
    elif ins.mnemonic == 'add' and '#' in ops:
        parts = [p.strip() for p in ops.split(',')]
        if len(parts) >= 3 and parts[0] in pages and parts[1] == parts[0]:
            off = int(parts[2].lstrip('#'), 0)
            addr = pages[parts[0]] + off
            if 0 <= addr < len(d):
                end = d.find(b'\0', addr)
                s = d[addr:end]
                if s and all(32 <= c < 127 for c in s):
                    print(f'{ins.address:#08x} {parts[0]} -> {addr:#08x} {s.decode()!r}')
