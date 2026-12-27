"""Every interface string app.rs passes through tr() (and the menu / rail / tool strings translated inside helpers),
one per line, \n escaped. Usage: python3 -I extract.py app.rs > strings.txt"""
import os, re, sys
base = os.path.dirname(os.path.abspath(sys.argv[1]))
s = open(sys.argv[1]).read()
head = s[:s.index('#[cfg(test)]\nmod tests')] + open(os.path.join(base, 'nesting.rs')).read()
S = r'"((?:[^"\\]|\\.)*)"'
keys = []
keys += [m.group(1) for m in re.finditer(r'(?<![A-Za-z0-9_])tr\(' + S + r'\)', head)]
keys += [m.group(1) for m in re.finditer(r'item\(ui, &mut cmd, ' + S, head)]
for m in re.finditer(r'item\(ui, &mut cmd, "[^"]*", "[^"]*", ' + S + ', ' + S, head):
    keys += [m.group(1), m.group(2)]
for m in re.finditer(r'tr\(if [^{]*\{ ' + S + r' \} else \{ ' + S + r' \}\)', head):
    keys += [m.group(1), m.group(2)]
for m in re.finditer(r'item\(ui, &mut cmd, if [^{]*\{ ' + S + r' \} else \{ ' + S + r' \}', head):
    keys += [m.group(1), m.group(2)]
tools = re.search(r'pub const TOOLS: &\[ToolDef\] = &\[(.*?)\n\];', head, re.S).group(1)
keys += [m.group(1) for m in re.finditer(r'(?:name|hint): ' + S, tools)]
nav = re.search(r'const NAV_MODES: \[\(&str, &str\); 3\] = \[(.*?)\];', head, re.S).group(1)
keys += [m.group(1) for m in re.finditer(S, nav)]
for m in re.finditer(r'section\(ui, ' + S + r'\)', head):
    keys.append(m.group(1))
for m in re.finditer(r'tr\(if [^{]*\{\s*' + S + r'\s*\} else \{\s*' + S + r'\s*\}\)', head, re.S):
    keys += [m.group(1), m.group(2)]
m = re.search(r'const TOUR: \[\(&str, &str\); \d+\] = \[(.*?)\];', head, re.S)
keys += [k.group(1) for k in re.finditer(S, m.group(1))]
for const in ['ORIGINS', 'TRAVEL', 'START_FROM', 'LOOKS']:
    m = re.search(const + r': \[&str; \d+\] = \[(.*?)\];', head, re.S)
    keys += [k.group(1) for k in re.finditer(S, m.group(1))]
m = re.search(r'pub const TOPICS: &\[guide::Topic\] = &\[(.*?)\n\];', head, re.S)
ts = [k.group(1) for k in re.finditer(S, m.group(1))]
keys += [t for i, t in enumerate(ts) if i % 3 < 2]  # question, answer (not the command)
m = re.search(r'fn mode_name\(m: Mode\) -> &.static str \{(.*?)\n\}', head, re.S)
keys += [k.group(1) for k in re.finditer(S, m.group(1))]
raster = open(os.path.join(base, '..', '..', 'gburn-core', 'src', 'raster.rs')).read()
m = re.search(r'pub const ALL: \[\(Dither, &.static str\); \d+\] = \[(.*?)\];', raster, re.S)
keys += [k.group(1) for k in re.finditer(S, m.group(1))]
look = open(os.path.join(base, 'look.rs')).read()
keys += [k.group(1) for k in re.finditer(r'name: ' + S, look)]
keys += ["Scale X / Y", "Bulge X / Y", "Trapezoid X / Y", "× size", "+ sides bow out", "+ wider top / taller right", "Cuts", "Properties", "Laser"]
# messages: every text in a `status =`, `alert =`, `error =` statement, an Err(…) or a hint constant, `{x}` as `{}`
def statement(src, i):
    depth, j, q = 0, i, False
    while j < len(src):
        c = src[j]
        if q:
            if c == '\\': j += 1
            elif c == '"': q = False
        elif c == '"': q = True
        elif c in '([{': depth += 1
        elif c in ')]}':
            depth -= 1
            if depth < 0: break
        elif c == ';' and depth == 0: break
        j += 1
    return src[i:j]
msgs = []
for f in ['app.rs', 'nesting.rs', 'laser.rs', 'ruida_link.rs', 'galvo_link.rs', 'k40_link.rs', 'm1_link.rs']:
    src = open(os.path.join(base, f)).read()
    src = src[:src.index('#[cfg(test)]\nmod')] if '#[cfg(test)]\nmod' in src else src
    if f == 'app.rs':
        a, b = src.find('fn script_check'), src.find('fn remember_file')
        src = src[:a] + src[b:] if 0 < a < b else src
    src = re.sub(r'(?m)^\s*//.*$', '', src)
    for m in re.finditer(r'(?:\.(?:status|alert|error)|self\.error\)) = |\bErr\(|\.fail\(|with_advice\(|const [A-Z_0-9]+: &str = |fn job_problems.*?\{|fn state_text', src):
        st = statement(src, m.end())
        if m.group(0).startswith('fn '):
            st = src[m.end():src.index('\n    }\n', m.end())]
        msgs += re.findall(S, st)
core = open(os.path.join(base, '..', '..', 'gburn-core', 'src', 'lib.rs')).read()
msgs += [m for f in ['pub fn import_bytes', 'pub fn from_json'] for m in re.findall(S, core[core.index(f):core.index('\n    }\n', core.index(f))])]
for k in msgs:
    k = re.sub(r'\\\n\s*', '', k).replace('\\u{201c}', '\u201c').replace('\\u{201d}', '\u201d')
    k = re.sub(r'\{[a-z_0-9]*(?::[^}]*)?\}', '{}', k.replace('{{', '\0').replace('}}', '\1')).replace('\0', '{').replace('\1', '}')
    words = re.sub(r'\{\}', '', k)
    if len(re.findall(r'[A-Za-z]{2,}', words)) >= 2 or re.fullmatch(r'[A-Z][a-z]{2,}', words.strip()):
        keys.append(k.strip('; '))
# words shown through a variable (lists of labels, if … else …): kept by hand
keys += [l.rstrip('\n') for l in open(os.path.join(base, '..', 'lang-tools', 'extra.txt')) if l.strip()]
seen, out = set(), []
for k in keys:
    k = k.replace('\\"', '"').replace('\\\\', '\\')
    if k in seen or not re.search(r'[A-Za-z]', k):
        continue
    seen.add(k)
    out.append(k.replace('\n', '\\n'))
print('\n'.join(out))
