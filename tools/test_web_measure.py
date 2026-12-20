import unittest
from unittest.mock import Mock, patch

from browser_benchmark import reach_field
from browser_matrix import Browser
from web.view import SurveyView
from web.actions import ACTIONS, EXAMPLES, interact
from web.cases import CASES, Visit
from web.report import render
from web.measure import changed_pixels, describe, observe
from PIL import Image
from io import BytesIO

class Measurements(unittest.TestCase):
    def test_benchmark_respects_automatic_text_focus(self):
        guest = Mock()
        guest.log.return_value = (
            "WEB frame=1 bytes=125 size=1024x450 editing=false worker_kib=2412\n"
            "WEB frame=2 bytes=211 size=1024x450 editing=true worker_kib=2668\n"
            "WEB assets js=3 missing=0\n"
        )
        with patch("browser_benchmark.measure") as press:
            self.assertEqual(reach_field(guest, 4), ([], 2668))
            press.assert_not_called()
            guest.log.return_value += (
                "WEB frame=3 bytes=302 size=1024x450 editing=false worker_kib=2668\n"
            )
            press.side_effect = [(25, False, 2668), (18, True, 2924)]
            self.assertEqual(reach_field(guest, 4), ([25, 18], 2924))
            self.assertEqual(press.call_count, 2)

    def test_wait_for_static_retry_without_counting_cancelled_resources_as_pending(self):
        first = (
            "READER response=page\nWEB permissions script=true external=true\nWEB start\n"
            "WEB frame=1 worker_kib=4132\nWEB surface=content text=15\nWEB assets js=11 css=2\nNETWORK resource\n"
        )
        retry = first + "WEB scripts stopped reason=Expired worker_kib=6864\nWEB start\n"
        done = (
            retry
            + "WEB frame=1 worker_kib=3104\nWEB surface=content text=440\nWEB assets js=0 css=3\n"
        )
        guest = Mock()
        guest.log.side_effect = [first, retry, retry, done, done]
        with (
            patch("web.measure.time.sleep"),
            patch("web.measure.time.monotonic", side_effect=[0.1, 0.5, 2.4, 2.7, 4.6]),
        ):
            result, _ = observe(guest, 0, 0)
        self.assertEqual(describe(retry)["state"], "no_frame")
        self.assertTrue(result["scripts_stopped"])
        self.assertTrue(result["scripts_allowed"])
        self.assertEqual(result["worker_peak_kib"], 6864)
        self.assertEqual(result["state"], "content")
        self.assertEqual(result["surface"]["text"], 440)
        self.assertEqual(result["assets"], dict(js=0, css=3))
        self.assertEqual(result["frames"], 2)
        self.assertFalse(result["timed_out"])

    def test_software_emulation_can_focus_the_input_after_reporting_assets(self):
        early = "WEB start\nWEB frame=1\nWEB surface=content text=15\nWEB assets js=4 css=3\n"
        ready = early + "WEB frame=2 editing=true\nWEB surface=content text=200\n"
        guest = Mock(accel="tcg")
        guest.log.side_effect = [early, early, ready, ready, ready]
        with (
            patch("web.measure.time.sleep"),
            patch("web.measure.time.monotonic", side_effect=[0.1, 2.1, 3.8, 5.5, 8.9]),
        ):
            result, _ = observe(guest, 0, 0)
        self.assertEqual(result["frames"], 2)
        self.assertEqual(result["first_ms"], 100)
        self.assertEqual(result["elapsed_ms"], 8900)

    def test_active_work_after_an_asset_report_waits_for_the_settled_frame(self):
        early = "WEB start\nWEB surface=loading\nWEB frame=1\nWEB assets js=3 css=2\n"
        busy = early + "WEB worker=busy\n"
        second = busy + "WEB worker=idle\nWEB worker=busy\n"
        ready = second + "WEB surface=content text=15\nWEB frame=2\nWEB worker=idle\n"
        guest = Mock(accel="tcg")
        guest.log.side_effect = [early, busy, busy, second, second, ready, ready, ready]
        with (
            patch("web.measure.time.sleep"),
            patch(
                "web.measure.time.monotonic",
                side_effect=[0.1, 0.5, 6.1, 6.6, 12.0, 12.5, 15.2, 17.6],
            ),
        ):
            result, _ = observe(guest, 0, 0)
        self.assertEqual(result["state"], "content")
        self.assertEqual(result["frames"], 2)
        self.assertEqual(result["first_ms"], 100)
        self.assertEqual(result["content_ms"], 12500)
        self.assertEqual(result["elapsed_ms"], 17600)
        self.assertFalse(result["timed_out"])

    def test_unfinished_work_cannot_extend_the_observation_deadline(self):
        early = (
            "WEB start\nWEB frame=1\nWEB surface=content text=1\nWEB assets js=2\nWEB worker=busy\n"
        )
        guest = Mock(accel="whpx")
        guest.log.return_value = early
        with (
            patch("web.measure.time.sleep"),
            patch("web.measure.time.monotonic", side_effect=[0.1, 2.1, 3.2]),
        ):
            result, _ = observe(guest, 0, 0, timeout=3)
        self.assertTrue(result["timed_out"])
        retry = (
            early
            + "WEB scripts stopped\nWEB start\nWEB frame=1\nWEB surface=content text=5\nWEB assets js=0\n"
        )
        guest.log.side_effect = [early, retry, retry]
        with (
            patch("web.measure.time.sleep"),
            patch("web.measure.time.monotonic", side_effect=[0.1, 2.1, 4.0]),
        ):
            result, _ = observe(guest, 0, 0)
        self.assertFalse(result["timed_out"])
        self.assertEqual(result["surface"]["text"], 5)

    def test_wait_for_the_asset_report_after_a_long_layout_pass(self):
        first = "WEB start\nWEB frame=1\nWEB surface=content text=15\n"
        done = first + "WEB assets js=0 css=22\nWEB frame=2\nWEB surface=content text=200\n"
        guest = Mock()
        guest.log.side_effect = [first, first, done, done]
        with (
            patch("web.measure.time.sleep"),
            patch("web.measure.time.monotonic", side_effect=[0.1, 2.1, 2.5, 4.2]),
        ):
            result, _ = observe(guest, 0, 0)
        self.assertEqual(result["assets"]["css"], 22)
        self.assertEqual(result["frames"], 2)
        self.assertEqual(result["first_ms"], 100)
        self.assertEqual(result["elapsed_ms"], 4200)

    def test_waiting_for_assets_has_a_deadline_and_text_pages_do_not_need_them(self):
        guest = Mock()
        guest.log.return_value = "WEB start\nWEB frame=1\n"
        with (
            patch("web.measure.time.sleep"),
            patch("web.measure.time.monotonic", side_effect=[0.1, 2.1, 3.2]),
        ):
            result, _ = observe(guest, 0, 0, timeout=3)
        self.assertTrue(result["timed_out"])
        guest.log.return_value = "READER response=page\n"
        with (
            patch("web.measure.time.sleep"),
            patch("web.measure.time.monotonic", side_effect=[0.1, 2.1]),
        ):
            result, _ = observe(guest, 0, 0, timeout=3)
        self.assertEqual(result["state"], "text")
        self.assertFalse(result["timed_out"])

    def test_pending_script_launch_is_distinct_from_an_idle_summary(self):
        for state in ("loading", "summary"):
            first = f"WEB start\nWEB frame=1\nWEB surface={state}\nWEB assets js=3\n"
            busy = first + "WEB heap_kib=8192 ceiling_kib=61440\n"
            done = busy + "WEB frame=2\nWEB surface=content text=98\n"
            guest = Mock()
            guest.log.side_effect = [first, first, busy, busy, done, done]
            with (
                patch("web.measure.time.sleep"),
                patch("web.measure.time.monotonic", side_effect=[0.1, 2.1, 3.8, 5.9, 6.1, 8.0]),
            ):
                result, _ = observe(guest, 0, 0)
            self.assertEqual(result["state"], "content")
            self.assertEqual(result["content_ms"], 6100)
            self.assertEqual(result["worker_peak_kib"], 8192)

    def test_summary_is_not_treated_as_a_rendered_site(self):
        report = describe(
            "WEB surface=summary text=423 boxes=0 images=0 targets=15 fields=0\n"
            "WEB assets js=60 missing=0\nWEB frame=1 bytes=1700 worker_kib=4016\n"
            "WEB heap_kib=9728 ceiling_kib=32768\n"
        )
        self.assertEqual(report["state"], "summary")
        self.assertEqual(report["surface"]["targets"], 15)
        self.assertEqual(report["assets"]["js"], 60)
        self.assertEqual(report["worker_peak_kib"], 9728)

    def test_final_state_wins_and_crashes_override_frames(self):
        log = "WEB surface=loading\nWEB frame=1\nWEB surface=content text=5 boxes=3\nWEB frame=2\n"
        self.assertEqual(describe(log)["state"], "content")
        self.assertEqual(describe(log + "WEB page stopped")["state"], "stopped")
        self.assertEqual(
            describe("READER response=error\nWEB response_failure=challenge")["state"], "challenge"
        )
        self.assertEqual(describe("READER response=page")["state"], "text")

    def test_reports_rejected_resources_and_render_stops(self):
        report = describe(
            "WEB request failure=mime\nWEB subresource=false\n"
            "WEB request failure=type-or-size\nWEB subresource=false\n"
            "WEB request failure=mime\nWEB subresource=false\n"
            "WEB page stopped worker_kib=4016\nWEB engine stopped code=20\n"
        )
        self.assertEqual(report["state"], "stopped")
        self.assertEqual(report["stop_code"], 20)
        self.assertEqual(report["resource_failures"], {"mime": 2, "type-or-size": 1})
        self.assertEqual(
            describe("READER response=error\nWEB response_failure=tls")["state"], "tls"
        )

    def test_concurrent_requests_and_engine_recovery_are_reported(self):
        report = describe(
            "NETWORK resource reused=true dns_hits=1 slot=0\n"
            "NETWORK resource reused=false dns_hits=1 slot=1\n"
            "NETWORK resource reused=false dns_hits=1 slot=2\n"
            "WEB scripts stopped reason=Engine(23) worker_kib=4016\n"
            "WEB surface=content text=440\nWEB assets js=0 css=3\n"
        )
        self.assertEqual(report["simultaneous_requests"], 3)
        self.assertEqual(report["stop_code"], 23)
        self.assertTrue(report["scripts_stopped"])
        self.assertEqual(describe("WEB frame=1")["simultaneous_requests"], 0)

    def test_interaction_is_only_for_demonstration_pages(self):
        self.assertEqual(len({case.name for case in CASES}), len(CASES))
        for case in CASES:
            if case.activity:
                self.assertTrue(case.address.startswith(EXAMPLES))
                self.assertIn(case.activity, ACTIONS)
        self.assertEqual(len({case.address for case in CASES}), len(CASES))
        self.assertEqual(len([c for c in CASES if c.activity]), 25)

    def test_records_automatic_permissions_and_counts_only_verified_denials(self):
        outcome = describe(
            "WEB permissions script=true external=true\nWEB trackers blocked=1\nWEB trackers blocked=2\nWEB frame=1\nWEB surface=content text=15"
        )
        self.assertTrue(outcome["scripts_allowed"])
        self.assertTrue(outcome["external_allowed"])
        self.assertEqual(outcome["trackers_blocked"], 2)
        self.assertEqual(describe("WEB frame=1")["trackers_blocked"], 0)

    def test_unknown_actions_and_unrelated_pages_receive_no_input(self):
        browser = Mock()
        for case in [
            Visit("other", "www.example.org/", activity="filter"),
            Visit("other", "mdn.github.io/dom-examples/other/", activity="unlisted"),
        ]:
            with self.assertRaises(ValueError):
                interact(browser, case, {})
        self.assertFalse(browser.mock_calls)

    def test_changes_are_measured_inside_the_page(self):
        def frame(*pixels):
            stream = BytesIO()
            image = Image.new("RGB", (1280, 800))
            for pixel in pixels:
                image.putpixel(pixel, (0, 0, 1))
            image.save(stream, format="PNG")
            return stream

        self.assertEqual(changed_pixels(frame(), frame((913, 758), (995, 145))), 0)
        self.assertEqual(changed_pixels(frame(), frame((550, 340), (607, 344), (1112, 420))), 2)

    def test_desktop_and_language_surveys_keep_the_default_gallery_intact(self):
        names = set()
        for desktop in (False, True):
            for french in (False, True):
                view = SurveyView(desktop=desktop, french=french)
                guest = Mock()
                guest.log.return_value = ""
                browser = Browser(guest, view)
                case = Visit("example", "example.org", "resize")
                sample = dict(state="content", timed_out=False, content_ms=125)
                with patch("browser_matrix.observe", return_value=(sample, "")):
                    stage, _ = browser.measure(case, "automatic", lambda: None)
                names.add(stage["capture"])
                self.assertEqual(view.interactive, not french and not desktop)
                row = dict(name=case.name, address=case.address, stages=[stage])
                gallery = render(
                    dict(
                        started="2026-03-16T20:01:14+00:00",
                        image_sha256="b" * 64,
                        ram_mib=128,
                        accel="whpx",
                        pages=[row],
                        **view.metadata(),
                    )
                )
                self.assertEqual('width="1920" height="1080"' in gallery, desktop)
                self.assertEqual("requested French" in gallery, french)
                self.assertIn(f'href="{stage["capture"]}"', gallery)
                if not view.interactive:
                    with (
                        patch("browser_matrix.observe", return_value=(sample, "")),
                        patch("browser_matrix.interact") as interact_case,
                    ):
                        browser.visit(case)
                    interact_case.assert_not_called()
        self.assertIn("survey-example-automatic.png", names)
        self.assertEqual(len(names), 4)

    def test_report_contains_only_local_captures_and_escaped_review_text(self):
        stage = dict(
            stage="active",
            state="partial",
            capture="survey-css-active.png",
            input_before="survey-css-before.png",
            input_after="survey-css-after.png",
            input_changed_frame=True,
        )
        row = dict(name="css", address="https://example.org/<article>", stages=[stage])
        report = dict(
            started="2026-03-16T20:01:14+00:00",
            image_sha256="a" * 64,
            ram_mib=128,
            accel="whpx",
            pages=[row],
        )
        page = render(report, {"css": "<script>bad()</script>"})
        self.assertIn('href="survey-css-after.png"', page)
        self.assertIn("Partial page", page)
        stage.update(input_maximized=True, input_result={"resources": 0, "surface": {"images": 7}})
        page = render(report, {"css": "<script>bad()</script>"})
        self.assertIn("0 requests &middot; 7 raster draws", page)
        self.assertIn("partial maximized tested", page)
        self.assertIn('id="show-tested"', page)
        self.assertIn("&lt;article&gt;", page)
        self.assertNotIn("<script>", page)
        self.assertNotIn('href="https://', page)
        stage["capture"] = "../private.png"
        with self.assertRaises(ValueError):
            render(report)

    def test_review_filters_are_distinct_from_render_states(self):
        def row(name):
            return dict(
                name=name,
                address=name,
                stages=[
                    dict(stage="default", state="content", capture=f"survey-{name}-default.png")
                ],
            )

        report = dict(
            started="2026-03-16T20:01:14+00:00",
            image_sha256="b" * 64,
            ram_mib=128,
            accel="whpx",
            pages=[row("a"), row("b")],
        )
        page = render(report, {"b": "<screen>"}, {"a": "R", "b": "L"})
        self.assertIn('id="show-rated-R"', page)
        self.assertIn('id="show-rated-L"', page)
        self.assertNotIn('id="show-rated-B"', page)
        self.assertIn("<strong>Layout issue</strong> &lt;screen&gt;", page)
        self.assertEqual(page.count('class="status">Page drawn'), 2)
        for ratings in ({"a": "<tag>"}, {"unknown": "R"}):
            with self.assertRaises(ValueError):
                render(report, ratings=ratings)

    def test_box_drawing_is_distinct_from_an_empty_frame(self):
        items = " text=0 boxes=1 images=0 targets=0 fields=0 partial=0"
        self.assertEqual(describe("WEB surface=shapes" + items)["state"], "shapes")
        self.assertEqual(describe("WEB surface=empty" + items)["state"], "empty")
        self.assertEqual(describe("WEB surface=shapes" + items[:-1] + "1")["state"], "partial")

    def test_partial_and_image_only_frames_are_identified(self):
        partial = describe(
            "WEB surface=content text=120 boxes=1 images=3 targets=0 fields=0 partial=1"
        )
        self.assertEqual(partial["state"], "partial")
        splash = describe(
            "WEB surface=content text=0 boxes=1 images=2 targets=0 fields=0 partial=0"
        )
        self.assertEqual(splash["state"], "images")
        populated = describe(
            "WEB surface=content text=0 boxes=1 images=2 targets=0 fields=1 partial=0"
        )
        self.assertEqual(populated["state"], "content")

    def test_addresses_can_be_typed_in_the_live_guest(self):
        for case in CASES:
            self.assertRegex(case.address, r"^[A-Za-z0-9._:/ +!?-]+$")
            self.assertRegex(case.name, r"^[a-z0-9-]+$")
            self.assertNotIn("@", case.address)

if __name__ == "__main__":
    unittest.main()
