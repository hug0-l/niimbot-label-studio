import re, sys, zipfile

# Extract URLs and API paths from a text dump and from the APK's entries.
pat_url = re.compile(r'(https?|wss?)://[^\s"\'<>\\]+')
pat_path = re.compile(r'/[a-zA-Z][a-zA-Z0-9_\-]*(?:/[a-zA-Z0-9_{}\-\.]+)+')

def dump(text, label):
    print('##', label)
    seen = set()
    for line in text.splitlines():
        for m in pat_url.finditer(line):
            u = m.group(0)
            if u not in seen:
                seen.add(u); print('URL ', u)
    for line in text.splitlines():
        for m in pat_path.finditer(line):
            p = m.group(0)
            if p not in seen and not p.startswith('//'):
                seen.add(p); print('PATH', p)

if __name__ == '__main__':
    if sys.argv[1] == 'apk':
        z = zipfile.ZipFile(sys.argv[2])
        for i in z.infolist():
            if i.file_size > 5_000_000: continue
            if i.filename.endswith(('.so', '.png', '.jpg', '.ttf', '.gif', '.webp', '.mp4', '.json')) and 'json' not in i.filename:
                continue
            try: d = z.read(i.filename)
            except Exception: continue
            try: text = d.decode('utf-8')
            except Exception: text = d.decode('latin1')
            hits = [u for u in pat_url.findall(text)] if False else []
            if pat_url.search(text):
                print('## entry', i.filename)
                seen = set()
                for m in pat_url.finditer(text):
                    u = m.group(0)
                    if u not in seen:
                        seen.add(u); print('URL ', u)
    else:
        text = open(sys.argv[2], encoding='utf-8', errors='replace').read()
        dump(text, sys.argv[2])
