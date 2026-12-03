"""Replays iCUE's startup writes on the SCUF 0xFF42 control channel (no iCUE running)."""
import ctypes
import json
import sys
import time
from ctypes import wintypes

PATH = r'\\?\hid#vid_2e95&pid_434d&mi_04&col03#9&21192933&0&0002#{4d1e55b2-f16f-11cf-88cb-001111000030}'
k32 = ctypes.WinDLL('kernel32', use_last_error=True)
k32.CreateFileW.restype = wintypes.HANDLE
k32.CreateFileW.argtypes = [wintypes.LPCWSTR, wintypes.DWORD, wintypes.DWORD, wintypes.LPVOID, wintypes.DWORD, wintypes.DWORD, wintypes.HANDLE]
k32.WriteFile.argtypes = [wintypes.HANDLE, wintypes.LPCVOID, wintypes.DWORD, ctypes.POINTER(wintypes.DWORD), wintypes.LPVOID]

mode = sys.argv[1]
h = k32.CreateFileW(PATH, 0xC0000000, 3, None, 3, 0, None)
if h in (None, wintypes.HANDLE(-1).value):
    sys.exit(f'no se pudo abrir err={ctypes.get_last_error()}')


def write(hexstr):
    data = bytes.fromhex(hexstr).ljust(64, b'\0')[:64]
    n = wintypes.DWORD()
    if not k32.WriteFile(h, data, 64, ctypes.byref(n), None):
        print('fallo write', hexstr[:20], ctypes.get_last_error())


if mode == 'replay':
    rows = [json.loads(l) for l in open(sys.argv[2], encoding='utf-8')]
    writes = [r for r in rows if r.get('kind') == 'write' and 'col03' in r['dev'].lower() and r['ms'] < 20000]
    prev = writes[0]['ms']
    for r in writes:
        time.sleep(min(max(r['ms'] - prev, 2), 50) / 1000)
        prev = r['ms']
        write(r['data'].replace(' ', ''))
    print('reenviadas', len(writes))
elif mode == 'keepalive':
    end = time.time() + int(sys.argv[2])
    while time.time() < end:
        write('020812')
        time.sleep(5)
    print('keepalive fin')
elif mode == 'hardware':
    write('0208010300 01'.replace(' ', ''))
    print('modo hardware')
k32.CloseHandle(h)
