"""4폴더 탐색기을 마우스와 키보드를 건드리지 않고 부리는 도구. 창 메시지만 보낸다. 글쇠 상태(Ctrl 등)는 그 창의 것만 잠깐 바꾼다."""
import atexit, ctypes, os, pathlib, subprocess, sys, time
from ctypes import wintypes as W
from PIL import Image
u, g, k = ctypes.WinDLL('user32'), ctypes.WinDLL('gdi32'), ctypes.WinDLL('kernel32')
u.SetProcessDpiAwarenessContext(ctypes.c_void_p(-4)); Z, L, V, I, H, B, D = ctypes.c_size_t, ctypes.c_ssize_t, ctypes.c_void_p, W.INT, W.HWND, W.BOOL, W.DWORD
for f, r, a in [(u.FindWindowExW, H, [H, H, W.LPCWSTR, W.LPCWSTR]), (u.GetDlgItem, H, [H, I]), (u.SendMessageW, L, [H, W.UINT, Z, V]), (u.PostMessageW, B, [H, W.UINT, Z, L]), (u.GetWindowRect, B, [H, V]), (u.GetClientRect, B, [H, V]),
                (u.PrintWindow, B, [H, W.HDC, W.UINT]), (u.GetDC, W.HDC, [H]), (u.ReleaseDC, I, [H, W.HDC]), (g.CreateCompatibleDC, W.HDC, [W.HDC]), (g.CreateCompatibleBitmap, W.HBITMAP, [W.HDC, I, I]), (g.SelectObject, W.HGDIOBJ, [W.HDC, W.HGDIOBJ]),
                (g.DeleteObject, B, [W.HGDIOBJ]), (g.DeleteDC, B, [W.HDC]), (g.GetDIBits, I, [W.HDC, W.HBITMAP, W.UINT, W.UINT, V, V, W.UINT]), (u.IsWindowVisible, B, [H]), (u.GetClassNameW, I, [H, W.LPWSTR, I]), (u.GetDpiForWindow, W.UINT, [H]), (u.GetGUIThreadInfo, B, [D, V]),
                (u.AttachThreadInput, B, [D, D, B]), (u.GetWindowThreadProcessId, D, [H, V]), (u.ClientToScreen, B, [H, V])]: f.restype, f.argtypes = r, a
R = pathlib.Path(__file__).resolve().parent.parent
EXE = pathlib.Path(os.environ.get('FOURFOLDER_EXE') or R / 'target/release/FourFolder.exe')
CTRL, SHIFT, ALT = 0x11, 0x10, 0x12
MY_PC = '::{20D04FE0-3AEA-1069-A2D8-08002B30309D}'


def until(f, sec=8):
    end = time.time() + sec
    while time.time() < end:
        if v := f(): return v
        time.sleep(.04)
def cls(h): b = ctypes.create_unicode_buffer(64); u.GetClassNameW(h, b, 64); return b.value
def text(h): b = ctypes.create_unicode_buffer(4096); u.SendMessageW(h, 13, 4096, b); return b.value
def wins(pid, name=None):
    o, h = [], None
    while h := u.FindWindowExW(None, h, name, None):
        p = D(); u.GetWindowThreadProcessId(h, ctypes.byref(p))
        if p.value == pid and u.IsWindowVisible(h): o.append(h)
    return o
def kids(h):
    o, c = [], None
    while c := u.FindWindowExW(h, c, None, None): o += [c, *kids(c)]
    return o
def shot(h, path):
    r = W.RECT(); u.GetWindowRect(h, ctypes.byref(r)); w, t = r.right - r.left, r.bottom - r.top
    dc = u.GetDC(None); m = g.CreateCompatibleDC(dc); b = g.CreateCompatibleBitmap(dc, w, t); g.SelectObject(m, b); u.PrintWindow(h, m, 2)
    head = (ctypes.c_int32 * 10)(40, w, -t, 1 | 32 << 16); o = ctypes.create_string_buffer(w * t * 4); g.GetDIBits(m, b, 0, t, o, head, 0)
    im = Image.frombuffer('RGB', (w, t), o, 'raw', 'BGRX', 0, 1).copy(); g.DeleteObject(b); g.DeleteDC(m); u.ReleaseDC(None, dc)
    if path: im.save(path)
    return im


