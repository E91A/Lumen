import errno
import io
import hashlib
import socket
import struct
import tempfile
import unittest
from pathlib import Path
from unittest.mock import Mock, patch

import attachments
import acceleration
import machine
import launch
import vm
from guard import ScanError, image_digest, require_accepted, verify_image
from tracking_test import check_frames
from web import link
from web.bridge import Gateway, HEADER, MAGIC, read_exact, write_exact
from web.policy import Blocked, MAX_PAGE, parse, resolve
from web.reader import Reader

class GuestShutdownTests(unittest.TestCase):
    def setUp(self):
        self.guest = vm.Guest()
        self.guest.process = Mock(returncode=0)
        self.guest.process.poll.return_value = 0

    def test_guest_poweroff_can_close_the_command_pipe_first(self):
        with patch.object(vm.os, "name", "nt"):
            for code in (errno.EPIPE, errno.EINVAL):
                self.guest.process.stdin.close.side_effect = OSError(code, "pipe closed")
                self.guest.close()
        self.assertEqual(self.guest.process.stdout.close.call_count, 2)

    def test_other_io_errors_remain_visible(self):
        self.guest.process.stdin.close.side_effect = OSError(errno.EIO, "I/O failure")
        self.assertRaises(OSError, self.guest.close)
        self.guest.process.stdout.close.assert_called_once()

class GuestNetworkTests(unittest.TestCase):
    def setUp(self):
        self.header = struct.pack("<IHHIIII", 0xA1B2C3D4, 2, 4, 0, 0, 64, 1)
        self.record = struct.pack("<IIII", 0, 0, 64, 342)
        self.frame = bytearray(64)
        self.frame[:6] = b"\xff" * 6
        self.frame[12:15] = b"\x08\x00\x45"
        self.frame[23] = 17
        self.frame[30:34] = b"\xff" * 4
        struct.pack_into("!HH", self.frame, 34, 68, 67)
        self.frame[42] = 1

    def test_idle_and_address_assignment_are_distinct(self):
        self.assertEqual(check_frames(self.header), 0)
        self.assertEqual(check_frames(self.header + 2 * (self.record + self.frame)), 2)

    def test_dns_or_tcp_is_not_a_dhcp_broadcast(self):
        for index, value in ((37, 53), (23, 6), (0, 0), (42, 2)):
            with self.subTest(index=index):
                frame = self.frame.copy()
                frame[index] = value
                self.assertRaises(AssertionError, check_frames, self.header + self.record + frame)

    def test_missing_data_cannot_pass_as_silence(self):
        data = self.header + self.record + self.frame
        for position in (0, 23, 25, 39, len(data) - 1):
            with self.subTest(position=position):
                self.assertRaises(AssertionError, check_frames, data[:position])

class AccelerationTests(unittest.TestCase):
    def test_auto_stays_on_tcg_without_a_hypervisor(self):
        with patch.object(acceleration, "available", return_value=False):
            self.assertEqual(acceleration.choose("auto"), "tcg")
            self.assertRaises(RuntimeError, acceleration.choose, "whpx")
        self.assertIn("Haswell", acceleration.cpu("tcg"))

    def test_hardware_uses_host_cpu_with_explicit_software_override(self):
        with patch.object(acceleration, "available", return_value=True):
            self.assertEqual(acceleration.choose("auto"), "whpx")
            self.assertEqual(acceleration.choose("tcg"), "tcg")
            self.assertEqual(acceleration.cpu("whpx"), "host")
        self.assertRaises(ValueError, acceleration.choose, "whpx,extra=1")
        self.assertRaises(ValueError, acceleration.cpu, "unknown")

