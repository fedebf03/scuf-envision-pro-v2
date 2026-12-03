r"""Injects pad buttons through \\.\ScufOneCtl0 the same way iCUE does, and checks XInput slot 0."""
import ctypes
import sys
import threading
import time
from ctypes import wintypes

k32 = ctypes.WinDLL('kernel32', use_last_error=True)
k32.CreateFileW.restype = wintypes.HANDLE
k32.CreateFileW.argtypes = [wintypes.LPCWSTR, wintypes.DWORD, wintypes.DWORD, wintypes.LPVOID, wintypes.DWORD, wintypes.DWORD, wintypes.HANDLE]
k32.DeviceIoControl.argtypes = [wintypes.HANDLE, wintypes.DWORD, wintypes.LPVOID, wintypes.DWORD, wintypes.LPVOID, wintypes.DWORD, ctypes.POINTER(wintypes.DWORD), wintypes.LPVOID]
k32.WriteFile.argtypes = [wintypes.HANDLE, wintypes.LPCVOID, wintypes.DWORD, ctypes.POINTER(wintypes.DWORD), wintypes.LPVOID]

IOCTL = 0x22E848
BTN = {'Up': 0x0001, 'Down': 0x0002, 'Left': 0x0004, 'Right': 0x0008, 'Start': 0x0010, 'Back': 0x0020,
       'L3': 0x0040, 'R3': 0x0080, 'LB': 0x0100, 'RB': 0x0200, 'A': 0x1000, 'B': 0x2000, 'X': 0x4000, 'Y': 0x8000}


class Pad:
    def __init__(self):
        self.h = k32.CreateFileW(r'\\.\ScufOneCtl0', 0xC0000000, 3, None, 3, 0, None)
        if self.h in (None, wintypes.HANDLE(-1).value):
            sys.exit(f'no se pudo abrir ScufOneCtl0 err={ctypes.get_last_error()}')

    def send(self, buttons):
        out = (ctypes.c_ubyte * 64)()
        n = wintypes.DWORD()
        ok = k32.DeviceIoControl(self.h, IOCTL, None, 0, out, 64, ctypes.byref(n), None)
        report = bytearray(20)
        report[2:4] = buttons.to_bytes(2, 'little')
        w = wintypes.DWORD()
        ok2 = k32.WriteFile(self.h, bytes(report), 20, ctypes.byref(w), None)
        return ok, bytes(out[:n.value]), ok2, ctypes.get_last_error()


class GP(ctypes.Structure):
    _fields_ = [('b', ctypes.c_ushort), ('lt', ctypes.c_ubyte), ('rt', ctypes.c_ubyte),
                ('lx', ctypes.c_short), ('ly', ctypes.c_short), ('rx', ctypes.c_short), ('ry', ctypes.c_short)]


class ST(ctypes.Structure):
    _fields_ = [('pkt', ctypes.c_uint), ('g', GP)]


seen = []


def watch(stop):
    xi = ctypes.WinDLL('xinput1_4')
    st, last, t0 = ST(), -1, time.perf_counter()
    while not stop.is_set():
        if xi.XInputGetState(0, ctypes.byref(st)) == 0 and st.g.b != last:
            last = st.g.b
            seen.append((round((time.perf_counter() - t0) * 1000), [k for k, v in BTN.items() if st.g.b & v]))
        time.sleep(0.001)


if __name__ == '__main__':
    ctypes.WinDLL('winmm').timeBeginPeriod(1)
    stop = threading.Event()
    threading.Thread(target=watch, args=(stop,), daemon=True).start()
    pad = Pad()
    time.sleep(0.3)
    for name in sys.argv[1:] or ['X', 'X', 'X']:
        print(name, 'down', pad.send(BTN[name]))
        time.sleep(0.12)
        print(name, 'up  ', pad.send(0))
        time.sleep(0.6)
    time.sleep(0.2)
    stop.set()
    print('XInput slot0:', seen)
