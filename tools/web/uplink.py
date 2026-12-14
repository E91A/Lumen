import ctypes
from ctypes import wintypes
import os
import socket
import sys

from .wifi import signal

class Interface(ctypes.Structure):
    _fields_ = [
        ("name", wintypes.WCHAR * 256),
        ("index", wintypes.DWORD),
        ("kind", wintypes.DWORD),
        ("mtu", wintypes.DWORD),
        ("speed", wintypes.DWORD),
        ("address_length", wintypes.DWORD),
        ("address", wintypes.BYTE * 8),
        ("state_and_counters", wintypes.DWORD * 16),
        ("description", wintypes.BYTE * 256),
    ]

def route_kind():
    if os.name != "nt":
        return "host"
    api = ctypes.WinDLL("iphlpapi.dll", winmode=0x800)
    api.GetBestInterface.argtypes = [wintypes.DWORD, ctypes.POINTER(wintypes.DWORD)]
    api.GetBestInterface.restype = wintypes.DWORD
    api.GetIfEntry.argtypes = [ctypes.POINTER(Interface)]
    api.GetIfEntry.restype = wintypes.DWORD
    index = wintypes.DWORD()

    destination = int.from_bytes(socket.inet_aton("192.0.2.1"), sys.byteorder)
    if api.GetBestInterface(destination, ctypes.byref(index)):
        return "unknown"
    row = Interface(index=index.value)
    if api.GetIfEntry(ctypes.byref(row)):
        return "unknown"
    if row.kind == 71:
        quality = signal(index.value)
        return "wifi" if quality is None else f"wifi\t{quality}"
    return {6: "ethernet", 131: "tunnel", 243: "mobile", 244: "mobile"}.get(row.kind, "host")
