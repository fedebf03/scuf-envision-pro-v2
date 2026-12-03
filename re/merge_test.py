r"""Merge test: when physical LB is held, injects X for 2 s via \\.\ScufOneCtl0 and logs XInput (buttons + left stick)."""
import ctypes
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
t0 = time.perf_counter()


def emit(text):
    print(f'{round((time.perf_counter() - t0) * 1000):7d} {text}', flush=True)


def open_dev(path):
    h = k32.CreateFileW(path, 0xC0000000, 3, None, 3, 0, None)
    if h in (None, INVALID):
        sys.exit(f'no abre {path} err={ctypes.get_last_error()}')
    return h


cmd_h, ctl_h = open_dev(COL03), open_dev(r'\\.\ScufOneCtl0')


def bragi(hexstr):
    n = wintypes.DWORD()
    k32.WriteFile(cmd_h, bytes.fromhex(hexstr).ljust(64, b'\0'), 64, ctypes.byref(n), None)


def inject(buttons):
    out, n, w = (ctypes.c_ubyte * 64)(), wintypes.DWORD(), wintypes.DWORD()
    ok = k32.DeviceIoControl(ctl_h, 0x22E848, None, 0, out, 64, ctypes.byref(n), None)
    report = bytearray(20)
    report[2:4] = buttons.to_bytes(2, 'little')
    k32.WriteFile(ctl_h, bytes(report), 20, ctypes.byref(w), None)
    return ok, bytes(out[:n.value]).hex(' ')


class GP(ctypes.Structure):
    _fields_ = [('b', ctypes.c_ushort), ('lt', ctypes.c_ubyte), ('rt', ctypes.c_ubyte),
                ('lx', ctypes.c_short), ('ly', ctypes.c_short), ('rx', ctypes.c_short), ('ry', ctypes.c_short)]


class ST(ctypes.Structure):
    _fields_ = [('pkt', ctypes.c_uint), ('g', GP)]


xi = ctypes.WinDLL('xinput1_4')
st = ST()


def state():
    xi.XInputGetState(0, ctypes.byref(st))
    return st.g.b, st.g.lx // 3277, st.g.ly // 3277


ctypes.WinDLL('winmm').timeBeginPeriod(1)
bragi('020801030002')
emit('modo software. MANTENE LB Y MOVE EL STICK IZQUIERDO EN CIRCULOS')
try:
    deadline = time.perf_counter() + 60
    while not state()[0] & 0x0100:
        if time.perf_counter() > deadline:
            sys.exit('no se apreto LB')
        time.sleep(0.005)
    time.sleep(0.5)
    for rnd in range(2):
        last = None
        emit(f'--- ronda {rnd + 1}: antes de inyectar')
        end = time.perf_counter() + 1
        while time.perf_counter() < end:
            s = state()
            if s != last:
                last = s
                emit(f'xinput btn=0x{s[0]:04x} lx={s[1]} ly={s[2]}')
            time.sleep(0.05)
        emit(f'INYECTO X  ioctl={inject(0x4000)}')
        end = time.perf_counter() + 2
        while time.perf_counter() < end:
            s = state()
            if s != last:
                last = s
                emit(f'xinput btn=0x{s[0]:04x} lx={s[1]} ly={s[2]}')
            time.sleep(0.05)
        emit(f'SUELTO X   ioctl={inject(0)}')
        end = time.perf_counter() + 1
        while time.perf_counter() < end:
            s = state()
            if s != last:
                last = s
                emit(f'xinput btn=0x{s[0]:04x} lx={s[1]} ly={s[2]}')
            time.sleep(0.05)
finally:
    inject(0)
    bragi('020801030001')
    emit('modo hardware restaurado')
