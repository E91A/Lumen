import ctypes
import os

CHOICES = ("auto", "whpx", "tcg")

def available():
    if os.name != "nt":
        return False
    try:
        api = ctypes.WinDLL("WinHvPlatform.dll", winmode=0x800)
        query = api.WHvGetCapability
        query.argtypes = [
            ctypes.c_uint32,
            ctypes.c_void_p,
            ctypes.c_uint32,
            ctypes.POINTER(ctypes.c_uint32),
        ]
        query.restype = ctypes.c_int32
        present, written = ctypes.c_uint32(), ctypes.c_uint32()
        size = ctypes.sizeof(present)
        result = query(0, ctypes.byref(present), size, ctypes.byref(written))
        return result == 0 and written.value == size and present.value == 1
    except (AttributeError, OSError):
        return False

def choose(request):
    if request not in CHOICES:
        raise ValueError("Unsupported CPU accelerator")
    if request == "tcg":
        return "tcg"
    if available():
        return "whpx"
    if request == "whpx":
        raise RuntimeError(
            "The Windows hypervisor is unavailable. Use --accel tcg for software emulation."
        )
    return "tcg"

def cpu(accelerator):
    if accelerator == "whpx":
        return "host"
    if accelerator == "tcg":
        return "Haswell-noTSX,-pcid,-invpcid,-tsc-deadline"
    raise ValueError("Select an accelerator before building a VM command")
