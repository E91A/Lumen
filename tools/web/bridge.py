import ctypes
from contextlib import ExitStack
from ctypes import wintypes
import secrets
import struct
import threading
import time

from . import link
from .https import fetch
from .policy import Blocked, MAX_PAGE, parse
from .uplink import route_kind

MAGIC = link.MAGIC
HEADER = struct.Struct("<4sIH")
LIMIT = link.MAX_REQUEST

def read_exact(pipe, count):
    data = bytearray()
    while len(data) < count:
        part = pipe.read(count - len(data))
        if not part:
            raise EOFError
        data.extend(part)
    return bytes(data)

def write_exact(pipe, data):
    packet = memoryview(data)
    while packet:
        n = pipe.write(packet)
        if not n:
            raise EOFError
        packet = packet[n:]

def confirm_peer(pipe, expected_pid):
    import msvcrt

    get_pid = ctypes.WinDLL("kernel32.dll", winmode=0x800).GetNamedPipeServerProcessId
    get_pid.argtypes = [wintypes.HANDLE, ctypes.POINTER(wintypes.DWORD)]
    get_pid.restype = wintypes.BOOL
    server = wintypes.DWORD()
    if (
        not get_pid(msvcrt.get_osfhandle(pipe.fileno()), ctypes.byref(server))
        or server.value != expected_pid
    ):
        raise PermissionError("The private channel does not belong to this VM.")

class Gateway:
    def __init__(self, loader=fetch, link=route_kind):
        self.loader = loader
        self.link = link
        self.enabled = False
        self.last = 0.0

    def request(self, data: bytes):
        if not 0 < len(data) <= LIMIT or any(c < 32 or c > 126 for c in data):
            raise Blocked("Invalid request.")
        request = data.decode("ascii")
        if request in {"HELLO", "ON", "OFF"}:
            if request == "ON":
                self.enabled = True
            elif request == "OFF":
                self.enabled = False
            return f"STATUS\t{int(self.enabled)}\t{self.link()}\n".encode("ascii")
        if not self.enabled or not request.startswith("GET "):
            raise Blocked("Web access is off.")
        now = time.monotonic()
        if now - self.last < 0.4:
            raise Blocked("Please wait before opening another page.")
        self.last = now
        return self.loader(parse(request[4:]).url)

    def reply(self, data):
        try:
            reply = self.request(data)
        except Blocked as error:
            reply = f"ERROR\t{error}\n".encode("ascii", "replace")
        except (OSError, ValueError, AssertionError, RecursionError):
            reply = b"ERROR\tUnable to read this page.\n"
        if not 0 < len(reply) <= MAX_PAGE:
            reply = b"ERROR\tPage exceeds the display budget.\n"
        return reply

    def serve(self, pipe):
        while True:
            prefix = read_exact(pipe, len(MAGIC))
            skipped = 0
            while prefix != MAGIC:
                prefix = prefix[1:] + read_exact(pipe, 1)
                skipped += 1
                if skipped > 65536:
                    return
            _, serial, count = HEADER.unpack(prefix + read_exact(pipe, HEADER.size - len(MAGIC)))
            if not 0 < count <= LIMIT:
                return
            reply = self.reply(read_exact(pipe, count))
            write_exact(pipe, HEADER.pack(MAGIC, serial, len(reply)) + reply)

class Channel:
    def __init__(self, backend=None, transport="e1000"):
        self.transport = transport
        self.name = "lumen-" + secrets.token_hex(24)
        self.gateway = backend or Gateway()

    def arguments(self):
        if self.transport != "serial":
            return link.devices(self.name, self.transport)
        return [
            "-chardev",
            f"pipe,id=web,path={self.name}",
            "-serial",
            "chardev:web",
            "-fw_cfg",
            "name=opt/lumen/web,string=1",
        ]

    @staticmethod
    def _open(proc, name):
        deadline = time.monotonic() + 15
        while proc.poll() is None and time.monotonic() < deadline:
            try:
                pipe = open(r"\\.\pipe" + "\\" + name, "r+b", buffering=0)
            except FileNotFoundError:
                time.sleep(0.02)
                continue
            try:
                confirm_peer(pipe, proc.pid)
            except BaseException:
                pipe.close()
                raise
            return pipe
        raise RuntimeError("The private network channel failed to start.")

    def attach(self, proc):
        pipes = ExitStack()
        try:
            suffixes = ("",) if self.transport == "serial" else ("-requests", "-replies")
            handles = [
                pipes.enter_context(self._open(proc, self.name + suffix)) for suffix in suffixes
            ]
            thread = threading.Thread(
                target=self._serve, args=(pipes, handles), name="LumenReader", daemon=True
            )
            thread.start()
        except BaseException:
            pipes.close()
            raise

    def _serve(self, pipes, handles):
        with pipes:
            try:
                if self.transport == "serial":
                    self.gateway.serve(handles[0])
                else:
                    link.serve(*handles, self.gateway, read_exact, write_exact)
            except (EOFError, OSError):
                pass
