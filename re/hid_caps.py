"""Lists every HID interface of VID 2E95 with its usage page, usage and report sizes (read-only)."""
import ctypes
import uuid
from ctypes import wintypes

hid = ctypes.WinDLL('hid')
cfg = ctypes.WinDLL('cfgmgr32')
k32 = ctypes.WinDLL('kernel32', use_last_error=True)
k32.CreateFileW.restype = wintypes.HANDLE
k32.CreateFileW.argtypes = [wintypes.LPCWSTR, wintypes.DWORD, wintypes.DWORD, wintypes.LPVOID, wintypes.DWORD, wintypes.DWORD, wintypes.HANDLE]


class GUID(ctypes.Structure):
    _fields_ = [('b', ctypes.c_byte * 16)]


class CAPS(ctypes.Structure):
    _fields_ = [('Usage', ctypes.c_ushort), ('UsagePage', ctypes.c_ushort), ('In', ctypes.c_ushort),
                ('Out', ctypes.c_ushort), ('Feat', ctypes.c_ushort), ('r', ctypes.c_ushort * 17),
                ('n', ctypes.c_ushort * 10)]


g = GUID()
hid.HidD_GetHidGuid(ctypes.byref(g))
size = wintypes.ULONG()
cfg.CM_Get_Device_Interface_List_SizeW(ctypes.byref(size), ctypes.byref(g), None, 0)
buf = ctypes.create_unicode_buffer(size.value)
cfg.CM_Get_Device_Interface_ListW(ctypes.byref(g), None, buf, size.value, 0)
for path in ctypes.wstring_at(ctypes.addressof(buf), size.value).split('\0'):
    if 'vid_2e95' not in path.lower():
        continue
    h = k32.CreateFileW(path, 0, 3, None, 3, 0, None)
    if h in (None, wintypes.HANDLE(-1).value):
        print('no abre', path, ctypes.get_last_error())
        continue
    pp = ctypes.c_void_p()
    caps = CAPS()
    if hid.HidD_GetPreparsedData(h, ctypes.byref(pp)):
        hid.HidP_GetCaps(pp, ctypes.byref(caps))
        hid.HidD_FreePreparsedData(pp)
    k32.CloseHandle(h)
    print(f'page {caps.UsagePage:04x} usage {caps.Usage:04x} in {caps.In:3} out {caps.Out:3} feat {caps.Feat:3}  {path}')
