"""진짜 창으로 하는 검사. 직접 만든 시험 폴더 안에서만 파일을 만들고 옮긴다. 창은 앞으로 나오지 않는다.
    python -X utf8 tests/window_check.py <빈 폴더> [split tabs address favorites groups recent look files]
나누어 함께 돌려도 된다. 화면 그림이 그 폴더에 남는다."""
import sys, shutil
from drive import *
aside()
OUT = pathlib.Path(sys.argv[1]).resolve(); good = bad = 0
def check(n, ok, *more):
    global good, bad; good += bool(ok); bad += not ok; print('통과' if ok else '실패', n, *(more if not ok else ()), flush=True)
def folder(part, *names):
    d = OUT / part / '폴더'; d.mkdir(parents=True)
    for n in names:
        (d / n / '안쪽').mkdir(parents=True)
        for i in range(3): (d / n / f'원고 {i}.txt').write_text(n * (i + 1), 'utf8')
    return d
low = lambda s: [str(x).lower() for x in s]
def shows(a, want, sec=6): return until(lambda: [low(p[1]) for p in a.panes()] == [low(p) for p in want], sec)
NAV, TAB = 96, 60      # 나누지 않았을 때 단추와 탭의 y


def split():
    d = folder('split', '가', '나', '다', '라'); W = OUT / 'split/data'
    a = App(W, ['나눔=4,1', *[f'창=0|{d / n}' for n in '가나다라']]); w, h = a.size()
    check('네 창에 목록 넷', len(a.lists()) == 4, len(a.lists())); shot(a.h, OUT / 'split/넷.png')
    a.click(w - 90, 20); a.saved(); check('둘로 나누면 목록 둘', len(a.lists()) == 2 and a.lines('나눔') == ['2,1'], a.lines('나눔'), len(a.lists()))
    a.click(w - 122, 20); a.saved(); check('나누지 않기 단추', a.lines('나눔') == ['1,1'], a.lines('나눔'))
    for n in (4, 2, 1):
        a.key(0x30 + n, CTRL); a.saved(); check(f'Ctrl+{n}', a.lines('나눔')[0][0] == str(n) and len(a.lists()) == n, a.lines('나눔'), len(a.lists()))
    a.key(0x34, CTRL); a.saved(); check('가렸던 창의 폴더가 그대로', shows(a, [[d / n] for n in '가나다라']), a.panes())
    a.key(0x75); a.key(0x75); a.saved(); check('F6 으로 다음 창', a.lines('나눔') == ['4,3'], a.lines('나눔'))
    a.key(0x31, CTRL); a.saved(); check('쓰던 창이 남음', a.panes()[0][1] == [str(d / '다')], a.panes()); a.key(0x32, CTRL)
    a.drag(w / 2 - 1, 400, w * .3, 400); a.saved(); r = float(a.lines('나눔 비율')[0].split(',')[0]); check('사이를 끌어 크기 바꾸기', abs(r - .3) < .02, r)
    was = a.set.read_text('utf8'); check('끝내기', a.close() == 0)
    a = App(W); now = a.saved(); check('다시 켜면 그대로', now == a.set.read_text('utf8') and [l for l in now.splitlines() if '창' in l or '나눔' in l] == [l for l in was.splitlines() if '창' in l or '나눔' in l]); shot(a.h, OUT / 'split/다시 켬.png')
    a.p.kill(); a.p.wait(); a = App(W); check('갑자기 꺼져도 그대로', a.saved() == now); a.close()
    # 없어진 폴더
    a = App(OUT / 'split/none', ['나눔=1,1', f'창=0|{d / "가" / "없음" / "더 없음"}|{d / "나"}']); shot(a.h, OUT / 'split/없는 폴더.png')
    check('없어진 폴더의 탭을 남김', '없음' in text(a.h) and not a.lists(), text(a.h)); a.click(96, NAV); time.sleep(.8); a.saved(); check('위로 가면 남은 폴더로', a.panes()[0][1][0] == str(d / '가'), a.panes()); a.close()
    a = App(OUT / 'split/first', []); check('처음 켜면 내 PC', '내 PC' in text(a.h), text(a.h)); shot(a.h, OUT / 'split/처음.png'); a.close()


