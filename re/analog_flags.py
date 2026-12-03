r"""Maps the 12-byte 'analog override' write on \\.\ScufOneCtl0: tries each byte/bit, injects all axes, diffs XInput."""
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


def open_dev(path):
    h = k32.CreateFileW(path, 0xC0000000, 3, None, 3, 0, None)
    if h in (None, INVALID):
        sys.exit(f'no abre {path} err={ctypes.get_last_error()}')
    return h


def bragi(hexstr):
    n = wintypes.DWORD()
    k32.WriteFile(cmd_h, bytes.fromhex(hexstr).ljust(64, b'\0'), 64, ctypes.byref(n), None)


def ctl_write(data):
    out, n, w = (ctypes.c_ubyte * 64)(), wintypes.DWORD(), wintypes.DWORD()
    k32.DeviceIoControl(ctl_h, 0x22E848, None, 0, out, 64, ctypes.byref(n), None)
    if not k32.WriteFile(ctl_h, data, len(data), ctypes.byref(w), None):
        print(f'  fallo write len={len(data)} err={ctypes.get_last_error()}', flush=True)


def report(buttons=0, lt=0, rt=0, lx=0, ly=0, rx=0, ry=0):
    return b'\0\0' + struct.pack('<HBBhhhh', buttons, lt, rt, lx, ly, rx, ry) + b'\0' * 6


class GP(ctypes.Structure):
    _fields_ = [('b', ctypes.c_ushort), ('lt', ctypes.c_ubyte), ('rt', ctypes.c_ubyte),
                ('lx', ctypes.c_short), ('ly', ctypes.c_short), ('rx', ctypes.c_short), ('ry', ctypes.c_short)]


class ST(ctypes.Structure):
    _fields_ = [('pkt', ctypes.c_uint), ('g', GP)]


xi = ctypes.WinDLL('xinput1_4')
st = ST()
FIELDS = ('lt', 'rt', 'lx', 'ly', 'rx', 'ry')
FULL = report(lt=200, rt=150, lx=20000, ly=-20000, rx=25000, ry=-25000)


def snapshot():
    xi.XInputGetState(0, ctypes.byref(st))
    return {f: getattr(st.g, f) for f in FIELDS}


def changed(base, now):
    return {f: now[f] for f in FIELDS if abs(now[f] - base[f]) > 3000 or (f in ('lt', 'rt') and abs(now[f] - base[f]) > 20)}


def trial(flags):
    base = snapshot()
    ctl_write(flags)
    ctl_write(FULL)
    time.sleep(0.15)
    diff = changed(base, snapshot())
    ctl_write(bytes(12))
    ctl_write(report())
    time.sleep(0.1)
    return diff


while 'icue.exe' in subprocess.run(['tasklist', '/FI', 'IMAGENAME eq iCUE.exe', '/NH'], capture_output=True, text=True).stdout.lower():
    time.sleep(0.5)
time.sleep(1)
cmd_h, ctl_h = open_dev(COL03), open_dev(r'\\.\ScufOneCtl0')
bragi('020801030002')
try:
    print('sin flags:', trial(bytes(12)), flush=True)
    hits = []
    for i in range(12):
        flags = bytearray(12)
        flags[i] = 0xFF
        d = trial(bytes(flags))
        print(f'byte {i:2d}=ff -> {d}', flush=True)
        if d:
            hits.append(i)
    for i in hits:
        for bit in range(8):
            flags = bytearray(12)
            flags[i] = 1 << bit
            print(f'byte {i:2d} bit 0x{1 << bit:02x} -> {trial(bytes(flags))}', flush=True)
finally:
    ctl_write(bytes(12))
    ctl_write(report())
    bragi('020801030001')
    print('modo hardware restaurado', flush=True)