class App:
    def __init__(self, data, lines=None, *args):
        self.data = pathlib.Path(data); self.data.mkdir(parents=True, exist_ok=True); self.set = self.data / '설정.txt'
        if lines is not None: self.set.write_text('\r\n'.join(['창 위치=60,40,2400,1500,0', *lines]), 'utf8')
        si = subprocess.STARTUPINFO(); si.dwFlags = 1; si.wShowWindow = 4      # 앞으로 나오지 않게
        self.p = subprocess.Popen([str(EXE), *map(str, args)], env=dict(os.environ, FOURFOLDER_DATA=str(data)), startupinfo=si); atexit.register(self.p.kill)
        self.h = until(lambda: wins(self.p.pid, 'FourFolderMain'))[0]
        u.SetWindowPos(W.HWND(self.h), W.HWND(1), 0, 0, 0, 0, 0x13)      # 맨 뒤로. 쓰는 사람의 마우스가 섞이지 않게
        time.sleep(.6); until(self.lists, 5 if lines != [] and not self.empty(lines) else .1); time.sleep(.6)
        self.thread = u.GetWindowThreadProcessId(self.h, None); self.z = u.GetDpiForWindow(self.h) / 96
        if not self.focus(): u.SendMessageW(self.h, 7, 0, None); time.sleep(.2)      # 앞에 있지 않아도 목록이 글쇠를 받게
    def empty(self, lines): return any('없음' in l for l in lines or [] if l.startswith('창='))
    def lines(self, key): return [l.split('=', 1)[1] for l in self.set.read_text('utf8').splitlines() if l.startswith(key + '=')]
    def saved(self, wait=1.0): time.sleep(wait); return self.set.read_text('utf8')
    def panes(self): """창마다 (고른 탭, [폴더…])"""; return [(int(l.split('|')[0]), l.split('|')[1:]) for l in self.lines('창')]
    def size(self): r = W.RECT(); u.GetClientRect(self.h, ctypes.byref(r)); return r.right / self.z, r.bottom / self.z
    def click(self, x, y, how=0x201):
        """본 창의 (x, y) 를 누른다. 96dpi 기준. 0x201 왼쪽, 0x204 오른쪽, 0x207 가운데."""
        p = int(y * self.z) << 16 | int(x * self.z); u.PostMessageW(self.h, 0x200, 0, p); u.PostMessageW(self.h, how, 1, p); u.PostMessageW(self.h, how + 1, 0, p); time.sleep(.35)
    def drag(self, x, y, x2, y2):
        P = lambda x, y: int(y * self.z) << 16 | int(x * self.z)
        u.PostMessageW(self.h, 0x201, 1, P(x, y))
        for i in range(1, 9): u.PostMessageW(self.h, 0x200, 1, P(x + (x2 - x) * i / 8, y + (y2 - y) * i / 8)); time.sleep(.03)
        u.PostMessageW(self.h, 0x202, 0, P(x2, y2)); time.sleep(.4)
    def focus(self): i = (ctypes.c_byte * 72)(); ctypes.cast(i, ctypes.POINTER(D))[0] = 72; u.GetGUIThreadInfo(self.thread, i); return ctypes.cast(ctypes.addressof(i) + 16, ctypes.POINTER(V))[0]
    def key(self, vk, *mods, to=None):
        me = k.GetCurrentThreadId(); u.AttachThreadInput(me, self.thread, True)
        try:
            s = (ctypes.c_ubyte * 256)()
            for m in mods: s[m] = 0x80
            u.SetKeyboardState(s); h = to or self.focus() or self.h
            u.PostMessageW(h, 0x104 if ALT in mods and CTRL not in mods else 0x100, vk, 1 | (1 << 29 if ALT in mods else 0)); time.sleep(.4)
            u.PostMessageW(h, 0x101, vk, 0xC0000001 - (1 << 32)); time.sleep(.1); u.SetKeyboardState((ctypes.c_ubyte * 256)())
        finally: u.AttachThreadInput(me, self.thread, False)
        time.sleep(.3)
    def type(self, s, enter=True):
        h = until(lambda: next((c for c in [self.focus()] if c and cls(c) == 'Edit'), None), 3); assert h, '글 적는 곳이 없음'
        u.SendMessageW(h, 12, 0, ctypes.cast(ctypes.create_unicode_buffer(s), V)); time.sleep(.1)
        if enter: self.key(13, to=h)
    def lists(self): return [c for c in kids(self.h) if cls(c) == 'DirectUIHWND' and u.IsWindowVisible(c)]
    def close(self): u.PostMessageW(self.h, 0x10, 0, 0); return self.p.wait(10)


def aside():
    """화면에 나오지 않는 데스크톱에서 이 파이썬을 다시 돌린다. 쓰는 사람의 마우스·키보드와 섞이면 글쇠와 초점을 빼앗겨 거짓으로 실패한다."""
    import msvcrt
    if os.environ.get('FOURFOLDER_ASIDE'): return
    class SI(ctypes.Structure): _fields_ = [('cb', D), ('a', W.LPWSTR), ('desk', W.LPWSTR), ('title', W.LPWSTR), ('n', D * 7), ('flags', D), ('show', W.WORD), ('b', W.WORD), ('c', V), ('i', V), ('o', V), ('e', V)]
    name = f'FourFolderTest{os.getpid()}'; u.CreateDesktopW.restype = V; assert u.CreateDesktopW(name, None, None, 0, 0x10000000, None), '데스크톱을 만들지 못함'
    os.environ['FOURFOLDER_ASIDE'] = '1'; sys.stdout.flush(); hs = [msvcrt.get_osfhandle(f) for f in (1, 2)]; [os.set_handle_inheritable(h, True) for h in hs]
    si = SI(cb=ctypes.sizeof(SI), desk=name, flags=0x100, o=hs[0], e=hs[1]); pi = (V * 3)(); line = ctypes.create_unicode_buffer(subprocess.list2cmdline([sys.executable, '-X', 'utf8', *sys.argv]))
    assert k.CreateProcessW(None, line, None, None, True, 0x08000000, None, None, ctypes.byref(si), pi), ctypes.GetLastError()
    k.WaitForSingleObject(V(pi[0]), -1); c = D(); k.GetExitCodeProcess(V(pi[0]), ctypes.byref(c)); sys.exit(c.value)
