"""Regression tests for android/crawl.py's safety checks, which need no device.

A fake `adb` joins its arguments with spaces for a shell, as the real one
does for `adb shell`, so the tests catch a script that loses its quotes.
"""

import importlib.util
import os
from pathlib import Path
import stat
import sys
import tempfile
import types
import unittest

sys.dont_write_bytecode = True

# The crawler draws contact sheets with Pillow; these checks do not.
if importlib.util.find_spec("PIL") is None:
    pil = types.ModuleType("PIL")
    for name in ("Image", "ImageChops", "ImageDraw"):
        setattr(pil, name, types.ModuleType(f"PIL.{name}"))
    sys.modules["PIL"] = pil

spec = importlib.util.spec_from_file_location("crawl", Path(__file__).with_name("crawl.py"))
crawl = importlib.util.module_from_spec(spec)
# Its dataclass looks itself up by module name while it is defined.
sys.modules["crawl"] = crawl
spec.loader.exec_module(crawl)

# `adb -s SERIAL shell run-as PACKAGE ARGS...`: joins ARGS with spaces and
# hands them to a shell in the app's directory, as the device does.
FAKE_ADB = """#!/bin/sh
shift 2
[ "$1" = shell ] || exit 1
shift
[ "$1" = run-as ] && shift 2
cd "$APP_DIR" || exit 1
exec sh -c "$*"
"""


