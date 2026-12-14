from html.parser import HTMLParser
from urllib.parse import urljoin

from .policy import Blocked, MAX_PAGE, parse

HIDDEN = {
    "script",
    "style",
    "noscript",
    "svg",
    "template",
    "iframe",
    "object",
    "canvas",
    "form",
    "video",
    "audio",
    "select",
    "textarea",
}
BLOCKS = {
    "p",
    "div",
    "article",
    "section",
    "li",
    "tr",
    "ul",
    "ol",
    "main",
    "header",
    "footer",
    "br",
    "blockquote",
    "pre",
    "hr",
    "aside",
    "nav",
    "table",
}
HEADINGS = {"h1", "h2", "h3", "h4", "h5", "h6", "title"}

def clean(text):
    return " ".join(
        "".join(
            c if 32 <= ord(c) < 127 or 160 <= ord(c) <= 255 or c in "…→←↑↓×÷−·—–‘’“”•✓" else " "
            for c in text
        ).split()
    )

class Reader(HTMLParser):
    def __init__(self, base: str):
        super().__init__(convert_charrefs=True)
        self.base = base
        self.hidden = []
        self.pending = []
        self.records = []
        self.heading = False
        self.href = None
        self.size = 0

    def flush(self):
        value = clean("".join(self.pending))
        self.pending.clear()
        if not value:
            return
        if self.href:
            self.add(f"L\t{self.href}\t{value[:150]}")
        else:
            tag = "H" if self.heading else "P"
            for i in range(0, min(len(value), MAX_PAGE), 440):
                self.add(f"{tag}\t{value[i : i + 440]}")

    def add(self, line):
        if line.startswith("H\t") and self.records and self.records[-1] == line:
            return
        length = len(line.encode("utf-8")) + 1
        if self.size + length < MAX_PAGE - 720 and len(self.records) < 175:
            self.records.append(line)
            self.size += length

    def handle_starttag(self, tag, attrs):
        if tag in HIDDEN:
            self.hidden.append(tag)
            return
        if self.hidden:
            return
        if tag in HEADINGS or tag in BLOCKS or tag == "a":
            self.flush()
        if tag in HEADINGS:
            self.heading = True
        if tag == "a":
            self.href = None
            raw = dict(attrs).get("href")
            if raw and not raw.startswith("#") and len(raw) <= 480:
                try:
                    self.href = parse(urljoin(self.base, raw)).url
                except (Blocked, ValueError):
                    pass

    def handle_endtag(self, tag):
        if self.hidden:
            if self.hidden[-1] == tag:
                self.hidden.pop()
            return
        if tag in HEADINGS or tag in BLOCKS or tag == "a":
            self.flush()
        if tag in HEADINGS:
            self.heading = False
        if tag == "a":
            self.href = None

    def handle_data(self, data):
        if not self.hidden:
            self.pending.append(data)

    def render(self, body: bytes, mime: str) -> bytes:
        text = body.decode("utf-8", "replace")
        if mime == "text/plain":
            for line in text.splitlines()[:175]:
                self.handle_data(line)
                self.flush()
        else:
            self.feed(text)
            self.close()
            self.flush()
        if not self.records:
            self.add("P\tNo readable text. This site may require scripts.")
        return ("\n".join([f"PAGE\t{self.base}", *self.records]) + "\n").encode("utf-8")