class BootChoiceTests(unittest.TestCase):
    def test_automatic_adapter_never_enables_host_tools_or_overrides_offline(self):
        self.assertEqual(launch.network_options(), (False, "e1000"))
        self.assertEqual(launch.network_options(native_network="rtl8139"), (False, "rtl8139"))
        self.assertEqual(
            launch.network_options(native_network="virtio-net-pci"), (False, "virtio-net-pci")
        )
        self.assertEqual(launch.network_options(windows_tools=True), (True, None))
        self.assertEqual(launch.network_options(offline=True), (False, None))
        self.assertEqual(launch.network_options(True, True, "rtl8139"), (False, None))

    def test_new_build_never_attaches_the_existing_install_to_live_setup(self):
        def boot_header(path, kind, value):
            head = bytearray(512)
            head[:8] = b"LUMENC02"
            head[8] = kind
            head[12:28] = bytes([kind]) * 16
            head[28:32] = (8192).to_bytes(4, "little")
            head[32:64] = hashlib.sha256(value).digest()
            head[64:96] = hashlib.sha256(head[:64]).digest()
            with path.open("wb") as file:
                file.seek(machine.CONFIG_OFFSET)
                file.write(head)
                file.write(b"unchanged test data")

        with tempfile.TemporaryDirectory() as work:
            media = Path(work) / "setup.img"
            disk = Path(work) / "pc.img"
            boot_header(media, 1, b"current")
            boot_header(disk, 2, b"previous")
            before = image_digest(disk)
            with (
                patch.object(launch, "SYSTEM_DISK", disk),
                patch.object(launch, "INSTALLER", media),
            ):

                def media_for(ready=True, live=False, interactive=True, reply=""):
                    return launch.choose_media(
                        ready, live, interactive=interactive, prompt=lambda _: reply
                    )

                self.assertEqual(media_for(ready=False), (media, disk))
                self.assertEqual(media_for(), (media, None))
                self.assertEqual(media_for(reply="2"), (None, disk))
                self.assertEqual(media_for(live=True), (media, None))
                self.assertEqual(media_for(interactive=False), (None, disk))
                boot_header(media, 1, b"previous")
                self.assertEqual(media_for(), (None, disk))
            self.assertEqual(image_digest(disk), before)

class AdmissionTests(unittest.TestCase):
    def test_denies_ambiguous_policy_and_detection_results(self):
        for result in (0, 1):
            require_accepted(result)
        for result in (2, 4096, 16384, 20479, 32767, 32768, 0xFFFFFFFF):
            with self.subTest(result=result), self.assertRaises(ScanError):
                require_accepted(result)

    def test_failed_scan_does_not_stage_a_program(self):
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            selected = folder / "demo.exe"
            selected.write_bytes(b"harmless fixture")
            with (
                patch("guard.scan", side_effect=ScanError("blocked")),
                self.assertRaises(ScanError),
            ):
                attachments.stage([selected], folder)
            self.assertEqual(list(folder.iterdir()), [selected])

    def test_accepted_snapshot_is_exact_and_name_is_unambiguous(self):
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            program = folder / "HELLO.exe"
            program.write_bytes(b"fixture bytes")
            with patch("guard.scan") as scan:
                [(name, staged)] = attachments.stage([program], folder)
                scan.assert_called_once_with(program.read_bytes(), name)
            self.assertEqual(name, "hello-2.exe")
            self.assertEqual(staged.read_bytes()[40:], program.read_bytes())

    def test_disk_mismatch_stops_boot(self):
        with tempfile.TemporaryDirectory() as work:
            img = Path(work) / "test.img"
            img.write_bytes(b"release")
            img.with_suffix(".sha256").write_text(image_digest(img))
            verify_image(img)
            img.write_bytes(b"changed")
            with self.assertRaises(ValueError):
                verify_image(img)

