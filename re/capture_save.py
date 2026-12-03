"""Waits for iCUE to be closed, relaunches it under Frida with hook_bragi.js and logs SCUF I/O to a JSONL file."""
import json
import os
import subprocess
import sys
import time

import frida

HERE = os.path.dirname(os.path.abspath(__file__))
EXE = r'C:\Program Files\Corsair\Corsair iCUE5 Software\iCUE.exe'
out_path, seconds = os.path.join(HERE, sys.argv[1]), int(sys.argv[2])


def icue_running():
    out = subprocess.run(['tasklist', '/FI', 'IMAGENAME eq iCUE.exe', '/NH'], capture_output=True, text=True).stdout
    return 'icue.exe' in out.lower()


print('esperando a que cierres iCUE...', flush=True)
while icue_running():
    time.sleep(0.5)
time.sleep(2)
out = open(out_path, 'w', encoding='utf-8')
t0 = time.time()


def on_message(msg, _data):
    p = msg['payload'] if msg['type'] == 'send' else msg
    p['ms'] = round((time.time() - t0) * 1000, 1)
    out.write(json.dumps(p) + '\n')
    out.flush()


pid = frida.spawn([EXE])
session = frida.attach(pid)
script = session.create_script(open(os.path.join(HERE, 'hook_bragi.js'), encoding='utf-8').read())
script.on('message', on_message)
script.load()
frida.resume(pid)
print('iCUE relanzado bajo Frida, pid', pid, flush=True)
time.sleep(seconds)
session.detach()
out.close()
print('fin', flush=True)
