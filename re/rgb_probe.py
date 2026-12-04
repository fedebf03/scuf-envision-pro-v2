"""Light bar probe: sends the color frame in several ways and prints the controller's replies.
Run with the app closed. Ends in hardware mode."""
import ctypes
import threading
import time
from ctypes import wintypes

COL03 = r'\\?\hid#vid_2e95&pid_434d&mi_04&col03#9&21192933&0&0002#{4d1e55b2-f16f-11cf-88cb-001111000030}'
k32 = ctypes.WinDLL('kernel32', use_last_error=True)
k32.CreateFileW.restype = wintypes.HANDLE
k32.CreateFileW.argtypes = [wintypes.LPCWSTR, wintypes.DWORD, wintypes.DWORD, wintypes.LPVOID, wintypes.DWORD, wintypes.DWORD, wintypes.HANDLE]
k32.WriteFile.argtypes = [wintypes.HANDLE, wintypes.LPCVOID, wintypes.DWORD, ctypes.POINTER(wintypes.DWORD), wintypes.LPVOID]
k32.ReadFile.argtypes = [wintypes.HANDLE, wintypes.LPVOID, wintypes.DWORD, ctypes.POINTER(wintypes.DWORD), wintypes.LPVOID]

w = k32.CreateFileW(COL03, 0xC0000000, 3, None, 3, 0, None)
r = k32.CreateFileW(COL03, 0x80000000, 3, None, 3, 0, None)
t0 = time.perf_counter()


def stamp():
    return f'{(time.perf_counter() - t0) * 1000:7.0f}'


def reader():
    buf = ctypes.create_string_buffer(65)
    n = wintypes.DWORD()
    while k32.ReadFile(r, buf, 65, ctypes.byref(n), None):
        print(stamp(), '<-', buf.raw[:n.value][:12].hex(' '), flush=True)


threading.Thread(target=reader, daemon=True).start()


def send(hexstr, label=''):
    data = bytes.fromhex(hexstr).ljust(64, b'\0')[:64]
    n = wintypes.DWORD()
    ok = k32.WriteFile(w, data, 64, ctypes.byref(n), None)
    print(stamp(), '->', hexstr[:30], label, '' if ok else f'FALLO {ctypes.get_last_error()}', flush=True)
    time.sleep(0.05)


def frame(rgb):
    return '0208' + '06001b000000' + ''.join(f'{c:02x}' * 9 for c in rgb)


def step(title, secs=3):
    print(f'\n=== {title}', flush=True)
    return secs


send('0208010300' + '02', 'modo software')
send('02080184' + '0064')
send('02080185' + '0064')
send('020801c0' + '0001')
for p in ('03', '02', '0b', '0c'):
    send('020802' + p, f'leer prop {p}')

time.sleep(step('A: frame ROJO directo'))
send(frame((255, 0, 0)))
time.sleep(3)

step('B: cerrar handle 0, abrir FileId 1, frame VERDE')
send('0208050100')
send('02080d0001')
send(frame((0, 255, 0)))
time.sleep(3)

step('C: AZUL a 20 Hz durante 3 s')
for _ in range(60):
    data = frame((0, 0, 255))
    n = wintypes.DWORD()
    k32.WriteFile(w, bytes.fromhex(data).ljust(64, b'\0'), 64, ctypes.byref(n), None)
    time.sleep(0.05)

step('D: brillo 0x02=660 y BLANCO')
send('0208010200' + '9402', 'brillo 660')
send(frame((255, 255, 255)))
time.sleep(3)

step('E: eco 0x0b=0 y ROJO')
send('0208010b00' + '00', 'eco off')
send(frame((255, 0, 0)))
time.sleep(3)

send('0208010300' + '01', 'modo hardware')
time.sleep(0.5)
