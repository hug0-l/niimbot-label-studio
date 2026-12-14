import struct, sys

def parse_dynsyms(path):
    d = open(path, 'rb').read()
    assert d[:4] == b'\x7fELF'
    is64 = d[4] == 2
    le = d[5] == 1
    e = '<' if le else '>'
    # program headers
    if is64:
        e_phoff, = struct.unpack_from(e+'Q', d, 0x20)
        e_phentsize, e_phnum = struct.unpack_from(e+'HH', d, 0x36)
    else:
        e_phoff, = struct.unpack_from(e+'I', d, 0x1c)
        e_phentsize, e_phnum = struct.unpack_from(e+'HH', d, 0x2a)
    segs = []
    for i in range(e_phnum):
        off = e_phoff + i*e_phentsize
        if is64:
            p_type, p_flags, p_offset, p_vaddr, p_paddr, p_filesz, p_memsz, p_align = struct.unpack_from(e+'IIQQQQQQ', d, off)
        else:
            p_type, p_offset, p_vaddr, p_paddr, p_filesz, p_memsz, p_flags, p_align = struct.unpack_from(e+'IIIIIIII', d, off)
        segs.append((p_type, p_offset, p_vaddr, p_filesz))
    def v2o(addr):
        for t, o, v, sz in segs:
            if t == 1 and v <= addr < v+sz:  # PT_LOAD
                return o + (addr - v)
        return addr
    dyn = [s for s in segs if s[0] == 2]  # PT_DYNAMIC
    if not dyn:
        return []
    _, off, _, size = dyn[0]
    tags = {}
    for i in range(size // (16 if is64 else 8)):
        if is64:
            tag, val = struct.unpack_from(e+'qQ', d, off+i*16)
        else:
            tag, val = struct.unpack_from(e+'iI', d, off+i*8)
        if tag == 0:
            break
        tags.setdefault(tag, []).append(val)
    symtab = v2o(tags[6][0])
    strtab = v2o(tags[5][0])
    # number of symbols from DT_HASH (nchain) or GNU_HASH
    nsyms = None
    if 4 in tags:
        h = v2o(tags[4][0])
        nbucket, nchain = struct.unpack_from(e+'II', d, h)
        nsyms = nchain
    elif 0x6ffffef5 in tags:
        h = v2o(tags[0x6ffffef5][0])
        nbuckets, symoffset, bloom_size, bloom_shift = struct.unpack_from(e+'IIII', d, h)
        buckets_off = h + 16 + bloom_size * (8 if is64 else 4)
        # find max bucket
        maxb = 0
        for i in range(nbuckets):
            b, = struct.unpack_from(e+'I', d, buckets_off + 4*i)
            maxb = max(maxb, b)
        # chain entries follow buckets
        chain_off = buckets_off + 4*nbuckets
        idx = maxb
        while idx != 0:
            val, = struct.unpack_from(e+'I', d, chain_off + 4*(idx - symoffset))
            if val == 0:
                nsyms = idx + 1
                break
            idx = val
    if nsyms is None:
        nsyms = 20000
    out = []
    for i in range(nsyms):
        o = symtab + i*(24 if is64 else 16)
        if is64:
            st_name, st_info, st_other, st_shndx, st_value, st_size = struct.unpack_from(e+'IBBHQQ', d, o)
        else:
            st_name, st_value, st_size, st_info, st_other, st_shndx = struct.unpack_from(e+'IIIBBH', d, o)
        if st_name == 0:
            continue
        end = d.find(b'\0', strtab+st_name)
        name = d[strtab+st_name:end].decode('latin1', 'replace')
        out.append((st_info >> 4, st_info & 0xf, st_shndx, name))
    return out

if __name__ == '__main__':
    path = sys.argv[1]
    mode = sys.argv[2] if len(sys.argv) > 2 else 'all'
    for bind, typ, shndx, name in parse_dynsyms(path):
        if mode == 'export' and (bind != 1 or shndx == 0):
            continue
        if mode == 'import' and shndx != 0:
            continue
        print(f'bind={bind} type={typ} shndx={shndx} {name}')
