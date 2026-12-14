import sys
from capstone import Cs, CS_ARCH_ARM64, CS_MODE_ARM

path = sys.argv[1]
start = int(sys.argv[2], 0)
length = int(sys.argv[3], 0)
d = open(path, 'rb').read()
code = d[start:start+length]
md = Cs(CS_ARCH_ARM64, CS_MODE_ARM)
md.detail = True
for ins in md.disasm(code, start):
    print(f'{ins.address:#08x}: {ins.mnemonic}\t{ins.op_str}')