class PrivateLinkTests(unittest.TestCase):
    def test_only_one_complete_request_is_accepted(self):
        head = link.PACKET.pack(link.SERVER, link.CLIENT, link.PROTOCOL, MAGIC, 7, 5, 0)
        frame = (head + b"HELLO").ljust(60, b"\0")
        self.assertEqual(link.decode(frame), (7, b"HELLO"))
        for n in range(len(frame)):
            self.assertIsNone(link.decode(frame[:n]))
        self.assertIsNone(link.decode(frame + b"bad"))
        for n in (*range(18), 24, 25, 59):
            altered = bytearray(frame)
            altered[n] ^= 1
            self.assertIsNone(link.decode(altered))

    def test_reply_offsets_and_lengths(self):
        for size in (1, 34, 64, 1400, 1401, 2800, MAX_PAGE):
            payload = b"R" * size
            received = bytearray()
            for item in link.encode(123, payload):
                (length,) = link.LENGTH.unpack_from(item)
                self.assertEqual(length, len(item) - 4)
                self.assertLessEqual(length, link.MAX_FRAME)
                dest, source, kind, magic, n, total, offset = link.PACKET.unpack_from(item, 4)
                self.assertEqual(
                    (dest, source, kind, magic), (link.CLIENT, link.SERVER, link.PROTOCOL, MAGIC)
                )
                self.assertEqual((n, total, offset), (123, size, len(received)))
                received += item[4 + link.PACKET.size :][: min(link.FRAGMENT, total - offset)]
            self.assertEqual(received, payload)

    def test_non_browser_traffic_is_not_forwarded(self):
        frame = b"\xff" * 60
        incoming = io.BytesIO(link.LENGTH.pack(len(frame)) + frame + link.LENGTH.pack(0))
        output = io.BytesIO()
        with patch("web.bridge.fetch") as load:
            gateway = Gateway(loader=load)
            link.serve(incoming, output, gateway, read_exact, write_exact)
            self.assertFalse(gateway.enabled)
            load.assert_not_called()
        self.assertEqual(output.getvalue(), b"")

