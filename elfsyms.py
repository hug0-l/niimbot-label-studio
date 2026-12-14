import struct, sys

def parse_elf_syms(path):
    d = open(path, 'rb').read()
    assert d[:4] == b'\x7fELF', 'not ELF'
    is64 = d[4] == 2
    le = d[5] == 1
    e = '<' if le else '>'
    if is64:
        e_shoff, = struct.unpack_from(e+'Q', d, 0x28)
        e_shentsize, e_shnum, e_shstrndx = struct.unpack_from(e+'HHH', d, 0x3a)
    else:
        e_shoff, = struct.unpack_from(e+'I', d, 0x20)
        e_shentsize, e_shnum, e_shstrndx = struct.unpack_from(e+'HHH', d, 0x2e)
    secs = []
    for i in range(e_shnum):
        off = e_shoff + i*e_shentsize
        if is64:
            name, typ, flags, addr, offset, size, link, info, align, entsize = struct.unpack_from(e+'IIQQQQIIQQ', d, off)
        else:
            name, typ, flags, addr, offset, size, link, info, align, entsize = struct.unpack_from(e+'IIIIIIIIII', d, off)
        secs.append(dict(name=name, typ=typ, offset=offset, size=size, link=link, entsize=entsize))
    # section header string table
    shstr = secs[e_shstrndx]
    def getstr(tab_off, tab_size, idx):
        end = d.find(b'\0', tab_off+idx)
        return d[tab_off+idx:end].decode('latin1')
    out = []
    for s in secs:
        nm = getstr(shstr['offset'], shstr['size'], s['name'])
        if nm in ('.dynsym', '.symtab'):
            strtab = secs[s['link']]
            n = s['size']//s['entsize'] if s['entsize'] else 0
            for j in range(n):
                off = s['offset'] + j*s['entsize']
                if is64:
                    st_name, st_info, st_other, st_shndx, st_value, st_size = struct.unpack_from(e+'IBBHQQ', d, off)
                else:
                    st_name, st_value, st_size, st_info, st_other, st_shndx = struct.unpack_from(e+'IIIBBH', d, off)
                name = getstr(strtab['offset'], strtab['size'], st_name)
                if not name:
                    continue
                bind = st_info >> 4
                typ = st_info & 0xf
                out.append((nm, bind, typ, st_shndx, name))
    return out

path = sys.argv[1]
mode = sys.argv[2] if len(sys.argv) > 2 else 'all'
syms = parse_elf_syms(path)
seen = set()
for tab, bind, typ, shndx, name in syms:
    if mode == 'export' and (bind != 1 or shndx == 0):  # STB_GLOBAL and defined
        continue
    if mode == 'extern' and shndx != 0:
        continue
    key = (tab, bind, typ, shndx, name)
    if key in seen:
        continue
    seen.add(key)
    print(f'{tab} bind={bind} type={typ} shndx={shndx} {name}')
