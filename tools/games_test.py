import tempfile
import time
from pathlib import Path

import games
from paths import OUT
from vm import Guest

def check():
    inventory = games.installed()
    with tempfile.TemporaryDirectory(dir=OUT) as directory:
        disk = Path(directory) / "profile.data"
        with Guest(profile=disk, clients=inventory) as guest:
            guest.wait("DESKTOP ready", timeout=90)
            guest.key("ctrl", "spc")
            guest.type_text("fortnite\n")
            guest.wait("focus=Some(Games)", timeout=10)
            time.sleep(0.65)
            guest.capture("games")
            guest.key("down")
            guest.key("ret")
            guest.key("esc")
            if guest.process.poll() is not None:
                raise AssertionError("Unavailable or cancelled launcher exited the VM")
            print("PASS  Games search and back-out, installed client mask", inventory, flush=True)

        for client in games.CLIENTS:
            with Guest(profile=disk, clients=3) as guest:
                guest.wait("DESKTOP ready", timeout=90)
                guest.key("ctrl", "n")
                guest.type_text("saved\n")
                guest.key("ctrl", "g")
                guest.wait("focus=Some(Games)")
                if client == games.EPIC:
                    guest.key("down")
                guest.key("ret")
                guest.key("ret")
                time.sleep(0.4)
                if guest.process.poll() is not None:
                    raise AssertionError("Default action must cancel")
                guest.key("ret")
                guest.key("tab")
                time.sleep(0.4)
                if client == games.RIOT:
                    guest.capture("games-consent")

                try:
                    guest.key("ret")
                except (RuntimeError, BrokenPipeError):
                    pass
                actual = guest.process.wait(timeout=12)
                if actual != client.status or "POWER game client=" not in guest.log():
                    raise AssertionError((client.name, actual, guest.log()[-800:]))
                if "PROFILE saved=" not in guest.log():
                    raise AssertionError("Profile was not saved before handoff")
                print(
                    f"PASS  {client.name} exit protocol, save and cancel. No client started.",
                    flush=True,
                )

        with Guest(profile=disk) as guest:
            guest.wait("DESKTOP ready", timeout=90)
            guest.wait("notes=4", timeout=2)
            guest.key("ctrl", "g")
            guest.wait("focus=Some(Games)")
            guest.key("ret")
            guest.key("tab")
            guest.key("ret")
            guest.key("ctrl", "e")
            guest.wait("focus=Some(Files)")
            print("PASS  profile survived both exits, disabled handoff remains closed")

if __name__ == "__main__":
    check()
