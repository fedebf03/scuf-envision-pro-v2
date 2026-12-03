// Logs all I/O iCUE does on SCUF handles (VID 2E95 / ScufOneCtl0): opens, writes, reads, IOCTLs, full data.
const ntdll = Process.getModuleByName('ntdll.dll');
const tracked = new Map(); // handle -> device name

function hex(p, n) {
  if (p.isNull() || n <= 0) return '';
  try {
    const bytes = new Uint8Array(p.readByteArray(Math.min(n, 128)));
    return Array.from(bytes, b => ('0' + b.toString(16)).slice(-2)).join(' ');
  } catch (e) { return '?'; }
}

function dev(h) {
  const name = tracked.get(h.toString());
  if (!name) return null;
  const m = /col0\d/i.exec(name);
  return m ? m[0].toLowerCase() : (/scufone/i.test(name) ? 'ctl' : name.slice(-40));
}

Interceptor.attach(ntdll.getExportByName('NtCreateFile'), {
  onEnter(a) {
    this.ph = a[0];
    this.name = '';
    try {
      const us = a[2].add(16).readPointer();
      this.name = us.add(8).readPointer().readUtf16String(us.readU16() / 2);
    } catch (e) {}
  },
  onLeave(r) {
    if (r.toInt32() === 0 && /2e95|scufone/i.test(this.name)) {
      const h = this.ph.readPointer().toString();
      tracked.set(h, this.name);
      send({ kind: 'open', h, dev: dev(ptr(h)), name: this.name });
    }
  }
});

Interceptor.attach(ntdll.getExportByName('NtClose'), {
  onEnter(a) {
    const h = a[0].toString();
    if (tracked.has(h)) { send({ kind: 'close', h, dev: dev(a[0]) }); tracked.delete(h); }
  }
});

Interceptor.attach(ntdll.getExportByName('NtWriteFile'), {
  onEnter(a) {
    const d = dev(a[0]);
    if (d) send({ kind: 'write', dev: d, len: a[6].toInt32(), data: hex(a[5], a[6].toInt32()) });
  }
});

Interceptor.attach(ntdll.getExportByName('NtReadFile'), {
  onEnter(a) { this.d = dev(a[0]); this.buf = a[5]; this.len = a[6].toInt32(); },
  onLeave(r) {
    if (!this.d) return;
    const st = r.toUInt32(), d = this.d, buf = this.buf, len = this.len;
    if (st === 0) send({ kind: 'read', dev: d, data: hex(buf, len) });
    else if (st === 0x103) setTimeout(() => send({ kind: 'read_late', dev: d, data: hex(buf, len) }), 15);
  }
});

Interceptor.attach(ntdll.getExportByName('NtDeviceIoControlFile'), {
  onEnter(a) {
    this.d = dev(a[0]);
    if (!this.d) return;
    this.code = '0x' + a[5].toUInt32().toString(16);
    this.out = a[8]; this.outLen = a[9].toInt32();
    send({ kind: 'ioctl', dev: this.d, code: this.code, data: hex(a[6], a[7].toInt32()) });
  },
  onLeave(r) {
    if (this.d && r.toUInt32() === 0 && this.outLen > 0)
      send({ kind: 'ioctl_out', dev: this.d, code: this.code, data: hex(this.out, this.outLen) });
  }
});

send({ kind: 'ready' });