def tabs():
    d = folder('tabs', '가', '나', '다'); a = App(OUT / 'tabs/data', ['나눔=2,1', f'창=0|{d / "가"}|{d / "나"}', f'창=0|{d / "다"}']); w, h = a.size()
    p = lambda: (a.saved(), a.panes())[1]
    a.click(230 + 60, TAB); check('탭 누르기', p()[0][0] == 1 and '나' in text(a.h), a.panes(), text(a.h))
    a.key(0x54, CTRL); check('Ctrl+T', p()[0][1] == [str(d / '가'), str(d / '나'), MY_PC], a.panes())
    a.key(0x57, CTRL); check('Ctrl+W', p()[0][1] == [str(d / '가'), str(d / '나')], a.panes())
    a.key(0x54, CTRL, SHIFT); check('닫은 탭 다시 열기', len(p()[0][1]) == 3, a.panes()); a.key(0x57, CTRL)
    a.key(9, CTRL); one = p()[0][0]; a.key(9, CTRL); check('Ctrl+Tab', {one, p()[0][0]} == {0, 1}, one, a.panes())
    a.drag(60, TAB, 380, TAB); check('탭 순서 바꾸기', p()[0][1] == [str(d / '나'), str(d / '가')], a.panes())
    a.drag(60, TAB, w / 2 + 60, TAB); check('탭을 다른 창으로', p()[0][1] == [str(d / '가')] and sorted(a.panes()[1][1]) == sorted([str(d / '나'), str(d / '다')]), a.panes()); shot(a.h, OUT / 'tabs/옮김.png')
    a.click(60, TAB, 0x207); check('마지막 탭을 닫으면 내 PC', p()[0][1] == [MY_PC], a.panes()); check('끝내기', a.close() == 0)


def address():
    d = folder('address', '가', '나'); a = App(OUT / 'address/data', ['나눔=1,1', f'창=0|{d / "가"}']); at = lambda: (a.saved(), a.panes()[0][1][a.panes()[0][0]])[1]
    a.key(0x26, ALT); check('위로', at() == str(d), at()); shot(a.h, OUT / 'address/위로.png')
    a.key(0x25, ALT); check('뒤로', at() == str(d / '가'), at()); a.key(0x27, ALT); check('앞으로', at() == str(d), at())
    a.key(0x4C, CTRL); shot(a.h, OUT / 'address/적기.png'); a.type(f'"{(d / "나").as_posix()}"'); check('주소 적기(따옴표와 /)', at() == str(d / '나'), at())
    a.click(28, NAV); check('뒤로 단추', at() == str(d), at()); a.click(62, NAV); check('앞으로 단추', at() == str(d / '나'), at()); a.click(96, NAV); check('위로 단추', at() == str(d), at())
    a.key(0x4C, CTRL); a.type(str(d / '가' / '원고 1.txt')); check('파일 경로를 적으면 그 폴더', at() == str(d / '가'), at()); time.sleep(.6); shot(a.h, OUT / 'address/파일 고름.png')
    a.key(0x4C, CTRL); a.type('C:\\없는 폴더 이름', True); m = until(lambda: wins(a.p.pid, '#32770'), 3); check('없는 폴더는 알림', m)
    if m: u.PostMessageW(m[0], 0x10, 0, 0); time.sleep(.4)
    check('있던 폴더에 그대로', at() == str(d / '가'), at()); a.key(0x4C, CTRL); a.type('딴말', False); a.key(0x1B); check('Esc 로 그만두기', at() == str(d / '가'), at())
    # 이미 켜져 있을 때 또 켜기
    q = subprocess.run([str(EXE), str(d / '나')], env=dict(os.environ, FOURFOLDER_DATA=str(a.data)), timeout=10); check('또 켜면 켜진 창의 새 탭으로', q.returncode == 0 and at() == str(d / '나') and len(a.panes()[0][1]) == 2, a.panes()); check('끝내기', a.close() == 0)


