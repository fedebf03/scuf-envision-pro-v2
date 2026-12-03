import frida, sys, time, json
p=[x for x in frida.get_local_device().enumerate_processes() if x.name.lower()=='icue.exe']
if not p: sys.exit('iCUE no corre')
s=frida.attach(p[0].pid); sc=s.create_script(open(sys.argv[1],encoding='utf-8').read())
res=[]; sc.on('message', lambda m,d: res.append(m.get('payload',m))); sc.load()
time.sleep(20); s.detach()
for r in res[:12]: print(json.dumps(r))
