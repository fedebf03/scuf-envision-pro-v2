// Tracks handles iCUE opens to SCUF/Corsair HID devices via CreateFileW and logs only
// writes on those handles. Makes no extra kernel calls of its own.
const tracked = {};
const pathRe = /vid_2e95|vid_1b1c|corsair|virtualdevice|scuf|vid_045e|xusb|^\\\\\.\\/i;

function hex(p, n) {
  if (p.isNull() || n <= 0) return '';
  const bytes = new Uint8Array(p.readByteArray(Math.min(n, 64)));
  return Array.from(bytes, b => ('0' + b.toString(16)).slice(-2)).join(' ');
}

const kb = Process.getModuleByName('kernelbase.dll');

Interceptor.attach(kb.getExportByName('CreateFileW'), {
  onEnter(a) { this.path = a[0].isNull() ? '' : a[0].readUtf16String(); },
  onLeave(r) {
    if (this.path && pathRe.test(this.path) && r.toInt32() !== -1) {
      tracked[r.toString()] = this.path;
      send({ kind: 'open', h: r.toString(), dev: this.path });
    }
  }
});

Interceptor.attach(kb.getExportByName('CloseHandle'), {
  onEnter(a) { delete tracked[a[0].toString()]; }
});

Interceptor.attach(kb.getExportByName('WriteFile'), {
  onEnter(a) {
    const dev = tracked[a[0].toString()];
    if (dev) send({ kind: 'write', dev: dev, data: hex(a[1], a[2].toInt32()) });
  }
});

Interceptor.attach(kb.getExportByName('DeviceIoControl'), {
  onEnter(a) {
    const dev = tracked[a[0].toString()];
    if (dev) send({ kind: 'ioctl', code: '0x' + a[1].toUInt32().toString(16), dev: dev, data: hex(a[2], a[3].toInt32()) });
  }
});

send({ kind: 'ready' });
