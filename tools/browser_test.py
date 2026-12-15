import argparse
import time
from vm import Guest
from web_expect import HOME_FOCUS, pixel
from web.bridge import Gateway
from web.link import CARDS, DRIVERS
from web.reader import Reader
from web.https import fetch

def check(live=False, transport="serial"):
    requests = []

    def loader(address):
        requests.append(address)
        if live:
            return fetch(address)
        data = (
            b"<main><h1>Reading test</h1><p>Text only.</p>"
            b"<a href='/details'>Read details</a><script>hidden</script>"
            + b"<p>Another paragraph.</p>" * 175
            + b"</main>"
        )
        return Reader(address).render(data, "text/html")

    gateway = Gateway(loader)
    with Guest(web=gateway, transport=transport) as g:
        g.wait("DESKTOP ready", timeout=90)
        driver = "Serial" if transport == "serial" else DRIVERS[transport]
        g.wait("READER transport=" + driver, timeout=3)
        g.wait("READER response=status", timeout=16)
        try:
            g.key("ctrl", "b")
            g.wait("focus=Some(Browser)")
            time.sleep(0.65)
            g.capture("browser-start")
            g.key("ctrl", "l")
            g.type_text("www.iana.org")
            time.sleep(0.5)
            if requests or gateway.enabled:
                raise AssertionError("The gateway was enabled before address submission")
            g.key("esc")

            g.move(1044 - 1153, 151 - 655)
            time.sleep(0.55)
            if not live and transport == "serial":
                g.move(830 - 1044, 238 - 151)
                time.sleep(0.45)
                g.click()
                _, point, ring = HOME_FOCUS[0]
                pixel(g, "browser-search-focus", point, ring, timeout=16)
                g.type_text("lumen browser")
                time.sleep(0.9)
                g.capture("browser-query")
                if requests:
                    raise AssertionError("Search terms left the browser while typing")
                mark = len(g.log())
                g.key("ret")
                g.wait("READER response=page", after=mark, timeout=18)
                if requests != ["https://lite.duckduckgo.com/lite/?q=lumen+browser"]:
                    raise AssertionError("Incorrect start-page keyword navigation")
                g.move(1044 - 830, 151 - 238)
                time.sleep(0.5)
            g.key("ctrl", "l")
            g.type_text("www.iana.org")
            mark = len(g.log())
            g.key("ret")
            g.wait("READER response=page", after=mark, timeout=32)
            if not gateway.enabled:
                raise AssertionError("The first navigation did not enable the gateway")
            time.sleep(0.55)
            g.capture("browser-live" if live else "browser-fixture")
            if live:
                g.move(1097 - 1044, 759 - 151)
                time.sleep(0.45)
                g.click()
                g.wait("focus=Some(Devices)", timeout=10)
                time.sleep(0.5)
                before = len(g.log())
                g.move(847 - 1097, 438 - 759)
                time.sleep(0.4)
                g.click()
                g.wait("READER response=status", after=before, timeout=10)
                time.sleep(0.5)
                g.capture("devices-live")
                g.key("alt", "f4")
                g.wait("focus=Some(Browser)", after=before, timeout=10)
                g.move(1044 - 847, 151 - 438)
                time.sleep(0.5)
            if not live:
                g.key("pgdn")
                time.sleep(0.35)
                g.key("home")
                time.sleep(0.35)
                g.move(371 - 1044, 292 - 151)
                time.sleep(0.35)
                mark = len(g.log())
                g.click()
                g.wait("READER response=page", after=mark, timeout=15)
                if requests[-1] != "https://www.iana.org/details":
                    raise AssertionError("Link navigation failed")
                g.move(1044 - 371, 151 - 292)
                time.sleep(0.5)
            mark = len(g.log())
            g.click()
            g.wait("READER response=status", after=mark, timeout=10)
            if gateway.enabled or any(
                value in g.log() for value in ("www.iana.org", "lumen+browser", "lumen browser")
            ):
                raise AssertionError("Privacy or disconnect regression")
            print(
                f"PASS  {transport} automatic reader access, navigation, output and disconnect",
                flush=True,
            )
        except Exception:
            if g.process.poll() is None:
                g.capture("browser-failure")
            raise

if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--live", action="store_true")
    parser.add_argument("--transport", choices=(*CARDS, "serial"), action="append")
    args = parser.parse_args()
    for connection in args.transport or ["e1000"]:
        check(args.live, connection)
