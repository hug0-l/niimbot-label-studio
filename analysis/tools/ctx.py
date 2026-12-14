import re,sys
p=sys.argv[1]
pat=sys.argv[2].encode()
ctx=int(sys.argv[3]) if len(sys.argv)>3 else 160
maxn=int(sys.argv[4]) if len(sys.argv)>4 else 40
d=open(p,'rb').read()
i=0;n=0
seen=set()
while True:
    i=d.find(pat,i)
    if i<0: break
    a=max(0,i-ctx); b=min(len(d),i+ctx)
    chunk=d[a:b]
    s=''.join(chr(c) if 32<=c<127 else '.' for c in chunk)
    key=s[ctx-20:ctx+20]
    if key not in seen:
        seen.add(key)
        print(hex(i),'|',s)
        print('-'*100)
        n+=1
        if n>=maxn: break
    i+=1
