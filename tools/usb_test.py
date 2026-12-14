import argparse
import time

from optical import ISO
from vm import Guest

def run(card):
    with Guest(image=ISO, sound="off", usb=card) as g:
        try:
            g.wait("SETUP page=Welcome", timeout=140)
            if (
                "INPUT no PS/2" not in g.log()
                or "device=Keyboard" not in g.log()
                or "device=Mouse" not in g.log()
            ):
                raise AssertionError("Missing USB keyboard or mouse")
            g.key("down")
            g.key("ret")
            g.wait("DESKTOP ready", timeout=60)
            g.key("ctrl", "e")
            g.wait("focus=Some(Files)")
            g.move(982 - 1153, 94 - 655)
            time.sleep(0.65)
            g.click()
            g.wait("focus=None")
            g.key("ctrl", "spc")
            g.type_text("stopwatch\n")
            g.wait("APP start=stopwatch.exe")
            g.wait("focus=Some(Program(")
            g.move(542 - 982, 458 - 94)
            time.sleep(0.5)
            g.click()
            time.sleep(0.75)
            g.key("s")
            g.key("spc")
            time.sleep(0.5)
            g.capture("usb-" + card)
            g.key("alt", "f4")
            g.wait("APP exit=stopwatch.exe code=0")
            print("PASS ", card, "USB boot keyboard and mouse for setup, shell and Win32 input")
        except Exception:
            if g.process.poll() is None:
                g.capture("usb-failure")
                print(g.log()[-1450:])
            raise

if __name__ == "__main__":
    parser = argparse.ArgumentParser(
        description="Boot with no PS/2 controller. All input must traverse real xHCI rings."
    )
    parser.add_argument("--card", choices=("qemu-xhci", "nec-usb-xhci"), default="qemu-xhci")
    run(parser.parse_args().card)