class ReaderTests(unittest.TestCase):
    def test_tracker_filter_precedes_host_network_requests(self):
        for addr in [
            "https://sub.doubleclick.net/start",
            "https://foo.org/a/../g/collect",
            "https://example.org/mp/collect",
            "https://example.org/%5fvercel/insights/script.js",
            "https://example.org/_vercel/insights/view",
            "https://example.org/_vercel/speed-insights/vitals",
            "https://scripts.clarity.ms/tag",
            "https://facebook.com/tr/?id=123",
            "https://example.org/pixel%2egif",
            "https://www.googletagmanager.com/a",
        ]:
            with self.assertRaisesRegex(Blocked, "Tracking protection"):
                parse(addr)
        with patch("web.bridge.fetch") as load:
            gateway = Gateway(loader=load, link=lambda: "wifi")
            gateway.request(b"ON")
            with self.assertRaisesRegex(Blocked, "Tracking protection"):
                gateway.request(b"GET https://www.google-analytics.com/")
            load.assert_not_called()
        allowed = parse(
            "https://example.org/docs?utm_campaign=news&x=a%26b&FBCLID=z&id=1&%67clid=a"
            "&gad_source=1&gad_campaignid=x"
        )
        for route in [
            "tr",
            "mp/collect/new",
            "docs/g/collect",
            "script.js",
            "_vercel/other/script.js",
            "_vercel/insights/view.js",
        ]:
            url = "https://example.org/" + route
            self.assertEqual(parse(url).url, url)
        self.assertEqual(allowed.url, "https://example.org/docs?x=a%26b&id=1")
        self.assertEqual(allowed.path, "/docs?x=a%26b&id=1")
        self.assertEqual(
            parse("https://lite.duckduckgo.com/lite/?q=gtm.js").path, "/lite/?q=gtm.js"
        )

    def test_adjacent_identical_headings_are_collapsed(self):
        doc = Reader("https://example.org/").render(
            b"<title>Title</title><h1>Title</h1><p>Body</p>", "text/html"
        )
        self.assertEqual(doc.count(b"H\tTitle"), 1)

    def test_disabled_gateway_cannot_fetch(self):
        with patch("web.bridge.fetch") as load:
            gateway = Gateway(loader=load, link=lambda: "wifi")
            for data in (
                b"GET https://www.iana.org/",
                b"ON\nGET https://www.iana.org/",
                b"POST",
                b"A" * 513,
            ):
                with self.assertRaises(Blocked):
                    gateway.request(data)
            load.assert_not_called()
            self.assertEqual(gateway.request(b"ON"), b"STATUS\t1\twifi\n")
            gateway.request(b"OFF")
            self.assertFalse(gateway.enabled)
            load.assert_not_called()

    def test_firmware_noise_is_not_a_command(self):
        request = b"\x1b[2J\x1b[001;001H" + HEADER.pack(MAGIC, 7, 5) + b"HELLO"
        data = io.BytesIO(request)
        output = io.BytesIO()
        pipe = type("Pipe", (), {"read": data.read, "write": output.write})
        with self.assertRaises(EOFError):
            Gateway(link=lambda: "ethernet").serve(pipe)
        result = b"STATUS\t0\tethernet\n"
        self.assertEqual(output.getvalue(), HEADER.pack(MAGIC, 7, len(result)) + result)

    def test_web_addresses_require_public_https(self):
        valid = parse("https://WWW.IANA.ORG:443/x#top")
        self.assertEqual(valid.url, "https://www.iana.org/x")
        for value in (
            "file:///notes",
            "ftp://files.example.org/",
            "http://example.org",
            "https://user@example.org",
            "https://example.org:8080",
            "https://localhost/",
            "https://0.0.0.0/",
            "https://[::1]/",
            "https://a.example.org/\r\n",
            "https://printer.local",
            "https://example.org\\file",
            "https://192.168.1.1",
            "https://example.org//x",
            "https://a.onion",
        ):
            with self.subTest(value=value), self.assertRaises(Blocked):
                parse(value)

    def test_tracking_protection_checks_the_system_canonical_name(self):
        def answer(canonical):
            return (socket.AF_INET, 1, 6, canonical, ("93.184.216.34", 443))

        with patch("socket.getaddrinfo") as lookup:
            with self.assertRaisesRegex(Blocked, "Tracking protection"):
                resolve("logs.doubleclick.net")
            lookup.assert_not_called()
            lookup.return_value = [answer(""), answer("Edge.Google-Analytics.COM.")]
            with self.assertRaisesRegex(Blocked, "Tracking protection"):
                resolve("assets.example.org")
            self.assertEqual(lookup.call_args.kwargs["flags"], socket.AI_CANONNAME)
            lookup.return_value = [answer("assets.example.org.")]
            self.assertEqual(resolve("assets.example.org"), (socket.AF_INET, "93.184.216.34"))

    def test_one_private_dns_answer_rejects_the_entire_destination(self):
        def answer(ip):
            return (socket.AF_INET6 if ":" in ip else socket.AF_INET, 1, 6, "", (ip, 443))

        for blocked in (
            "127.0.0.1",
            "10.0.0.1",
            "169.254.169.254",
            "192.168.0.1",
            "224.1.2.3",
            "::1",
            "fc00::1",
            "::ffff:127.0.0.1",
            "2002:7f00:1::1",
        ):
            with (
                self.subTest(ip=blocked),
                patch("socket.getaddrinfo", return_value=[answer("8.8.8.8"), answer(blocked)]),
            ):
                with self.assertRaises(Blocked):
                    resolve("example.org")

    def test_page_records_cannot_execute_markup_or_inject_new_links(self):
        doc = Reader("https://example.org/").render(
            b"<script>hidden</script><form>controls</form><p>Text\nL\thttps://other.org\tlabel</p>"
            b"<a href='javascript:alert(1)'>No script</a><a href='/next'>Continue</a>",
            "text/html",
        )
        self.assertNotIn(b"hidden", doc)
        self.assertNotIn(b"controls", doc)
        self.assertNotIn(b"javascript:", doc)
        self.assertEqual(doc.count(b"\nL\t"), 1)
        self.assertIn(b"L\thttps://example.org/next\tContinue", doc)

    def test_payload_budget(self):
        text = b"<p>" + b"z" * 1500 + b"</p>"
        doc = Reader("https://example.org/").render(text * 250, "text/html")
        self.assertLessEqual(len(doc), MAX_PAGE)

if __name__ == "__main__":
    unittest.main()
