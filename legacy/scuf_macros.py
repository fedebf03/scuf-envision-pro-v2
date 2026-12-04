r"""Macros for SCUF Envision Pro paddles without iCUE.

Software mode on the HID 0xFF42 channel (col03), paddle events from col04 byte 5, button injection through
\\.\ScufOneCtl0 (merged with the physical state by the SCUF driver). Edit macros.json while running; Ctrl+C exits.
"""
import ctypes
import json
import os
import queue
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
k32.DeviceIoControl.argtypes = [wintypes.HANDLE, wintypes.DWORD, wintypes.LPVOID, wintypes.DWORD, wintypes.LPVOID, wintypes.DWORD, ctypes.POINTER(wintypes.DWORD), wintypes.LPVOID]
cfg = ctypes.WinDLL('cfgmgr32')
cfg.CM_Get_Device_Interface_List_SizeW.argtypes = [ctypes.POINTER(ctypes.c_ulong), ctypes.c_void_p, wintypes.LPCWSTR, ctypes.c_ulong]
cfg.CM_Get_Device_Interface_ListW.argtypes = [ctypes.c_void_p, wintypes.LPCWSTR, ctypes.c_void_p, ctypes.c_ulong, ctypes.c_ulong]

FROZEN = getattr(sys, 'frozen', False)  # running as PyInstaller .exe
HERE = os.path.dirname(sys.executable if FROZEN else os.path.abspath(__file__))
CONFIG = os.path.join(HERE, 'macros.json')
NAMES = os.path.join(HERE, 'botones.json')  # written by identificar_botones.py
DEVICE = 'vid_2e95&pid_434d&mi_04'
INVALID = wintypes.HANDLE(-1).value
# extra button bits: col04 byte 5 (low) | byte 6 (high)
PADDLES = {'P1': 0x20, 'P2': 0x04, 'P3': 0x08, 'P4': 0x10, 'S1': 0x80, 'S2': 0x40}
if os.path.exists(NAMES):
    PADDLES = json.load(open(NAMES, encoding='utf-8'))
BTN = {'Up': 0x0001, 'Down': 0x0002, 'Left': 0x0004, 'Right': 0x0008, 'Start': 0x0010, 'Back': 0x0020,
       'L3': 0x0040, 'R3': 0x0080, 'LB': 0x0100, 'RB': 0x0200, 'Guide': 0x0400,
       'A': 0x1000, 'B': 0x2000, 'X': 0x4000, 'Y': 0x8000}


def hid_paths():
    guid = (ctypes.c_ubyte * 16).from_buffer_copy(bytes.fromhex('b2551e4d6ff1cf1188cb001111000030'))
    size = ctypes.c_ulong()
    cfg.CM_Get_Device_Interface_List_SizeW(ctypes.byref(size), ctypes.byref(guid), None, 0)
    buf = ctypes.create_unicode_buffer(size.value)
    cfg.CM_Get_Device_Interface_ListW(ctypes.byref(guid), None, buf, size.value, 0)
    return [p for p in buf[:size.value].split('\0') if p]


def find(col):
    for p in hid_paths():
        if DEVICE in p.lower() and f'&{col}#' in p.lower():
            return p
    sys.exit(f'no encuentro el control ({col}). ¿Esta conectado por cable?')


def open_dev(path, access=0xC0000000):
    h = k32.CreateFileW(path, access, 3, None, 3, 0, None)
    if h in (None, INVALID):
        sys.exit(f'no abre {path} err={ctypes.get_last_error()}')
    return h


def parse(config):
    gap = config.get('gap_ms', 20) / 1000
    macros = {}
    for name, steps in config['macros'].items():
        if name not in PADDLES:
            raise ValueError(f'paleta desconocida {name!r} (validas: {", ".join(PADDLES)})')
        parsed = []
        for step in steps:
            buttons, ms = step.split(':')
            mask = 0
            for b in buttons.split('+'):
                if b not in BTN:
                    raise ValueError(f'boton desconocido {b!r} en {name} (validos: {", ".join(BTN)})')
                mask |= BTN[b]
            parsed.append((mask, int(ms) / 1000))
        macros[PADDLES[name]] = (name, parsed)
    return gap, macros


