r"""PoC: paddles (col04 byte 5) trigger button macros injected through \\.\ScufOneCtl0. Logs XInput to verify."""
import ctypes
import queue
import sys
import threading
import time
from ctypes import wintypes

k32 = ctypes.WinDLL('kernel32', use_last_error=True)
k32.CreateFileW.restype = wintypes.HANDLE
k32.CreateFileW.argtypes = [wintypes.LPCWSTR, wintypes.DWORD, wintypes.DWORD, wintypes.LPVOID, wintypes.DWORD, wintypes.DWORD, wintypes.HANDLE]
k32.ReadFile.argtypes = [wintypes.HANDLE, wintypes.LPVOID, wintypes.DWORD, ctypes.POINTER(wintypes.DWORD), wintypes.LPVOID]
k32.WriteFile.argtypes = [wintypes.HANDLE, wintypes.LPCVOID, wintypes.DWORD, ctypes.POINTER(wintypes.DWORD), wintypes.LPVOID]
k32.DeviceIoControl.argtypes = [wintypes.HANDLE, wintypes.DWORD, wintypes.LPVOID, wintypes.DWORD, wintypes.LPVOID, wintypes.DWORD, ctypes.POINTER(wintypes.DWORD), wintypes.LPVOID]

BASE = r'\\?\hid#vid_2e95&pid_434d&mi_04&col0{}#9&21192933&0&000{}#{{4d1e55b2-f16f-11cf-88cb-001111000030}}'
COL03, COL04, CTL = BASE.format(3, 2), BASE.format(4, 3), r'\\.\ScufOneCtl0'
INVALID = wintypes.HANDLE(-1).value
BTN = {'Up': 0x0001, 'Down': 0x0002, 'Left': 0x0004, 'Right': 0x0008, 'Start': 0x0010, 'Back': 0x0020,
       'L3': 0x0040, 'R3': 0x0080, 'LB': 0x0100, 'RB': 0x0200, 'A': 0x1000, 'B': 0x2000, 'X': 0x4000, 'Y': 0x8000}
# paddle bit -> [(buttons, ms), ...]
MACROS = {
    0x20: [('X', 40), ('A', 40), ('B', 40)],
    0x04: [('A', 40)],
    0x08: [('B', 40)],
    0x10: [('Y', 40)],
}
SECONDS = int(sys.argv[1]) if len(sys.argv) > 1 else 60
t0 = time.perf_counter()


def emit(src, text):
    print(f'{round((time.perf_counter() - t0) * 1000):7d} {src:7s} {text}', flush=True)


def open_dev(path, access=0xC0000000):
    h = k32.CreateFileW(path, access, 3, None, 3, 0, None)
    if h in (None, INVALID):
        sys.exit(f'no abre {path} err={ctypes.get_last_error()}')
    return h


cmd_h, in_h, ctl_h = open_dev(COL03), open_dev(COL04, 0x80000000), open_dev(CTL)


def bragi(hexstr):
    n = wintypes.DWORD()
    k32.WriteFile(cmd_h, bytes.fromhex(hexstr).ljust(64, b'\0'), 64, ctypes.byref(n), None)


def inject(buttons):
    out, n, w = (ctypes.c_ubyte * 64)(), wintypes.DWORD(), wintypes.DWORD()
    k32.DeviceIoControl(ctl_h, 0x22E848, None, 0, out, 64, ctypes.byref(n), None)
    report = bytearray(20)
    report[2:4] = buttons.to_bytes(2, 'little')
    if not k32.WriteFile(ctl_h, bytes(report), 20, ctypes.byref(w), None):
        emit('inject', f'fallo err={ctypes.get_last_error()}')


jobs = queue.Queue()


def executor():
    while True:
        steps = jobs.get()
        for names, ms in steps:
            mask = 0
            for name in names.split('+'):
                mask |= BTN[name]
            inject(mask)
            time.sleep(ms / 1000)
            inject(0)
            time.sleep(0.02)


def reader():
    buf, n, prev = (ctypes.c_ubyte * 65)(), wintypes.DWORD(), 0
    while True:
        if not k32.ReadFile(in_h, buf, 65, ctypes.byref(n), None):
            emit('col04', f'read err={ctypes.get_last_error()}')
            return
        if n.value < 3 or buf[0] != 0x03 or buf[2] != 0x02:
            continue
        paddles = buf[5] if n.value > 5 else 0
        pressed = paddles & ~prev
        prev = paddles
        for bit, steps in MACROS.items():
            if pressed & bit:
                emit('paleta', f'0x{bit:02x} -> {[s[0] for s in steps]}')
                jobs.put(steps)


class GP(ctypes.Structure):
    _fields_ = [('b', ctypes.c_ushort), ('lt', ctypes.c_ubyte), ('rt', ctypes.c_ubyte),
                ('lx', ctypes.c_short), ('ly', ctypes.c_short), ('rx', ctypes.c_short), ('ry', ctypes.c_short)]


class ST(ctypes.Structure):
    _fields_ = [('pkt', ctypes.c_uint), ('g', GP)]


def keepalive():
    while True:
        time.sleep(5)
        bragi('020812')


ctypes.WinDLL('winmm').timeBeginPeriod(1)
bragi('020801030002')
emit('cmd', 'modo software, macros activas')
for fn in (keepalive, executor, reader):
    threading.Thread(target=fn, daemon=True).start()
xi = ctypes.WinDLL('xinput1_4')
st, lastb = ST(), -1
try:
    end = time.perf_counter() + SECONDS
    while time.perf_counter() < end:
        if xi.XInputGetState(0, ctypes.byref(st)) == 0 and st.g.b != lastb:
            lastb = st.g.b
            emit('xinput', '+'.join(k for k, v in BTN.items() if st.g.b & v) or '-')
        time.sleep(0.001)
finally:
    inject(0)
    bragi('020801030001')
    emit('cmd', 'modo hardware restaurado')
