const ntdll = Process.getModuleByName('ntdll.dll');
Interceptor.attach(ntdll.getExportByName('NtDeviceIoControlFile'), {
  onEnter(a) {
    if (a[5].toUInt32() === 0x22e848) { this.out = a[8]; this.outLen = a[9].toInt32(); this.iosb = a[4]; this.hit = true;
      send({ kind: 'ioctl', h: a[0].toString(), inLen: a[7].toInt32(), outLen: this.outLen }); }
  },
  onLeave(r) {
    if (this.hit) send({ kind: 'ioctl_ret', status: '0x' + (r.toUInt32()).toString(16) });
  }
});
send({ kind: 'ready' });
