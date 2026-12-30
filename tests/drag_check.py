"""진짜 마우스로 끌어 옮기기를 본다. 컴퓨터를 쓰지 않는 때(3분 넘게 입력이 없음)를 기다렸다가 십여 초만 쓰고, 도중에 누가 마우스를 움직이면 그만둔다.
    python -X utf8 tests/drag_check.py <빈 폴더> [기다릴 분]      끝난 값 3 = 쓰지 않는 때가 오지 않았음"""
import sys, shutil
from drive import *
OUT = pathlib.Path(sys.argv[1]).resolve(); LIMIT = float(sys.argv[2]) if len(sys.argv) > 2 else 60
class LI(ctypes.Structure): _fields_ = [('s', W.UINT), ('t', D)]
def idle(): l = LI(8, 0); u.GetLastInputInfo(ctypes.byref(l)); return ((k.GetTickCount() - l.t) & 0xffffffff) / 1000
end = time.time() + LIMIT * 60
while idle() < 180:
    if time.time() > end: print('쓰지 않는 때가 오지 않음'); sys.exit(3)
    time.sleep(5)
good = bad = 0
def check(n, ok, *more):
    global good, bad; good += bool(ok); bad += not ok; print('통과' if ok else '실패', n, *(more if not ok else ()), flush=True)
class Mine(Exception): pass
def pos(): p = W.POINT(); u.GetCursorPos(ctypes.byref(p)); return p.x, p.y
def button(f): u.mouse_event(f, 0, 0, 0, 0)
def ctrl(on): u.keybd_event(0x11, 0x1D, 0 if on else 2, 0)
now = None
def go(x, y):
    global now
    if now and max(abs(a - b) for a, b in zip(pos(), now)) > 3: raise Mine
    u.SetCursorPos(int(x), int(y)); u.mouse_event(1, 0, 0, 0, 0); now = pos(); time.sleep(.02)
def drag(a, b, copy=False, hold=0):
    """창 안의 점(그림의 화소)에서 점으로. 놓기 전에 그 점이 우리 창인지 본다."""
    global now
    r = W.RECT(); u.GetWindowRect(app.h, ctypes.byref(r)); A, B2 = (a[0] + r.left, a[1] + r.top), (b[0] + r.left, b[1] + r.top)
    now = None; go(*A); time.sleep(.15); held = False
    try:
        for P in (A, B2):
            h = u.WindowFromPoint(W.POINT(int(P[0]), int(P[1])))
            if u.GetAncestor(h, 2) != app.h: raise Mine
        button(2); held = True; time.sleep(.15)
        if copy: ctrl(True)
        for i in range(1, 31): go(A[0] + (B2[0] - A[0]) * i / 30, A[1] + (B2[1] - A[1]) * i / 30)
        time.sleep(.3 + hold); go(*B2); shot(app.h, OUT / f'끄는 중 {good + bad}.png'); button(4); held = False; time.sleep(.2)
    except Mine:
        if held: u.keybd_event(0x1B, 1, 0, 0); time.sleep(.1); u.keybd_event(0x1B, 1, 2, 0); button(4)
        raise
    finally:
        if copy: ctrl(False)
    time.sleep(1.2)
u.WindowFromPoint.restype = u.GetAncestor.restype = H; u.WindowFromPoint.argtypes = [W.POINT]; u.GetAncestor.argtypes = [H, W.UINT]; u.SetWindowPos.argtypes = [H, H, I, I, I, I, W.UINT]
d = OUT / '폴더'; [(d / n / '안쪽').mkdir(parents=True) for n in '가나다']; [(d / '가' / f'원고 {i}.txt').write_text('가' * (i + 1), 'utf8') for i in range(3)]
n = lambda x: sorted(p.name for p in (d / x).iterdir()); start = pos()
app = App(OUT / 'data', ['나눔=2,1', f'창=0|{d / "가"}', f'창=0|{d / "나"}|{d / "다"}'])
u.SetWindowPos(app.h, -1, 0, 0, 0, 0, 0x13); time.sleep(.5)
Z2 = app.z / 2; at = lambda x, y: (x * Z2, y * Z2)
ROW = lambda i: at(150, 375 + 42.5 * i); OTHER = at(1700, 900)
try:
    drag(ROW(1), OTHER); check('다른 창으로 끌면 옮겨짐', '원고 0.txt' in n('나') and '원고 0.txt' not in n('가'), n('가'), n('나'))
    (d / '나/원고 0.txt').rename(d / '가/원고 0.txt')
    for i in (0, 1): (d / '가' / f'원고 {i}.txt').rename(d / '다' / f'원고 {i}.txt')      # 끌 파일이 늘 둘째에 오게
    (d / '다/원고 1.txt').rename(d / '가/원고 1.txt'); time.sleep(1)
    drag(ROW(1), OTHER, copy=True); check('Ctrl 을 누르고 끌면 복사', '원고 1.txt' in n('나') and '원고 1.txt' in n('가'), n('가'), n('나'))
    (d / '나/원고 1.txt').write_text('다른 글', 'utf8'); drag(ROW(1), OTHER); q = until(lambda: [x for x in wins(app.p.pid) if x != app.h and cls(x) in ('#32770', 'OperationStatusWindow')], 4)
    check('같은 이름이 있으면 물음', q)
    if q: shot(q[0], OUT / '덮어쓰기.png'); u.PostMessageW(q[0], 0x10, 0, 0); time.sleep(1)
    check('답하기 전에는 그대로', (d / '나/원고 1.txt').read_text('utf8') == '다른 글' and '원고 1.txt' in n('가'))
    drag(ROW(0), at(480, 99)); app.saved(); check('폴더를 위 막대에 놓으면 즐겨찾기', app.lines('즐겨찾기') == [f'안쪽|{d / "가/안쪽"}'], app.lines('즐겨찾기')); check('폴더는 옮겨지지 않음', '안쪽' in n('가'))
except Mine: print('쓰시는 중이라 그만둠'); bad += 1
finally:
    u.SetWindowPos(app.h, -2, 0, 0, 0, 0, 0x13); shot(app.h, OUT / '끝.png')
    if now and max(abs(a - b) for a, b in zip(pos(), now)) <= 3: u.SetCursorPos(*start)
check('끝내기', app.close() == 0); print(f'통과 {good} · 실패 {bad}'); sys.exit(bool(bad))
