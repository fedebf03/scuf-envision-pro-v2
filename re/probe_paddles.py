"""Waits for iCUE to close, puts the pad in software mode, logs col03/col04 reports + XInput, restores hardware mode."""
import ctypes
import subprocess
import sys
import threading
import time
from ctypes import wintypes

k32 = ctypes.WinDLL('kernel32', use_last_error=True)
k32.CreateFileW.restype = wintypes.HANDLE
k32.CreateFileW.argtypes = [wintypes.LPCWSTR, wintypes.DWORD, wintypes.DWORD, wintypes.LPVOID, wintypes.DWORD, wintypes.DWORD, wintypes.HANDLE]
k32.ReadFile.argtypes = [wintypes.HANDLE, wintypes.LPVOID, wintypes.DWORD, ctypes.POINTER(wintypes.DWORD), wintypes.LPVOID]
k32.WriteFile.argtypes = [wintypes.HANDLE, wintypes.LPCVOID, wintypes.DWORD, ctypes.POINTER(wintypes.DWORD), wintypes.LPVOID]

BASE = r'\\?\hid#vid_2e95&pid_434d&mi_04&col0{}#9&21192933&0&000{}#{{4d1e55b2-f16f-11cf-88cb-001111000030}}'
COL03, COL04 = BASE.format(3, 2), BASE.format(4, 3)
SECONDS = int(sys.argv[1]) if len(sys.argv) > 1 else 30
INVALID = wintypes.HANDLE(-1).value
log, lock = [], threading.Lock()


def emit(src, text):
    with lock:
        log.append((round((time.perf_counter() - t0) * 1000), src, text))
        print(f'{log[-1][0]:7d} {src:7s} {text}', flush=True)


def icue_running():
    out = subprocess.run(['tasklist', '/FI', 'IMAGENAME eq iCUE.exe', '/NH'], capture_output=True, text=True).stdout
    return 'icue.exe' in out.lower()


def reader(name, path):
    h = k32.CreateFileW(path, 0x80000000, 3, None, 3, 0, None)
    if h in (None, INVALID):
        emit(name, f'no abre err={ctypes.get_last_error()}')
        return
    buf, n, last = (ctypes.c_ubyte * 65)(), wintypes.DWORD(), None
    while True:
        if not k32.ReadFile(h, buf, 65, ctypes.byref(n), None):
            emit(name, f'read err={ctypes.get_last_error()}')
            return
        data = bytes(buf[:n.value])
        if data != last:
            last = data
            emit(name, data.rstrip(b'\0').hex(' ')[:120])


class GP(ctypes.Structure):
    _fields_ = [('b', ctypes.c_ushort), ('lt', ctypes.c_ubyte), ('rt', ctypes.c_ubyte),
                ('lx', ctypes.c_short), ('ly', ctypes.c_short), ('rx', ctypes.c_short), ('ry', ctypes.c_short)]


class ST(ctypes.Structure):
    _fields_ = [('pkt', ctypes.c_uint), ('g', GP)]


print('esperando a que cierres iCUE...', flush=True)
while icue_running():
    time.sleep(0.5)
time.sleep(1)
t0 = time.perf_counter()
cmd_h = k32.CreateFileW(COL03, 0xC0000000, 3, None, 3, 0, None)
if cmd_h in (None, INVALID):
    sys.exit(f'no abre col03 err={ctypes.get_last_error()}')


def bragi(hexstr):
    n = wintypes.DWORD()
    ok = k32.WriteFile(cmd_h, bytes.fromhex(hexstr).ljust(64, b'\0'), 64, ctypes.byref(n), None)
    if not ok:
        emit('cmd', f'fallo {hexstr} err={ctypes.get_last_error()}')


def keepalive():
    while True:
        time.sleep(5)
        bragi('020812')


for name, path in (('col03', COL03), ('col04', COL04)):
    threading.Thread(target=reader, args=(name, path), daemon=True).start()
time.sleep(0.3)
bragi('020801030002')
emit('cmd', 'modo software -> APRETA LAS PALETAS UNA POR UNA')
threading.Thread(target=keepalive, daemon=True).start()
xi = ctypes.WinDLL('xinput1_4')
ctypes.WinDLL('winmm').timeBeginPeriod(1)
st, lastb = ST(), -1
try:
    end = time.perf_counter() + SECONDS
    while time.perf_counter() < end:
        if xi.XInputGetState(0, ctypes.byref(st)) == 0 and st.g.b != lastb:
            lastb = st.g.b
            emit('xinput', f'0x{st.g.b:04x}')
        time.sleep(0.001)
finally:
    bragi('020801030001')
    emit('cmd', 'modo hardware restaurado')
