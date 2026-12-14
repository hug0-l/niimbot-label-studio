import re,sys
p=sys.argv[1]; out=sys.argv[2]
d=open(p,'rb').read()
s=re.findall(rb'[ -~]{3,}',d)
with open(out,'w',encoding='utf-8',errors='replace') as f:
    for x in s: f.write(x.decode('latin1')+'\n')
print(len(s))
