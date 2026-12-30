"""src/checks.rs 의 검사를 하나씩 따로 띄워 함께 돌린다. 창은 화면에 나오지 않는 데스크톱에만 있다.
    python -X utf8 tests/inner_check.py <빈 폴더> [이름…]"""
import json, os, pathlib, re, subprocess, sys
from concurrent.futures import ThreadPoolExecutor
ROOT = pathlib.Path(__file__).resolve().parent.parent; OUT = pathlib.Path(sys.argv[1]).resolve()
b = subprocess.run(['cargo', 'test', '--no-run', '--message-format=json'], cwd=ROOT, capture_output=True, text=True, encoding='utf8')
if b.returncode: sys.exit(b.stderr[-3000:])
exe = [d['executable'] for d in map(json.loads, b.stdout.splitlines()) if d.get('executable') and d['profile']['test']][-1]
names = sys.argv[2:] or re.findall(r'#\[ignore\] fn (\w+)', (ROOT / 'src/checks.rs').read_text('utf8'))
def one(n):
    d = OUT / n; (d / 'd').mkdir(parents=True); r = subprocess.run([exe, '--exact', f'checks::{n}', '--ignored', '--nocapture'], env=dict(os.environ, FOURFOLDER_DATA=str(d), **({'FOURFOLDER_PICTURES': str(d)} if n == 'nothing_overlaps' else {})), capture_output=True, text=True, encoding='utf8', errors='replace', timeout=60)
    return n, r.returncode == 0 and '1 passed' in r.stdout, ' '.join(l.strip() for l in r.stderr.splitlines() if l.strip() and 'panicked' not in l)
with ThreadPoolExecutor(4) as x: got = list(x.map(one, names))
for n, ok, why in got: print('통과' if ok else '실패', n, '' if ok else why[:400])
bad = sum(not g[1] for g in got); print(f'통과 {len(got) - bad} · 실패 {bad}'); sys.exit(bad > 0)
