"""Reads SCUF interface-4 HID collections passively and logs report changes next to XInput."""
import ctypes
import sys
import threading
import time
from ctypes import wintypes

k32 = ctypes.WinDLL('kernel32', use_last_error=True)
k32.CreateFileW.restype = wintypes.HANDLE
k32.CreateFileW.argtypes = [wintypes.LPCWSTR, wintypes.DWORD, wintypes.DWORD, wintypes.LPVOID, wintypes.DWORD, wintypes.DWORD, wintypes.HANDLE]
k32.ReadFile.argtypes = [wintypes.HANDLE, wintypes.LPVOID, wintypes.DWORD, ctypes.POINTER(wintypes.DWORD), wintypes.LPVOID]

BASE = r'\\?\hid#vid_2e95&pid_434d&mi_04&col0{}#9&21192933&0&000{}#{{4d1e55b2-f16f-11cf-88cb-001111000030}}'
PATHS = {'consumer': BASE.format(1, 0), 'ff42_1': BASE.format(3, 2), 'ff42_2': BASE.format(4, 3)}
SECONDS = int(sys.argv[1])
t0 = time.perf_counter()
log = []
lock = threading.Lock()


def emit(src, text):
    with lock:
        log.append((round((time.perf_counter() - t0) * 1000), src, text))


def reader(name, path):
    h = k32.CreateFileW(path, 0x80000000, 3, None, 3, 0, None)
    if h in (None, wintypes.HANDLE(-1).value):
        emit(name, f'no abre err={ctypes.get_last_error()}')
        return
    buf = (ctypes.c_ubyte * 65)()
    n = wintypes.DWORD()
    last = None
    while True:
        if not k32.ReadFile(h, buf, 65, ctypes.byref(n), None):
            emit(name, f'read err={ctypes.get_last_error()}')
            return
        data = bytes(buf[:n.value])
        if data != last:
            last = data
            emit(name, data.rstrip(b'\0').hex(' ')[:90])


class GP(ctypes.Structure):
    _fields_ = [('b', ctypes.c_ushort), ('lt', ctypes.c_ubyte), ('rt', ctypes.c_ubyte),
                ('lx', ctypes.c_short), ('ly', ctypes.c_short), ('rx', ctypes.c_short), ('ry', ctypes.c_short)]


class ST(ctypes.Structure):
    _fields_ = [('pkt', ctypes.c_uint), ('g', GP)]


PATHS['ctl'] = r'\\.\ScufOneCtl0'
SOFT = len(sys.argv) > 2 and sys.argv[2] == 'soft'
k32.WriteFile.argtypes = [wintypes.HANDLE, wintypes.LPCVOID, wintypes.DWORD, ctypes.POINTER(wintypes.DWORD), wintypes.LPVOID]
cmd_h = k32.CreateFileW(PATHS['ff42_1'], 0xC0000000, 3, None, 3, 0, None)


def bragi(hexstr):
    n = wintypes.DWORD()
    k32.WriteFile(cmd_h, bytes.fromhex(hexstr).ljust(64, b'\0'), 64, ctypes.byref(n), None)


def keepalive():
    while True:
        bragi('020812')
        time.sleep(5)


if SOFT:
    bragi('020801030002')
    threading.Thread(target=keepalive, daemon=True).start()
    emit('cmd', 'modo software')
for name, path in PATHS.items():
    threading.Thread(target=reader, args=(name, path), daemon=True).start()
xi = ctypes.WinDLL('xinput1_4')
ctypes.WinDLL('winmm').timeBeginPeriod(1)
st, lastb = ST(), -1
end = time.perf_counter() + SECONDS
while time.perf_counter() < end:
    if xi.XInputGetState(0, ctypes.byref(st)) == 0 and st.g.b != lastb:
        lastb = st.g.b
        emit('xinput', f'0x{st.g.b:04x}')
    time.sleep(0.001)
for t, src, text in log:
    print(f'{t:7d} {src:8s} {text}')
