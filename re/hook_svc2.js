// Logs every NtCreateFile name and every NtWriteFile / NtDeviceIoControlFile call (handle,
// code, first bytes) at the ntdll layer. No extra kernel calls of its own.
const ntdll = Process.getModuleByName('ntdll.dll');

function hex(p, n) {
  if (p.isNull() || n <= 0) return '';
  try {
    const bytes = new Uint8Array(p.readByteArray(Math.min(n, 48)));
    return Array.from(bytes, b => ('0' + b.toString(16)).slice(-2)).join(' ');
  } catch (e) { return '?'; }
}

Interceptor.attach(ntdll.getExportByName('NtCreateFile'), {
  onEnter(a) {
    this.ph = a[0];
    this.name = '';
    try {
      const oa = a[2];
      const us = oa.add(Process.pointerSize === 8 ? 16 : 8).readPointer();
      const len = us.readU16();
      this.name = us.add(Process.pointerSize).readPointer().readUtf16String(len / 2);
    } catch (e) {}
  },
  onLeave(r) {
    if (r.toInt32() === 0 && !/\.(dll|mui|log|json|db|dat|tmp|cfg|ini)$/i.test(this.name))
      send({ kind: 'open', h: this.ph.readPointer().toString(), dev: this.name });
  }
});

Interceptor.attach(ntdll.getExportByName('NtWriteFile'), {
  onEnter(a) { send({ kind: 'write', h: a[0].toString(), len: a[6].toInt32(), data: hex(a[5], a[6].toInt32()) }); }
});

Interceptor.attach(ntdll.getExportByName('NtDeviceIoControlFile'), {
  onEnter(a) {
    const code = a[5].toUInt32();
    if (code === 0x229354 || code === 0x225358) return; // CorsairLLAccess port I/O (RAM RGB over SMBus)
    send({ kind: 'ioctl', h: a[0].toString(), code: '0x' + a[5].toUInt32().toString(16), len: a[7].toInt32(), data: hex(a[6], a[7].toInt32()) });
  }
});

send({ kind: 'ready' });
