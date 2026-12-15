import struct

CLIENT = bytes.fromhex("02 4c 55 4d 45 01")
SERVER = bytes.fromhex("02 4c 55 4d 45 02")
PROTOCOL = b"\x88\xb5"
MAGIC = b"LMW1"
PACKET = struct.Struct("<6s6s2s4sIHH")
LENGTH = struct.Struct("!I")
FRAGMENT = 1400
MAX_REQUEST = 512
MAX_FRAME = 1514
DRIVERS = {
    "e1000": "Intel 82540EM",
    "rtl8139": "Realtek RTL8139",
    "virtio-net-pci": "Virtio Ethernet",
}
CARDS = tuple(DRIVERS)

def devices(name, card):
    if card not in CARDS:
        raise ValueError("Unsupported private Ethernet device")
    return [
        "-chardev",
        f"pipe,id=fromguest,path={name}-requests",
        "-chardev",
        f"pipe,id=toguest,path={name}-replies",
        "-netdev",
        "hubport,id=isolated,hubid=0",
        "-device",
        f"{card},netdev=isolated,mac={CLIENT.hex(':')},romfile=",
        "-object",
        "filter-redirector,id=requests,netdev=isolated,queue=rx,outdev=fromguest",
        "-object",
        "filter-redirector,id=replies,netdev=isolated,queue=tx,indev=toguest",
        "-fw_cfg",
        "name=opt/lumen/web,string=2",
    ]

def decode(frame):
    if not 60 <= len(frame) <= MAX_FRAME:
        return None
    target, source, kind, magic, serial, count, offset = PACKET.unpack_from(frame)
    if (target, source, kind, magic) != (SERVER, CLIENT, PROTOCOL, MAGIC):
        return None
    if offset or not 1 <= count <= MAX_REQUEST:
        return None
    end = PACKET.size + count
    if len(frame) != max(60, end) or any(frame[end:]):
        return None
    return serial, frame[PACKET.size : end]

def encode(serial, reply):
    for offset in range(0, len(reply), FRAGMENT):
        head = PACKET.pack(CLIENT, SERVER, PROTOCOL, MAGIC, serial, len(reply), offset)
        frame = (head + reply[offset : offset + FRAGMENT]).ljust(60, b"\0")
        yield LENGTH.pack(len(frame)) + frame

def serve(incoming, outgoing, gateway, read, write):
    while True:
        (size,) = LENGTH.unpack(read(incoming, LENGTH.size))
        if not 1 <= size <= MAX_FRAME:
            return
        parsed = decode(read(incoming, size))
        if parsed is None:
            continue
        serial, data = parsed
        for packet in encode(serial, gateway.reply(data)):
            write(outgoing, packet)
