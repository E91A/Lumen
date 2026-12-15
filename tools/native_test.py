import argparse
import time

from optical import ISO
from vm import Guest
from web.link import CARDS, DRIVERS

def check(card, live):
    with Guest(image=ISO, native=card, sound="off") as g:
        g.wait("SETUP page=Welcome", timeout=140)
        g.key("down")
        g.key("ret")
        g.wait("DESKTOP ready", timeout=90)
        driver = DRIVERS[card]
        g.wait("READER transport=" + driver)
        g.wait("READER native=ipv4/https tls=1.3,1.2")
        g.wait("READER response=status")
        try:
            g.key("ctrl", "b")
            g.wait("focus=Some(Browser)")
            time.sleep(0.65)
            g.key("ctrl", "l")
            before = len(g.log())
            g.type_text("127.0.0.1")
            time.sleep(0.5)
            if "READER response=" in g.log()[before:] or "NETWORK ready_kib=" in g.log():
                raise AssertionError("Browser contacted the network before Enter")
            g.move(1044 - 1153, 151 - 655)
            before = len(g.log())
            g.key("ret")
            g.wait("READER response=status", after=before, timeout=16)
            g.wait("NETWORK ready_kib=512", after=before, timeout=16)
            g.wait("READER response=error", after=before, timeout=12)
            if "NETWORK idle_kib=" in g.log()[before:]:
                raise AssertionError("A rejected local address reserved transfer memory")
            if live:
                g.key("ctrl", "l")
                g.type_text("www.iana.org")
                before = len(g.log())
                g.key("ret")
                g.wait("READER response=", after=before, timeout=70)
                if "READER response=page" not in g.log()[before:]:
                    raise AssertionError("Native HTTPS failed.\n" + g.log()[-1250:])
                time.sleep(0.75)
                if "WEB start isolated" in g.log()[before:]:
                    g.wait("WEB frame=1", after=before, timeout=35)
                    time.sleep(6.5)
                    panel = len(g.log())
                    g.key("ctrl", "i")
                    time.sleep(0.55)
                    g.capture("native-controls-" + card)
                    g.key("esc")
                    time.sleep(0.55)
                    changes = g.log()[panel:]
                    if "WEB start isolated" in changes or "READER response=page" in changes:
                        raise AssertionError("Inspecting site controls restarted the page")
                if "WEB page stopped" in g.log()[before:]:
                    raise AssertionError("Page worker stopped.\n" + g.log()[-1250:])
                g.capture("native-" + card)
            before = len(g.log())
            g.click()
            g.wait("READER response=status", after=before, timeout=15)
            g.wait("remaining_kib=0", after=before, timeout=16)

            before = len(g.log())
            g.key("ctrl", "l")
            g.type_text("www.iana.org\n")
            time.sleep(0.45)
            if "READER response=" in g.log()[before:] or "NETWORK ready_kib=" in g.log()[before:]:
                raise AssertionError("An explicit offline choice was ignored")
            g.key("esc")
            before = len(g.log())
            g.click()
            g.wait("READER response=status", after=before, timeout=15)
            before = len(g.log())
            g.key("alt", "f4")
            g.wait("remaining_kib=0", after=before, timeout=16)
            if "www.iana.org" in g.log() or "127.0.0.1" in g.log():
                raise AssertionError("Addresses in the diagnostic log")
            result = "live HTTPS" if live else "offline policy"
            print(
                f"PASS  {card} native {result}, automatic connection, blocked loopback, offline mode and disconnect",
                flush=True,
            )
        except Exception:
            if g.process.poll() is None:
                time.sleep(0.5)
                g.capture("native-failure-" + card)
            raise

if __name__ == "__main__":
    parser = argparse.ArgumentParser(
        description="Verify the independent ISO with no Windows gateway or app attachments.\n--live permits an explicit visit to the IANA front page per card,\nincluding permitted stylesheets, scripts and images under the default policy.\n"
    )
    parser.add_argument("--live", action="store_true")
    parser.add_argument("--card", choices=CARDS, action="append")
    args = parser.parse_args()
    for controller in args.card or CARDS:
        check(controller, args.live)
