import ctypes
from ctypes import wintypes
import os

QUALITY = 19
GUID = ctypes.c_uint32 * 4

class QualityHeader(ctypes.Structure):
    _fields_ = [
        ("phy", wintypes.DWORD),
        ("percent", wintypes.DWORD),
        ("rx", wintypes.DWORD),
        ("tx", wintypes.DWORD),
        ("mlo", wintypes.BOOL),
        ("links", wintypes.DWORD),
    ]

def _guid(index):
    helper = ctypes.WinDLL("iphlpapi.dll", winmode=0x800)
    to_luid = helper.ConvertInterfaceIndexToLuid
    to_luid.argtypes = [wintypes.DWORD, ctypes.POINTER(ctypes.c_uint64)]
    to_luid.restype = wintypes.DWORD
    to_guid = helper.ConvertInterfaceLuidToGuid
    to_guid.argtypes = [ctypes.POINTER(ctypes.c_uint64), ctypes.POINTER(GUID)]
    to_guid.restype = wintypes.DWORD
    luid = ctypes.c_uint64()
    result = GUID()
    if to_luid(index, ctypes.byref(luid)) or to_guid(ctypes.byref(luid), ctypes.byref(result)):
        return None
    return result

def _query(guid):
    api = ctypes.WinDLL("wlanapi.dll", winmode=0x800)
    dword, ptr, handle = wintypes.DWORD, ctypes.c_void_p, wintypes.HANDLE
    api.WlanOpenHandle.argtypes = [dword, ptr, ctypes.POINTER(dword), ctypes.POINTER(handle)]
    api.WlanOpenHandle.restype = dword
    api.WlanCloseHandle.argtypes = [handle, ptr]
    api.WlanCloseHandle.restype = dword
    api.WlanQueryInterface.argtypes = [
        handle,
        ctypes.POINTER(GUID),
        dword,
        ptr,
        ctypes.POINTER(dword),
        ctypes.POINTER(ptr),
        ptr,
    ]
    api.WlanQueryInterface.restype = dword
    api.WlanFreeMemory.argtypes = [ptr]
    api.WlanFreeMemory.restype = None
    connection, version = handle(), dword()
    if api.WlanOpenHandle(2, None, ctypes.byref(version), ctypes.byref(connection)):
        return None
    try:
        data, length = ptr(), dword()
        if api.WlanQueryInterface(
            connection,
            ctypes.byref(guid),
            QUALITY,
            None,
            ctypes.byref(length),
            ctypes.byref(data),
            None,
        ):
            return None
        try:
            if not data.value or length.value < ctypes.sizeof(QualityHeader):
                return None
            strength = QualityHeader.from_address(data.value).percent
            return strength if 0 <= strength <= 100 else None
        finally:
            if data.value:
                api.WlanFreeMemory(data)
    finally:
        api.WlanCloseHandle(connection, None)

def signal(index):
    if os.name != "nt":
        return None
    try:
        guid = _guid(index)
        return _query(guid) if guid is not None else None
    except (OSError, AttributeError):
        return None
