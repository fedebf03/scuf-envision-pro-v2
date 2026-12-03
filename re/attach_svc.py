"""Attach Frida to CorsairDeviceControlService (needs admin) and log its I/O with press marks."""
import json
import os
import sys
import time

sys.path.append(r'C:\Users\Fede\AppData\Roaming\Python\Python313\site-packages')
import frida  # noqa: E402

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, 'svc_out3.jsonl')
PROMPTS = {
    15: 'En iCUE, CAMBIA la G-key de X a B (y guarda si te lo pide)',
    40: 'En iCUE, VOLVE a poner la G-key en X',
}
SECONDS = 65

procs = [p for p in frida.get_local_device().enumerate_processes() if p.name.lower() == 'corsairdevicecontrolservice.exe']
if not procs:
    raise SystemExit('CorsairDeviceControlService no esta corriendo: abri iCUE primero')

out = open(OUT, 'w', encoding='utf-8')
t0 = time.time()


def log(p):
    p['ms'] = round((time.time() - t0) * 1000, 1)
    out.write(json.dumps(p) + '\n')
    out.flush()


session = frida.attach(procs[0].pid)
script = session.create_script(open(os.path.join(HERE, 'hook_svc2.js'), encoding='utf-8').read())
script.on('message', lambda m, _d: log(m['payload'] if m['type'] == 'send' else m))
script.load()
print(f'Enganchado al servicio (pid {procs[0].pid}). Espera las instrucciones.', flush=True)
for s in range(1, SECONDS + 1):
    time.sleep(1)
    if s in PROMPTS:
        log({'kind': 'MARK', 'sec': s})
        print(f'   >>> {PROMPTS[s]} ({s} s)', flush=True)
session.detach()
out.close()
print('Listo. Ya podes cerrar esta ventana.')
