"""Attach to running iCUE.exe, log ntdll-level I/O and mark XInput button changes on slot 0."""
import ctypes
import json
import os
import sys
import time

import frida

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, sys.argv[1])
SECONDS = int(sys.argv[2])


class GP(ctypes.Structure):
    _fields_ = [('b', ctypes.c_ushort), ('lt', ctypes.c_ubyte), ('rt', ctypes.c_ubyte),
                ('lx', ctypes.c_short), ('ly', ctypes.c_short), ('rx', ctypes.c_short), ('ry', ctypes.c_short)]


class ST(ctypes.Structure):
    _fields_ = [('pkt', ctypes.c_uint), ('g', GP)]


xi = ctypes.WinDLL('xinput1_4')
ctypes.WinDLL('winmm').timeBeginPeriod(1)
out = open(OUT, 'w', encoding='utf-8')
t0 = time.perf_counter()


def log(p):
    p['ms'] = round((time.perf_counter() - t0) * 1000, 1)
    out.write(json.dumps(p) + '\n')


procs = [p for p in frida.get_local_device().enumerate_processes() if p.name.lower() == 'icue.exe']
if not procs:
    sys.exit('iCUE.exe no esta corriendo')
session = frida.attach(procs[0].pid)
script = session.create_script(open(os.path.join(HERE, 'hook_svc2.js'), encoding='utf-8').read())
script.on('message', lambda m, _d: log(m['payload'] if m['type'] == 'send' else m))
script.load()
print('enganchado pid', procs[0].pid, flush=True)
st = ST()
last = -1
end = time.perf_counter() + SECONDS
while time.perf_counter() < end:
    if xi.XInputGetState(0, ctypes.byref(st)) == 0 and st.g.b != last:
        log({'kind': 'MARK', 'buttons': st.g.b})
        last = st.g.b
    time.sleep(0.001)
session.detach()
out.close()
print('fin', flush=True)
