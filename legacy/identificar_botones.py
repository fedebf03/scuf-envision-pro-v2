"""Press each extra button (paddles, side buttons...) and name it; saves botones.json for scuf_macros.py."""
import json
import queue
import threading
import time

from scuf_macros import FROZEN, NAMES, Pad, check_icue


def main():
    check_icue()
    pad = Pad()
    presses = queue.Queue()

    def reader():
        prev = 0
        for bits in pad.paddles():
            pressed, prev = bits & ~prev, bits
            bit = 1
            while bit <= pressed:
                if pressed & bit:
                    presses.put(bit)
                bit <<= 1

    def keepalive():
        while True:
            time.sleep(5)
            pad.bragi('020812')

    pad.bragi('020801030002')
    for fn in (reader, keepalive):
        threading.Thread(target=fn, daemon=True).start()
    names = {}
    print('Apreta un boton extra (paleta, lateral...). Ctrl+C para terminar y guardar.\n')
    try:
        while True:
            try:
                bit = presses.get(timeout=0.5)  # timeout so Ctrl+C works on Windows
            except queue.Empty:
                continue
            known = [n for n, b in names.items() if b == bit]
            if known:
                print(f'  ese ya es "{known[0]}" (0x{bit:04x})')
                continue
            name = input(f'  detectado 0x{bit:04x}. Nombre (sin espacios, ej: atras-izq): ').strip()
            while not presses.empty():
                presses.get()
            if name:
                names[name] = bit
                print(f'  guardado "{name}". Siguiente boton...\n')
    except (KeyboardInterrupt, EOFError):
        pass
    finally:
        pad.bragi('020801030001')
    if names:
        json.dump(names, open(NAMES, 'w', encoding='utf-8'), indent=2)
        print(f'\n{len(names)} botones guardados en {NAMES}:')
        for n, b in names.items():
            print(f'  {n:15s} 0x{b:04x}')
        print('Ahora usa esos nombres en macros.json')
    else:
        print('\nno se guardo nada')


if __name__ == '__main__':
    try:
        main()
    finally:
        if FROZEN:
            input('\nEnter para cerrar')
