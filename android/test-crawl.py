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


class FakeDevice(crawl.Crawl):
    """A crawl whose adb answers from a list of log lines."""

    def __init__(self, lines):
        super().__init__("agent-device", "emulator-5554", Path("."))
        self.lines = lines

    def adb(self, *args, timeout=60):
        if args[:1] == ("logcat",):
            return "\n".join(self.lines)
        if args[:2] == ("shell", "pidof"):
            return "123\n"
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
        device.lines.append(f"I spotifast: demo: {crawl.DEMO_LOG_LINE}")
        device.ensure_demo()
        self.assertEqual(device.app_pid, "123")

    def test_a_launch_without_the_demo_line_stops_the_crawl(self):
        # The line from an earlier launch does not count for this one.
        device = FakeDevice([f"I spotifast: demo: {crawl.DEMO_LOG_LINE}"])
        device.skip_old_log()
        with self.assertRaises(SystemExit):
            device.ensure_demo()

    def test_a_missing_marker_stops_the_crawl(self):
        crawl.demo_marked = lambda serial: False
        device = FakeDevice([f"I spotifast: demo: {crawl.DEMO_LOG_LINE}"])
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
        device.lines.append(f"I spotifast: demo: {crawl.DEMO_LOG_LINE}")
        device.ensure_demo()
        device.lines.append("E spotifast: panic in Rust")
        self.assertFalse(device.healthy("first"))
        self.assertEqual(len(device.flags), 1)
        self.assertTrue(device.healthy("second"), device.flags)


class PlaybackStateTest(unittest.TestCase):
    def test_named_and_numbered_states_read_alike(self):
        self.assertEqual(crawl.playback_state("PLAYING(3), position 0"), "PLAYING")
        # Before Android 13 the state is a bare number.
        self.assertEqual(crawl.playback_state("3, position=0"), "PLAYING")
        self.assertEqual(crawl.playback_state("PAUSED(2), position=0"), "PAUSED")


if __name__ == "__main__":
    unittest.main()
