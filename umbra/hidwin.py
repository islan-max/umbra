"""Tiny Windows HID access via ctypes (stdlib only)."""
import ctypes as C
from ctypes import wintypes as W

hid = C.WinDLL("hid", use_last_error=True)
setupapi = C.WinDLL("setupapi", use_last_error=True)
k32 = C.WinDLL("kernel32", use_last_error=True)


class GUID(C.Structure):
    _fields_ = [("d1", W.DWORD), ("d2", W.WORD), ("d3", W.WORD), ("d4", C.c_ubyte * 8)]


class IFDATA(C.Structure):
    _fields_ = [("cbSize", W.DWORD), ("guid", GUID), ("flags", W.DWORD), ("reserved", C.c_void_p)]


class CAPS(C.Structure):
    _fields_ = [("Usage", W.USHORT), ("UsagePage", W.USHORT), ("InputLen", W.USHORT),
                ("OutputLen", W.USHORT), ("FeatureLen", W.USHORT), ("Reserved", W.USHORT * 17),
                ("rest", W.USHORT * 10)]


setupapi.SetupDiGetClassDevsW.restype = C.c_void_p
setupapi.SetupDiGetClassDevsW.argtypes = [C.POINTER(GUID), W.LPCWSTR, W.HWND, W.DWORD]
setupapi.SetupDiEnumDeviceInterfaces.argtypes = [C.c_void_p, C.c_void_p, C.POINTER(GUID), W.DWORD, C.POINTER(IFDATA)]
setupapi.SetupDiGetDeviceInterfaceDetailW.argtypes = [C.c_void_p, C.POINTER(IFDATA), C.c_void_p, W.DWORD, C.POINTER(W.DWORD), C.c_void_p]
setupapi.SetupDiDestroyDeviceInfoList.argtypes = [C.c_void_p]
k32.CreateFileW.restype = W.HANDLE
k32.CreateFileW.argtypes = [W.LPCWSTR, W.DWORD, W.DWORD, C.c_void_p, W.DWORD, W.DWORD, W.HANDLE]
k32.CloseHandle.argtypes = [W.HANDLE]
k32.ReadFile.argtypes = [W.HANDLE, C.c_void_p, W.DWORD, C.POINTER(W.DWORD), C.c_void_p]
hid.HidD_GetPreparsedData.argtypes = [W.HANDLE, C.POINTER(C.c_void_p)]
hid.HidD_FreePreparsedData.argtypes = [C.c_void_p]
hid.HidP_GetCaps.argtypes = [C.c_void_p, C.POINTER(CAPS)]
hid.HidD_SetFeature.argtypes = [W.HANDLE, C.c_void_p, W.ULONG]
hid.HidD_SetFeature.restype = W.BOOLEAN

INVALID = W.HANDLE(-1).value
READ = 0x80000000
READ_WRITE = 0xC0000000


def paths():
    """Device paths of every present HID interface."""
    g = GUID()
    hid.HidD_GetHidGuid(C.byref(g))
    h = setupapi.SetupDiGetClassDevsW(C.byref(g), None, None, 0x12)
    i = 0
    try:
        while True:
            d = IFDATA()
            d.cbSize = C.sizeof(IFDATA)
            if not setupapi.SetupDiEnumDeviceInterfaces(h, None, C.byref(g), i, C.byref(d)):
                break
            need = W.DWORD()
            setupapi.SetupDiGetDeviceInterfaceDetailW(h, C.byref(d), None, 0, C.byref(need), None)
            buf = C.create_string_buffer(need.value)
            C.cast(buf, C.POINTER(W.DWORD))[0] = 8 if C.sizeof(C.c_void_p) == 8 else 6
            if setupapi.SetupDiGetDeviceInterfaceDetailW(h, C.byref(d), buf, need, None, None):
                yield C.wstring_at(C.addressof(buf) + 4)
            i += 1
    finally:
        setupapi.SetupDiDestroyDeviceInfoList(h)


def open_path(path, access=READ_WRITE):
    h = k32.CreateFileW(path, access, 3, None, 3, 0, None)
    return None if h == INVALID else h


def describe(vid, pid):
    """Interfaces of one device, with usage page and report sizes."""
    tag = "vid_%04x&pid_%04x" % (vid, pid)
    out = []
    for p in paths():
        if tag not in p.lower():
            continue
        h = open_path(p, 0)
        if h is None:
            continue
        pp = C.c_void_p()
        caps = CAPS()
        if hid.HidD_GetPreparsedData(h, C.byref(pp)):
            hid.HidP_GetCaps(pp, C.byref(caps))
            hid.HidD_FreePreparsedData(pp)
        k32.CloseHandle(h)
        out.append(dict(path=p, usage_page=caps.UsagePage, input=caps.InputLen, feature=caps.FeatureLen))
    return out


def set_feature(h, data):
    buf = (C.c_ubyte * len(data))(*data)
    return bool(hid.HidD_SetFeature(h, buf, len(buf)))


def read(h, length):
    """Blocking input report read. Returns None when the device goes away."""
    buf = (C.c_ubyte * length)()
    n = W.DWORD()
    if not k32.ReadFile(h, buf, length, C.byref(n), None):
        return None
    return bytes(buf[: n.value])
