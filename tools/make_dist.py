"""쓸 파일만 `dist/<이름>` 에 모은다. 먼저 tools/build.py 를 한다. 그 안의 설정.txt 는 건드리지 않는다."""
import pathlib, shutil, subprocess, sys
R = pathlib.Path(__file__).resolve().parent.parent
if subprocess.run([sys.executable, '-X', 'utf8', R / 'tools/licenses.py', 'check']).returncode: sys.exit(1)
D = R / 'dist' / next(l.split('=', 1)[1].strip() for l in (R / 'release/app.txt').read_text('utf8').splitlines() if l.startswith('name'))
D.mkdir(parents=True, exist_ok=True)
for a, b in [('target/release/FourFolder.exe', 'FourFolder.exe'), ('LICENSE', 'LICENSE.txt'), ('release/THIRD-PARTY.txt', 'THIRD-PARTY.txt'), ('README.md', '읽어 주세요.md')]: shutil.copyfile(R / a, D / b)
print(D, *(p.name for p in sorted(D.iterdir())), sep='\n  ')