def favorites():
    d = folder('favorites', '가', '나', '다'); a = App(OUT / 'favorites/data', ['나눔=1,1', f'창=0|{d / "가"}', f'즐겨찾기=둘째|{d / "나"}', f'즐겨찾기=셋째|{d / "다"}', f'즐겨찾기=없음|{d / "없음"}']); w, h = a.size()
    F = lambda: (a.saved(), [x.split('|')[0] for x in a.lines('즐겨찾기')])[1]; at = lambda: (a.saved(), a.panes()[0])[1]
    a.click(30, 20); check('누르면 열림', at()[1] == [str(d / '나')], at()); a.click(30 + 68, 20, 0x207); check('가운데 단추는 새 탭', at()[1] == [str(d / '나'), str(d / '다')], at())
    a.key(0x31, ALT); check('Alt+1', at()[1][1] == str(d / '나'), at())
    a.key(0x4C, CTRL); a.type(str(d / '가')); a.click(w - 6 - 44 - 17, NAV); check('별표로 더하기', F() == ['둘째', '셋째', '없음', '가'], F()); shot(a.h, OUT / 'favorites/막대.png')
    a.click(w - 6 - 44 - 17, NAV); check('별표로 빼기', F() == ['둘째', '셋째', '없음'], F())
    a.drag(30, 20, 128, 20); check('끌어서 순서 바꾸기', F() == ['셋째', '둘째', '없음'], F())
    a.click(30 + 68 * 2, 20); m = until(lambda: wins(a.p.pid, '#32770'), 3); check('없어진 폴더는 알림', m)
    if m: u.PostMessageW(m[0], 0x10, 0, 0); time.sleep(.4)
    check('끝내기', a.close() == 0)


def menu(a, open_it, *keys):
    """메뉴를 열어 글쇠로 고른다. 다른 창이 앞으로 나오면 메뉴가 닫히므로 다시 연다."""
    for _ in range(6):
        open_it()
        if until(lambda: wins(a.p.pid, '#32768'), 2):
            time.sleep(.5)
            if wins(a.p.pid, '#32768'):
                shot(wins(a.p.pid, '#32768')[0], OUT / 'groups/메뉴.png') if (OUT / 'groups').exists() else None
                for v in keys: u.PostMessageW(a.h, 0x100, v, 0); time.sleep(.25)
                return True
    return False
def groups():
    d = folder('groups', '가', '나', '다', '라'); a = App(OUT / 'groups/data', ['나눔=1,1', f'창=0|{d / "가"}', '묶음=원고', '묶음 나눔=2,2', f'묶음 창=1|{d / "나"}|{d / "다"}', f'묶음 창=0|{d / "라"}']); w, h = a.size()
    x = w - 8 - 34 - 96 - 4 - 130 - 4 - 50      # 「폴더 묶음」
    ok = menu(a, lambda: a.click(x, 20), 0x28, 0x0D); time.sleep(1); a.saved(); check('묶음 메뉴', ok); check('한 번에 열림', a.lines('나눔') == ['2,2'] and a.panes()[:2] == [(1, [str(d / '나'), str(d / '다')]), (0, [str(d / '라')])], a.lines('나눔'), a.panes()); shot(a.h, OUT / 'groups/열림.png')
    ok = menu(a, lambda: a.click(x, 20), 0x28, 0x28, 0x0D); time.sleep(1); a.saved(); check('앞 화면으로 돌아가기', a.lines('나눔') == ['1,1'] and a.panes()[0][1] == [str(d / '가')], a.lines('나눔'), a.panes())
    menu(a, lambda: a.click(x, 20), 0x28, 0x28, 0x0D); q = until(lambda: wins(a.p.pid, 'FourFolderAsk'), 3); check('이름을 물음', q)
    if q:
        shot(q[0], OUT / 'groups/이름.png'); u.SendMessageW(u.GetDlgItem(q[0], 700), 12, 0, ctypes.cast(ctypes.create_unicode_buffer('연장통'), V)); u.PostMessageW(q[0], 0x111, 1, 0); time.sleep(.6)
        a.saved(); check('묶음 저장', a.lines('묶음') == ['원고', '연장통'] and a.lines('묶음 창')[-1] == f'0|{d / "가"}', a.lines('묶음'), a.lines('묶음 창'))
    check('끝내기', a.close() == 0)


