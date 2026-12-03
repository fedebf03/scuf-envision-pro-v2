import json
import sys
import time

import frida

exe, script_path, out_path, seconds = sys.argv[1], sys.argv[2], sys.argv[3], int(sys.argv[4])
out = open(out_path, 'w', encoding='utf-8')
t0 = time.time()


def on_message(msg, _data):
    p = msg['payload'] if msg['type'] == 'send' else msg
    p['ms'] = round((time.time() - t0) * 1000, 1)
    out.write(json.dumps(p) + '\n')
    out.flush()


pid = frida.spawn([exe])
session = frida.attach(pid)
script = session.create_script(open(script_path, encoding='utf-8').read())
script.on('message', on_message)
script.load()
frida.resume(pid)
print('iCUE lanzado pid', pid, flush=True)
time.sleep(seconds)
session.detach()
out.close()
print('fin', flush=True)
