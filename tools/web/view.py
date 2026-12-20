from dataclasses import dataclass
import time

@dataclass(frozen=True)
class SurveyView:
    desktop: bool = False
    french: bool = False

    @property
    def suffix(self):
        return ("-desktop" if self.desktop else "") + ("-fr" if self.french else "")

    @property
    def interactive(self):
        return not self.desktop and not self.french

    def prepare(self, browser):
        g = browser.guest
        if self.french:
            browser.click(38, 638)
            g.wait("focus=Some(Settings)", timeout=10)
            time.sleep(0.4)
            browser.click(962, 521)
            time.sleep(0.3)
            g.key("alt", "f4")
            time.sleep(0.25)
        if self.desktop:
            browser.click(1248, 758)
            time.sleep(0.25)
            browser.click(1090, 480)
            time.sleep(0.3)
            g.key("esc")
            g.key("ctrl", "spc")
            g.type_text("devices\n")
            g.wait("focus=Some(Devices)", timeout=16)
            time.sleep(0.5)
            browser.click(907, 269)
            g.wait("DISPLAY mode=1920x1080", timeout=12)
            time.sleep(0.4)
            g.key("alt", "f4")

    def fit(self, guest):
        if self.desktop:
            mark = len(guest.log())
            guest.key("ctrl", "up")
            guest.wait("WEB frame=", after=mark, timeout=15)

    def metadata(self):
        return dict(
            desktop=self.desktop,
            language="fr-FR" if self.french else "en",
            input_tests=self.interactive,
        )