def recent():
    d = folder('recent', '일', '개인', '많음'); sh = lambda n: shot(a.h, OUT / f'recent/{n}.png')
    subprocess.run(['cmd', '/c', 'mklink', '/J', str(d / '일' / '연결'), str(d / '개인')], capture_output=True)
    for i in range(12): (d / '많음' / f'{i}.md').write_text('x')
    a = App(OUT / 'recent/data', ['나눔=2,1', f'창=0|{d / "일"}', f'창=0|{d}', '방금 바뀐 파일=보기', f'작업 폴더={d}', f'읽지 않는 폴더={d / "개인"}']); w, h = a.size(); sh('처음')
    # 파일마다의 y: 막대 42 + 머리 40 + 파일 하나 46
    row = lambda i: a.click(w - 200, 42 + 40 + 46 * i + 20); at = lambda: (a.saved(), a.panes()[0][1][a.panes()[0][0]])[1]
    (d / '일/안쪽/새 원고.txt').write_text('새것', 'utf8'); (d / '개인/비밀.txt').write_text('x'); (d / '일/연결/비밀 2.txt').write_text('x'); (d / '일/임시.tmp').write_text('x'); time.sleep(1); sh('바뀜')
    row(0); check('누르면 그 폴더가 열림(읽지 않는 폴더와 임시 파일은 빠짐)', at() == str(d / '일/안쪽'), at()); time.sleep(.5); sh('열림')
    (d / '일/원고 0.txt').write_text('고침', 'utf8'); time.sleep(.8); row(0); check('고친 파일이 맨 위로', at() == str(d / '일'), at())
    (d / '일/원고 0.txt').rename(d / '일/안쪽/옮긴 원고.txt'); time.sleep(.8); os.utime(d / '일/안쪽/옮긴 원고.txt'); time.sleep(.8); row(0); check('옮긴 파일은 새 폴더로', at() == str(d / '일/안쪽'), at())
    for i in range(300): (d / '많음' / f'쏟아짐 {i}.md').write_text('x')
    time.sleep(1.5); sh('쏟아짐'); row(4); time.sleep(.3); sh('펼침'); check('도는 중에 꺼짐', a.close() == 0)


def look():
    d = folder('look', '가', '나'); a = App(OUT / 'look/data', ['나눔=1,1', f'창=0|{d / "가"}']); L = lambda: (a.saved(), a.lines('보기'))[1]
    check('보통 보기는 적지 않음', a.saved() and not a.lines('보기'), a.lines('보기')); a.key(0x32, CTRL, SHIFT); time.sleep(.4); a.key(0x26, ALT); check('바꾼 보기를 기억', len(L()) == 1 and L()[0].startswith('1,96,'), L())
    a.key(0x25, ALT); time.sleep(.5); shot(a.h, OUT / 'look/큰 아이콘.png'); check('돌아와도 그대로', L()[0].startswith('1,96,'), L()); a.close(); a = App(OUT / 'look/data'); shot(a.h, OUT / 'look/다시 켬.png'); time.sleep(1); a.key(0x36, CTRL, SHIFT); a.key(0x26, ALT); check('자세히로 되돌리면 지움', not L(), L()); a.close()


def files():
    """파일 일은 윈도우가 한다. 고르기·복사·잘라 붙이기·이름 바꾸기·새 폴더가 되는지.
    Ctrl+Z 는 넣지 않는다. 윈도우의 되돌리기 기록은 모든 프로그램이 함께 써서, 쓰는 사람이 다른 창에서 한 일을 되돌릴 수 있다."""
    d = folder('files', '가', '나'); a = App(OUT / 'files/data', ['나눔=2,1', f'창=0|{d / "가"}', f'창=0|{d / "나"}']); n = lambda x: sorted(p.name for p in (d / x).iterdir())
    for f in (d / '나').glob('*.txt'): f.unlink()
    time.sleep(.6); clip = u.GetClipboardSequenceNumber()
    a.key(0x4C, CTRL); a.type(str(d / '가/원고 0.txt')); time.sleep(.8); a.key(0x71); e = until(lambda: next((x for x in [a.focus()] if x and cls(x) == 'Edit'), None), 3); check('주소를 적은 뒤 F2 로 이름 바꾸기', e, e and cls(e))
    if e and cls(e) == 'Edit': [u.PostMessageW(e, 0x102, ord(c), 1) for c in '새 이름']; time.sleep(.3); a.key(13, to=e); time.sleep(.8); check('바뀐 이름', '새 이름.txt' in n('가'), n('가'))
    a.key(0x4E, CTRL, SHIFT); check('새 폴더', until(lambda: any('새 폴더' in x for x in n('가')), 5), n('가')); e = until(lambda: next((x for x in [a.focus()] if x and cls(x) == 'Edit'), None), 4); check('새 폴더의 이름을 고치는 중', e, e and cls(e)); a.key(0x1B); shot(a.h, OUT / 'files/새 폴더.png')
    check('끝내기', a.close() == 0)


for part in sys.argv[2:] or ['split', 'tabs', 'address', 'favorites', 'groups', 'recent', 'look', 'files']: print('——', part); globals()[part]()
print(f'통과 {good} · 실패 {bad}'); sys.exit(bool(bad))