class DemoMarkerTest(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        root = Path(self.temp.name)
        bin_dir = root / "bin"
        bin_dir.mkdir()
        adb = bin_dir / "adb"
        adb.write_text(FAKE_ADB)
        adb.chmod(adb.stat().st_mode | stat.S_IEXEC)
        self.app = root / "app"
        (self.app / "files").mkdir(parents=True)
        self.env = {"PATH": f"{bin_dir}{os.pathsep}{os.environ['PATH']}", "APP_DIR": str(self.app)}
        self.saved = {key: os.environ.get(key) for key in self.env}
        os.environ.update(self.env)

    def tearDown(self):
        for key, value in self.saved.items():
            if value is None:
                os.environ.pop(key, None)
            else:
                os.environ[key] = value
        self.temp.cleanup()

    def test_a_present_marker_is_found(self):
        (self.app / "files" / "demo").touch()
        self.assertTrue(crawl.demo_marked("emulator-5554"))

    def test_an_absent_marker_is_refused(self):
        self.assertFalse(crawl.demo_marked("emulator-5554"))


def logged(pid, message):
    """A `logcat -v threadtime` line from process `pid`."""
    return f"12-03 18:00:00.000  {pid}  {pid} I spotifast: {message}"


DEMO = f"demo: {crawl.DEMO_LOG_LINE}"


class FakeDevice(crawl.Crawl):
    """A crawl whose adb answers from a list of log lines and a process ID,
    and records the agent-device commands it would send."""

    def __init__(self, lines, pid="123", out=Path(".")):
        super().__init__("agent-device", "emulator-5554", out)
        self.lines = lines
        self.pid = pid
        self.media = ""
        self.sent = []
        self.adb_sent = []
        # Runs when the app is opened, as a launch changes the device.
        self.on_open = lambda: None

    def adb(self, *args, timeout=60):
        self.adb_sent.append(args)
        if args[:1] == ("logcat",):
            return "\n".join(self.lines)
        if args[:2] == ("shell", "pidof"):
            return f"{self.pid}\n"
        if args[:3] == ("shell", "dumpsys", "media_session"):
            return self.media
        return ""

    def ad(self, *args, check=True):
        if args and args[0] in crawl.GUARDED:
            self.guard(args[0])
        if args[:1] == ("open",):
            self.on_open()
        self.sent.append(args)
        return ""


class DemoLaunchTest(unittest.TestCase):
    def setUp(self):
        self.marked = crawl.demo_marked
        self.sleep = crawl.time.sleep
        crawl.demo_marked = lambda serial: True
        crawl.time.sleep = lambda seconds: None

    def tearDown(self):
        crawl.demo_marked = self.marked
        crawl.time.sleep = self.sleep

    def test_a_launch_on_demo_data_goes_on(self):
        device = FakeDevice(["old line"])
        device.skip_old_log()
        device.lines.append(logged("123", DEMO))
        device.ensure_demo()
        self.assertEqual(device.app_pid, "123")

    def test_a_launch_without_the_demo_line_stops_the_crawl(self):
        # The line from an earlier launch does not count for this one.
        device = FakeDevice([logged("123", DEMO)])
        device.skip_old_log()
        with self.assertRaises(SystemExit):
            device.ensure_demo()

    def test_a_new_process_needs_its_own_demo_line(self):
        # The earlier process logged the line, unread yet; a new process
        # that never did must stop the crawl, and the earlier process's
        # crash lines stay for the report.
        device = FakeDevice([], pid="123")
        device.skip_old_log()
        device.lines += [logged("123", DEMO), logged("123", "panic in Rust")]
        device.pid = "456"
        with self.assertRaises(SystemExit):
            device.ensure_demo()
        self.assertIn(logged("123", "panic in Rust"), device.log_pending)

    def test_another_apps_demo_line_approves_nothing(self):
        device = FakeDevice([], pid="123")
        device.skip_old_log()
        device.lines.append(logged("999", DEMO))
        with self.assertRaises(SystemExit):
            device.ensure_demo()

    def test_a_restarted_app_is_checked_before_the_next_input(self):
        device = FakeDevice([], pid="123")
        device.skip_old_log()
        device.lines.append(logged("123", DEMO))
        device.ensure_demo()
        device.ad("press", "10", "10")
        device.pid = "456"
        with self.assertRaises(SystemExit):
            device.ad("press", "10", "10")
        self.assertEqual(len(device.sent), 1, "an input went to the new process")

    def test_a_restarted_app_gets_no_gesture_and_no_monkey(self):
        device = FakeDevice([], pid="123")
        device.skip_old_log()
        device.lines.append(logged("123", DEMO))
        device.ensure_demo()
        device.width, device.height = 1080, 2400
        device.pid = "456"
        with self.assertRaises(SystemExit):
            device.pan(0.5, 0.5, 0, -0.3)
        with self.assertRaises(SystemExit):
            device.monkey(10, 7)
        self.assertEqual(device.sent, [], "an input went to the new process")
        monkeys = [args for args in device.adb_sent if "monkey" in args]
        self.assertEqual(monkeys, [], "the monkey ran on the new process")
        # The shade, Home and Recents are back on all the same.
        self.assertIn(("shell", "cmd", "statusbar", "send-disable-flag", "none"), device.adb_sent)

    def test_with_the_app_gone_inputs_stop_and_pictures_go_on(self):
        device = FakeDevice([], pid="123")
        device.skip_old_log()
        device.lines.append(logged("123", DEMO))
        device.ensure_demo()
        device.pid = ""
        # A picture of what the crash left shows no session.
        device.ad("screenshot", "crash.png")
        with self.assertRaises(SystemExit):
            device.ad("press", "10", "10")
        self.assertEqual(device.sent, [("screenshot", "crash.png")])

    def test_a_crawl_stopped_early_still_reports_the_crash_before_it(self):
        with tempfile.TemporaryDirectory() as out:
            device = FakeDevice([], pid="123", out=Path(out))

            def crash_and_restart_signed_in():
                device.lines.append(logged("123", "panic in Rust"))
                device.pid = "456"

            device.on_open = crash_and_restart_signed_in
            args = types.SimpleNamespace(checks="", tabs="", monkey=0, seed=7)
            with self.assertRaises(SystemExit):
                crawl.crawl_all(device, args)
            report = (Path(out) / "report.md").read_text()
            self.assertIn("panic in Rust", report)

    def test_a_missing_marker_stops_the_crawl(self):
        crawl.demo_marked = lambda serial: False
        device = FakeDevice([logged("123", DEMO)])
        with self.assertRaises(SystemExit):
            device.ensure_demo()

    def test_a_live_crawl_skips_the_checks(self):
        crawl.demo_marked = lambda serial: False
        device = FakeDevice([])
        device.live = True
        device.ensure_demo()

    def test_the_log_is_read_not_cleared_and_each_crash_flagged_once(self):
        device = FakeDevice(["before the crawl: panic in Rust"])
        device.skip_old_log()
        device.lines.append(logged("123", DEMO))
        device.ensure_demo()
        device.lines.append(logged("123", "panic in Rust"))
        self.assertFalse(device.healthy("first"))
        self.assertEqual(len(device.flags), 1)
        self.assertTrue(device.healthy("second"), device.flags)


class OtherPlayersTest(unittest.TestCase):
    def test_another_players_controls_skip_the_shade_check(self):
        device = FakeDevice([])
        device.media = "\n".join(
            [
                f"    package={crawl.PACKAGE}",
                "      state=PlaybackState {state=PLAYING(3), position=0}",
                "    package=com.example.podcasts",
                "      state=PlaybackState {state=PAUSED(2), position=0}",
                "    package=com.example.idle",
                "      state=PlaybackState {state=STOPPED(1), position=0}",
            ]
        )
        self.assertEqual(device.other_players(), ["com.example.podcasts"])
        # Each app's state is its own: Spotifast's is not read from the next.
        self.assertEqual(device.session()[0], "PLAYING")
        device.media = device.media.replace("PLAYING(3)", "NONE(0)")
        self.assertEqual(device.session()[0], "NONE")
        device.media = device.media.replace("NONE(0)", "PLAYING(3)")
        device.check_background()
        self.assertEqual(device.sent, [], "it pressed something")
        self.assertTrue(any("other players" in note for note in device.notes), device.notes)


class PlaybackStateTest(unittest.TestCase):
    def test_named_and_numbered_states_read_alike(self):
        self.assertEqual(crawl.playback_state("PLAYING(3), position 0"), "PLAYING")
        # Before Android 13 the state is a bare number.
        self.assertEqual(crawl.playback_state("3, position=0"), "PLAYING")
        self.assertEqual(crawl.playback_state("PAUSED(2), position=0"), "PAUSED")


if __name__ == "__main__":
    unittest.main()
