from http.client import HTTPException, HTTPSConnection
import socket
import ssl
import time
from urllib.parse import urljoin

from . import policy
from .policy import Blocked, MAX_REDIRECTS, MAX_RESPONSE, TIMEOUT
from .reader import Reader

class Connection(HTTPSConnection):
    def __init__(self, host, deadline):
        context = ssl.create_default_context(ssl.Purpose.SERVER_AUTH)
        context.minimum_version = ssl.TLSVersion.TLSv1_2
        super().__init__(host, 443, timeout=TIMEOUT, context=context)
        self.deadline = deadline

    def connect(self):
        family, numeric = policy.resolve(self.host)
        raw = socket.socket(family, socket.SOCK_STREAM)
        try:
            raw.settimeout(max(0.1, self.deadline - time.monotonic()))
            raw.connect((numeric, 443))
            self.sock = self._context.wrap_socket(raw, server_hostname=self.host)
        except BaseException:
            raw.close()
            raise

def fetch(url):
    deadline = time.monotonic() + TIMEOUT
    for _ in range(MAX_REDIRECTS + 1):
        if time.monotonic() >= deadline:
            raise Blocked("This site took too long to respond.")
        target = policy.parse(url)
        conn = Connection(target.host, deadline)
        try:
            conn.request(
                "GET",
                target.path,
                headers={
                    "User-Agent": "LumenReader/0.1",
                    "Accept": "text/html, text/plain",
                    "Accept-Encoding": "identity",
                    "Connection": "close",
                },
            )
            with conn.getresponse() as response:
                if response.status in {301, 302, 303, 307, 308}:
                    redirect = response.getheader("Location")
                    if not redirect:
                        raise Blocked("Redirect has no destination.")
                    url = urljoin(target.url, redirect)
                    continue
                if response.status != 200:
                    raise Blocked(f"The site returned HTTP {response.status}.")
                mime = response.headers.get_content_type()
                if mime not in ("text/html", "text/plain") or response.getheader(
                    "Content-Disposition"
                ):
                    raise Blocked("Only text and HTML pages are supported. Downloads are disabled.")
                if response.getheader("Content-Encoding", "identity").lower() != "identity":
                    raise Blocked("Compressed responses are disabled.")
                if response.length is not None and response.length > MAX_RESPONSE:
                    raise Blocked("Page exceeds the 384 KiB limit.")
                body = bytearray()
                while len(body) <= MAX_RESPONSE:
                    if time.monotonic() >= deadline:
                        raise Blocked("The request timed out.")
                    chunk = response.read1(min(8192, MAX_RESPONSE + 1 - len(body)))
                    if not chunk:
                        break
                    body.extend(chunk)
                if len(body) > MAX_RESPONSE:
                    raise Blocked("Page exceeds the 384 KiB limit.")
                return Reader(target.url).render(bytes(body), mime)
        except ssl.SSLError as exc:
            raise Blocked("The TLS connection could not be verified.") from exc
        except (OSError, HTTPException) as exc:
            raise Blocked("Cannot reach this site. Check your connection.") from exc
        finally:
            conn.close()
    raise Blocked("Too many redirects.")
