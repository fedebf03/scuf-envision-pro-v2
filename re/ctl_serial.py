"""Prints the serial each ScufOneCtl<n> device returns from the injection IOCTL (read-only)."""
import ctypes
from ctypes import wintypes

k32 = ctypes.WinDLL('kernel32', use_last_error=True)
k32.CreateFileW.restype = wintypes.HANDLE
k32.CreateFileW.argtypes = [wintypes.LPCWSTR, wintypes.DWORD, wintypes.DWORD, wintypes.LPVOID, wintypes.DWORD, wintypes.DWORD, wintypes.HANDLE]
k32.DeviceIoControl.argtypes = [wintypes.HANDLE, wintypes.DWORD, wintypes.LPVOID, wintypes.DWORD, wintypes.LPVOID, wintypes.DWORD, ctypes.POINTER(wintypes.DWORD), wintypes.LPVOID]
for i in range(5):
    path = '\\\\.\\ScufOneCtl' + str(i)
    h = k32.CreateFileW(path, 0xC0000000, 3, None, 3, 0, None)
    if h in (None, wintypes.HANDLE(-1).value):
        print(path, 'no abre', ctypes.get_last_error())
        continue
    out = ctypes.create_string_buffer(64)
    n = wintypes.DWORD()
    ok = k32.DeviceIoControl(h, 0x22E848, None, 0, out, 64, ctypes.byref(n), None)
    print(path, 'ioctl', ok, ctypes.get_last_error(), repr(out.raw[:n.value].decode('utf-16-le', errors='replace')))
    k32.CloseHandle(h)
