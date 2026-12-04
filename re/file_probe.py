"""Reads Bragi files (read-only) on a SCUF device: open (0d), size (09), read (08), close (05).
Usage: python file_probe.py <pid hex, e.g. 434e> <cmd collection, e.g. col02> <link 08|09> <fileid hex>..."""
import ctypes
import sys
import time
from ctypes import wintypes

k32 = ctypes.WinDLL('kernel32', use_last_error=True)
k32.CreateFileW.restype = wintypes.HANDLE
k32.CreateFileW.argtypes = [wintypes.LPCWSTR, wintypes.DWORD, wintypes.DWORD, wintypes.LPVOID, wintypes.DWORD, wintypes.DWORD, wintypes.HANDLE]
k32.WriteFile.argtypes = [wintypes.HANDLE, wintypes.LPCVOID, wintypes.DWORD, ctypes.POINTER(wintypes.DWORD), wintypes.LPVOID]
k32.ReadFile.argtypes = [wintypes.HANDLE, wintypes.LPVOID, wintypes.DWORD, ctypes.POINTER(wintypes.DWORD), wintypes.LPVOID]


def hid_path(pid, col):
    hid = ctypes.WinDLL('hid')
    cfg = ctypes.WinDLL('cfgmgr32')
    g = (ctypes.c_byte * 16)()
    hid.HidD_GetHidGuid(ctypes.byref(g))
    size = wintypes.ULONG()
    cfg.CM_Get_Device_Interface_List_SizeW(ctypes.byref(size), ctypes.byref(g), None, 0)
    buf = ctypes.create_unicode_buffer(size.value)
    cfg.CM_Get_Device_Interface_ListW(ctypes.byref(g), None, buf, size.value, 0)
    for path in ctypes.wstring_at(ctypes.addressof(buf), size.value).split(chr(0)):
        if f'pid_{pid}' in path.lower() and f'&{col}#' in path.lower():
            return path
    sys.exit(f'no encontre {pid} {col}')


path = hid_path(sys.argv[1], sys.argv[2])
link = sys.argv[3]
h = k32.CreateFileW(path, 0xC0000000, 3, None, 3, 0, None)


def req(hexstr):
    data = bytes.fromhex(hexstr).ljust(64, b'\0')[:64]
    n = wintypes.DWORD()
    k32.WriteFile(h, data, 64, ctypes.byref(n), None)
    buf = ctypes.create_string_buffer(65)
    end = time.time() + 0.5
    while time.time() < end:
        k32.ReadFile(h, buf, 65, ctypes.byref(n), None)
        if buf.raw[0] == 1 and buf.raw[2] == data[2]:
            return buf.raw[:n.value]
    return b''


for fid in sys.argv[4:]:
    f = int(fid, 16)
    print(f'--- FileId {f} (0x{f:02x}) enlace {link}')
    r = req(f'02{link}0d01{f & 0xff:02x}{f >> 8:02x}')
    print('open ', r[:8].hex(' '))
    if r and r[3] == 0:
        r = req(f'02{link}0901')
        print('size ', r[:8].hex(' '))
        r = req(f'02{link}0801')
        print('read ', r[:40].hex(' '))
        print('ascii', ''.join(chr(c) if 32 <= c < 127 else '.' for c in r[4:]))
    print('close', req(f'02{link}050101')[:6].hex(' '))
