import re,sys,os,collections
p=sys.argv[1]
d=open(p,'rb').read()
print('size',len(d))
s=re.findall(rb'[ -~]{4,}',d)
print('ascii strings',len(s))
kw=[b'niimbot',b'Printer',b'printer',b'BLE',b'Ble',b'ble',b'Packet',b'packet',b'protocol',b'Protocol',b'Label',b'label',b'service_uuid',b'UUID',b'uuid',b'0x']
if len(sys.argv)>2:
    kw=[w.encode() for w in sys.argv[2].split(',')]
hits=[x for x in s if any(k in x for k in kw)]
print('hits',len(hits))
out=set()
for x in hits:
    t=x.decode('latin1')
    out.add(t)
for t in sorted(out)[:400]:
    print(repr(t[:200]))
