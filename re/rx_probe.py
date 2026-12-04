"""Receiver probe: tries Bragi property reads with link 0x08 and 0x09 on the ff42/1 collection, then
listens to the ff42/2 collection (paddles) for a few seconds in software mode. Ends in hardware mode.
Usage: python rx_probe.py <cmd collection, e.g. col02> <input collection, e.g. col03> [seconds]"""
import ctypes
import sys
import threading
import time
from ctypes import wintypes

k32 = ctypes.WinDLL('kernel32', use_last_error=True)
k32.CreateFileW.restype = wintypes.HANDLE
k32.CreateFileW.argtypes = [wintypes.LPCWSTR, wintypes.DWORD, wintypes.DWORD, wintypes.LPVOID, wintypes.DWORD, wintypes.DWORD, wintypes.HANDLE]
k32.WriteFile.argtypes = [wintypes.HANDLE, wintypes.LPCVOID, wintypes.DWORD, ctypes.POINTER(wintypes.DWORD), wintypes.LPVOID]
k32.ReadFile.argtypes = [wintypes.HANDLE, wintypes.LPVOID, wintypes.DWORD, ctypes.POINTER(wintypes.DWORD), wintypes.LPVOID]



def hid_path(col):
    hid = ctypes.WinDLL('hid')
    cfg = ctypes.WinDLL('cfgmgr32')
    g = (ctypes.c_byte * 16)()
    hid.HidD_GetHidGuid(ctypes.byref(g))
    size = wintypes.ULONG()
    cfg.CM_Get_Device_Interface_List_SizeW(ctypes.byref(size), ctypes.byref(g), None, 0)
    buf = ctypes.create_unicode_buffer(size.value)
    cfg.CM_Get_Device_Interface_ListW(ctypes.byref(g), None, buf, size.value, 0)
    for path in ctypes.wstring_at(ctypes.addressof(buf), size.value).split(chr(0)):
        if 'pid_434e' in path.lower() and f'&{col}#' in path.lower():
            return path
    sys.exit(f'no encontre {col}')


cmd_path, in_path = hid_path(sys.argv[1]), hid_path(sys.argv[2])
secs = int(sys.argv[3]) if len(sys.argv) > 3 else 0
w = k32.CreateFileW(cmd_path, 0xC0000000, 3, None, 3, 0, None)
r = k32.CreateFileW(cmd_path, 0x80000000, 3, None, 3, 0, None)
t0 = time.perf_counter()


def stamp():
    return f'{(time.perf_counter() - t0) * 1000:7.0f}'


def reader(h, tag, skip_same):
    buf = ctypes.create_string_buffer(65)
    n = wintypes.DWORD()
    last = None
    while k32.ReadFile(h, buf, 65, ctypes.byref(n), None):
        data = buf.raw[:n.value]
        if skip_same and data == last:
            continue
        last = data
        print(stamp(), tag, data[:16].hex(' '), flush=True)


threading.Thread(target=reader, args=(r, 'cmd<-', False), daemon=True).start()


def send(hexstr, label=''):
    data = bytes.fromhex(hexstr).ljust(64, b'\0')[:64]
    n = wintypes.DWORD()
    ok = k32.WriteFile(w, data, 64, ctypes.byref(n), None)
    print(stamp(), '->', hexstr, label, '' if ok else f'FALLO {ctypes.get_last_error()}', flush=True)
    time.sleep(0.15)


for link in ('08', '09'):
    print(f'\n=== enlace {link}')
    for p in ('03', '13', '0f'):
        send(f'02{link}02{p}', f'leer prop {p}')

if secs:
    print('\n=== modo software (enlace 09) y escucha de paletas')
    send('0209010300' + '02')
    send('0209020' + '3')
    rin = k32.CreateFileW(in_path, 0x80000000, 3, None, 3, 0, None)
    threading.Thread(target=reader, args=(rin, 'in<-', True), daemon=True).start()
    end = time.time() + secs
    while time.time() < end:
        send('020912', 'keepalive')
        time.sleep(1.5)
    send('0209010300' + '01', 'modo hardware')
time.sleep(0.3)
