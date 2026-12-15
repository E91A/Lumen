from dataclasses import dataclass
import ipaddress
import re
import socket
from urllib.parse import urlsplit, urlunsplit

from . import privacy

MAX_URL = 480
MAX_RESPONSE = 384 * 1024
MAX_PAGE = 12 * 1024
MAX_REDIRECTS = 3
TIMEOUT = 8.0
LABEL = re.compile(r"[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?\Z", re.ASCII)

class Blocked(ValueError):
    pass

@dataclass(frozen=True)
class Target:
    host: str
    path: str
    url: str

def parse(raw: str) -> Target:
    if not raw or len(raw) > MAX_URL or not raw.isascii():
        raise Blocked("Use an ASCII web address up to 480 characters.")
    if any(ord(c) < 33 or ord(c) > 126 or c in '\\<>"' for c in raw):
        raise Blocked("This address contains invalid characters.")
    try:
        split = urlsplit(raw)
        host = (split.hostname or "").lower()
        if split.scheme != "https" or not host or split.netloc.lower() not in (host, host + ":443"):
            raise Blocked("Only HTTPS on port 443 is permitted. Remove login details.")
    except ValueError as exc:
        raise Blocked("Use an HTTPS address without login details or a custom port.") from exc
    parts = host.split(".")
    if len(host) > 253 or len(parts) < 2 or any(not LABEL.fullmatch(x) for x in parts):
        raise Blocked("A public domain name is required.")
    if not parts[-1].isalpha() or len(parts[-1]) < 2 or any(p.startswith("xn--") for p in parts):
        raise Blocked("Numeric and internationalized host names are disabled.")
    if parts[-1] in {
        "localhost",
        "local",
        "internal",
        "lan",
        "corp",
        "home",
        "test",
        "arpa",
        "onion",
        "invalid",
    }:
        raise Blocked("Local network names are disabled.")
    path = split.path or "/"
    if path.startswith("//"):
        raise Blocked("Ambiguous request path.")
    if privacy.blocked(host) or privacy.beacon(host, path):
        raise Blocked("Tracking protection blocked this address.")
    query = privacy.clean_query(split.query)
    url = urlunsplit(("https", host, path, query, ""))
    if len(url) > MAX_URL:
        raise Blocked("Address is too long.")
    return Target(host, path + ("?" + query if query else ""), url)

def resolve(host: str) -> tuple[int, str]:
    if privacy.blocked(host):
        raise Blocked("Tracking protection blocked this address.")
    addresses = []
    for family, _, _, canonical, address in socket.getaddrinfo(
        host + ".",
        443,
        type=socket.SOCK_STREAM,
        proto=socket.IPPROTO_TCP,
        flags=socket.AI_CANONNAME,
    ):
        if canonical:
            name = canonical.removesuffix(".").lower()
            labels = name.split(".")
            if len(name) > 253 or not name.isascii() or any(not LABEL.fullmatch(x) for x in labels):
                raise Blocked("Invalid canonical name.")
            if privacy.blocked(name):
                raise Blocked("Tracking protection blocked this address.")
        ip = ipaddress.ip_address(address[0])
        if (
            family not in (socket.AF_INET, socket.AF_INET6)
            or not ip.is_global
            or ip.is_multicast
            or ip.is_reserved
            or ip.is_loopback
            or ip.is_link_local
            or ip.is_unspecified
            or getattr(ip, "ipv4_mapped", None)
            or getattr(ip, "sixtofour", None)
            or getattr(ip, "teredo", None)
            or "%" in address[0]
            or (ip.version == 6 and ip not in ipaddress.ip_network("2000::/3"))
        ):
            raise Blocked("Destination is outside the public web.")
        addresses.append((family, str(ip)))
    if not addresses:
        raise Blocked("Could not resolve this site.")
    return min(addresses, key=lambda addr: addr[0] != socket.AF_INET)
