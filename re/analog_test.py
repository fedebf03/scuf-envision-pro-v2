r"""Tests injecting triggers/sticks (bytes 4-13 of the 20-byte report) via \\.\ScufOneCtl0.
Phase 1: no touching, inject LT/RT and RX/RY. Phase 2: user holds right stick left, inject RX right + LT (merge vs override)."""
import ctypes
import struct
import subprocess
import sys
import time
from ctypes import wintypes

k32 = ctypes.WinDLL('kernel32', use_last_error=True)
k32.CreateFileW.restype = wintypes.HANDLE
k32.CreateFileW.argtypes = [wintypes.LPCWSTR, wintypes.DWORD, wintypes.DWORD, wintypes.LPVOID, wintypes.DWORD, wintypes.DWORD, wintypes.HANDLE]
k32.WriteFile.argtypes = [wintypes.HANDLE, wintypes.LPCVOID, wintypes.DWORD, ctypes.POINTER(wintypes.DWORD), wintypes.LPVOID]
k32.DeviceIoControl.argtypes = [wintypes.HANDLE, wintypes.DWORD, wintypes.LPVOID, wintypes.DWORD, wintypes.LPVOID, wintypes.DWORD, ctypes.POINTER(wintypes.DWORD), wintypes.LPVOID]
COL03 = r'\\?\hid#vid_2e95&pid_434d&mi_04&col03#9&21192933&0&0002#{4d1e55b2-f16f-11cf-88cb-001111000030}'
INVALID = wintypes.HANDLE(-1).value
t0 = None


def emit(text):
    print(f'{round((time.perf_counter() - t0) * 1000):7d} {text}', flush=True)


def open_dev(path):
    h = k32.CreateFileW(path, 0xC0000000, 3, None, 3, 0, None)
    if h in (None, INVALID):
        sys.exit(f'no abre {path} err={ctypes.get_last_error()}')
    return h


def bragi(hexstr):
    n = wintypes.DWORD()
    k32.WriteFile(cmd_h, bytes.fromhex(hexstr).ljust(64, b'\0'), 64, ctypes.byref(n), None)


def inject(buttons=0, lt=0, rt=0, lx=0, ly=0, rx=0, ry=0):
    out, n, w = (ctypes.c_ubyte * 64)(), wintypes.DWORD(), wintypes.DWORD()
    k32.DeviceIoControl(ctl_h, 0x22E848, None, 0, out, 64, ctypes.byref(n), None)
    report = b'\0\0' + struct.pack('<HBBhhhh', buttons, lt, rt, lx, ly, rx, ry) + b'\0' * 6
    k32.WriteFile(ctl_h, report, 20, ctypes.byref(w), None)


class GP(ctypes.Structure):
    _fields_ = [('b', ctypes.c_ushort), ('lt', ctypes.c_ubyte), ('rt', ctypes.c_ubyte),
                ('lx', ctypes.c_short), ('ly', ctypes.c_short), ('rx', ctypes.c_short), ('ry', ctypes.c_short)]


class ST(ctypes.Structure):
    _fields_ = [('pkt', ctypes.c_uint), ('g', GP)]


xi = ctypes.WinDLL('xinput1_4')
st = ST()


def state():
    xi.XInputGetState(0, ctypes.byref(st))
    g = st.g
    return f'btn=0x{g.b:04x} lt={g.lt} rt={g.rt} lx={g.lx} ly={g.ly} rx={g.rx} ry={g.ry}'


def watch(seconds):
    last, end = None, time.perf_counter() + seconds
    while time.perf_counter() < end:
        s = state()
        if s != last:
            last = s
            emit('  xinput ' + s)
        time.sleep(0.02)


print('esperando a que cierres iCUE...', flush=True)
while 'icue.exe' in subprocess.run(['tasklist', '/FI', 'IMAGENAME eq iCUE.exe', '/NH'], capture_output=True, text=True).stdout.lower():
    time.sleep(0.5)
time.sleep(1)
t0 = time.perf_counter()
cmd_h, ctl_h = open_dev(COL03), open_dev(r'\\.\ScufOneCtl0')
bragi('020801030002')
try:
    emit('FASE 1: no toques nada')
    watch(1)
    for label, kw in (('LT=255', {'lt': 255}), ('RT=128', {'rt': 128}), ('RX=+32767', {'rx': 32767}),
                      ('RY=-32768', {'ry': -32768}), ('LX=+16000 LY=+16000', {'lx': 16000, 'ly': 16000})):
        emit('inyecto ' + label)
        inject(**kw)
        watch(0.6)
        inject()
        watch(0.4)
    emit('FASE 2: mantene el stick DERECHO a la IZQUIERDA y LT apretado a la mitad')
    deadline = time.perf_counter() + 30
    while time.perf_counter() < deadline:
        xi.XInputGetState(0, ctypes.byref(st))
        if st.g.rx < -16000:
            break
        time.sleep(0.01)
    else:
        sys.exit('no se movio el stick derecho')
    watch(0.8)
    emit('inyecto RX=+32767 LT=255 (con el stick fisico a la izquierda)')
    inject(rx=32767, lt=255)
    watch(1.5)
    emit('suelto')
    inject()
    watch(1)
finally:
    inject()
    bragi('020801030001')
    emit('modo hardware restaurado')