class Pad:
    def __init__(self):
        self.cmd = open_dev(find('col03'))
        self.inp = open_dev(find('col04'), 0x80000000)
        self.ctl = open_dev(r'\\.\ScufOneCtl0')

    def bragi(self, hexstr):
        n = wintypes.DWORD()
        k32.WriteFile(self.cmd, bytes.fromhex(hexstr).ljust(64, b'\0'), 64, ctypes.byref(n), None)

    def inject(self, buttons):
        out, n, w = (ctypes.c_ubyte * 64)(), wintypes.DWORD(), wintypes.DWORD()
        k32.DeviceIoControl(self.ctl, 0x22E848, None, 0, out, 64, ctypes.byref(n), None)
        report = bytearray(20)
        report[2:4] = buttons.to_bytes(2, 'little')
        if not k32.WriteFile(self.ctl, bytes(report), 20, ctypes.byref(w), None):
            print(f'fallo al inyectar err={ctypes.get_last_error()}', flush=True)

    def paddles(self):
        buf, n = (ctypes.c_ubyte * 65)(), wintypes.DWORD()
        while True:
            if not k32.ReadFile(self.inp, buf, 65, ctypes.byref(n), None):
                raise OSError(f'se perdio el control (err={ctypes.get_last_error()})')
            if n.value > 6 and buf[0] == 0x03 and buf[2] == 0x02:
                yield buf[5] | buf[6] << 8


def check_icue():
    if 'icue.exe' in subprocess.run(['tasklist', '/FI', 'IMAGENAME eq iCUE.exe', '/NH'],
                                    capture_output=True, text=True).stdout.lower():
        sys.exit('cerra iCUE primero (pelea por el control)')


def main():
    check_icue()
    state = {'mtime': os.path.getmtime(CONFIG)}
    state['gap'], state['macros'] = parse(json.load(open(CONFIG, encoding='utf-8')))
    pad = Pad()
    jobs = queue.Queue()
    errors = queue.Queue()

    def executor():
        while True:
            steps, gap = jobs.get()
            for mask, hold in steps:
                pad.inject(mask)
                time.sleep(hold)
                pad.inject(0)
                time.sleep(gap)

    def reader():
        try:
            prev = 0
            for bits in pad.paddles():
                pressed, prev = bits & ~prev, bits
                for bit, (_, steps) in state['macros'].items():
                    if pressed & bit:
                        jobs.put((steps, state['gap']))
        except OSError as e:
            errors.put(e)

    def keepalive():
        while True:
            time.sleep(5)
            pad.bragi('020812')

    ctypes.WinDLL('winmm').timeBeginPeriod(1)
    pad.bragi('020801030002')
    for fn in (executor, reader, keepalive):
        threading.Thread(target=fn, daemon=True).start()
    print(f'activo: {", ".join(n for n, _ in state["macros"].values())}  (Ctrl+C para salir)', flush=True)
    try:
        while errors.empty():
            time.sleep(1)
            mtime = os.path.getmtime(CONFIG)
            if mtime != state['mtime']:
                state['mtime'] = mtime
                try:
                    state['gap'], state['macros'] = parse(json.load(open(CONFIG, encoding='utf-8')))
                    print('macros.json recargado', flush=True)
                except (ValueError, KeyError, json.JSONDecodeError) as e:
                    print(f'macros.json invalido, sigo con el anterior: {e}', flush=True)
        print(errors.get(), flush=True)
    except KeyboardInterrupt:
        pass
    finally:
        try:
            pad.inject(0)
            pad.bragi('020801030001')
            print('modo hardware restaurado', flush=True)
        except OSError:
            pass


if __name__ == '__main__':
    try:
        main()
    finally:
        if FROZEN:
            input('\nEnter para cerrar')
