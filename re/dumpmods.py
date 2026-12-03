import struct
import sys

data = open(sys.argv[1], 'rb').read()
target = int(sys.argv[2], 16)
print('firma', data[:8])
t = 0x2000
f = struct.unpack_from('<18I', data, t)
drv_off, drv_cnt, pool_off = f[12], f[13], f[14]
print('drivers', drv_cnt, 'offset', hex(drv_off))


def name_at(off):
    n = struct.unpack_from('<I', data, off)[0]
    if n == 0 or n > 512:
        return None
    try:
        return data[off + 4: off + 4 + n * 2].decode('utf-16-le')
    except UnicodeDecodeError:
        return None


for stride in range(0x40, 0x200, 8):
    mods = []
    ok = True
    for i in range(drv_cnt):
        e = drv_off + i * stride
        nm = name_at(struct.unpack_from('<I', data, e)[0])
        if nm is None:
            ok = False
            break
        base = struct.unpack_from('<Q', data, e + 8 + 0x30)[0]
        size = struct.unpack_from('<I', data, e + 8 + 0x40)[0]
        mods.append((nm, base, size))
    if ok:
        print('stride', hex(stride))
        hit = [m for m in mods if m[1] <= target < m[1] + m[2]]
        for nm, base, size in hit:
            print('FALLA EN:', nm, hex(base), '+', hex(target - base))
        for nm, base, size in mods:
            if any(k in nm.lower() for k in ('scuf', 'corsair', 'vigem', 'frida', 'xusb', 'hid')):
                print('  ', nm, hex(base), hex(size))
        break
else:
    print('no pude parsear la lista de drivers')
