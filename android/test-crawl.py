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
        # The window in front, and System UI's disable flags.
        self.front = f"{crawl.PACKAGE}/.MainActivity"
        self.statusbar = "  mDisabled1=0x0 mDisabled2=0x0"
        self.settings = {}
        # Runs when the app is opened, as a launch changes the device.
        self.on_open = lambda: None
        # Runs after each agent-device command, as the device answers it.
        self.on_ad = lambda args: None

    def adb(self, *args, timeout=60):
        self.adb_sent.append(args)
        if args[:1] == ("logcat",):
            return "\n".join(self.lines)
        if args[:2] == ("shell", "pidof"):
            return f"{self.pid}\n"
        if args[:3] == ("shell", "dumpsys", "media_session"):
            return self.media
        if args[:3] == ("shell", "dumpsys", "window"):
            return f"  mCurrentFocus=Window{{1 u0 {self.front}}}"
        if args[:4] == ("shell", "settings", "get", "global"):
            return self.settings.get(args[4], "") + "\n"
        if args[:3] == ("shell", "dumpsys", "statusbar"):
            return self.statusbar
        if args[:1] == ("shell",) and len(args) == 2 and "echo rc=$?" in args[1]:
            return "rc=0\n"
        return ""

    def ad(self, *args, check=True):
        if args and args[0] in crawl.GUARDED:
            self.guard(args[0])
        if args[:1] == ("open",):
            self.on_open()
        self.sent.append(args)
        self.on_ad(args)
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
        self.assertTrue(any("send-disable-flag none" in " ".join(args) for args in device.adb_sent))
        self.assertEqual(device.flags, [])

    def demo_device(self):
        device = FakeDevice([], pid="123")
        device.skip_old_log()
        device.lines.append(logged("123", DEMO))
        device.ensure_demo()
        return device

    def test_with_the_app_gone_nothing_is_sent_or_kept(self):
        device = self.demo_device()
        device.pid = ""
        # A picture would keep whatever the crash left in front.
        with self.assertRaises(crawl.LeftApp):
            device.ad("screenshot", "crash.png")
        with self.assertRaises(SystemExit):
            device.ad("press", "10", "10")
        self.assertEqual(device.sent, [])

    def test_another_window_in_front_gets_no_input_and_no_picture(self):
        device = self.demo_device()
        device.front = "com.android.chrome/.Main"
        for args in (("press", "10", "10"), ("screenshot", "x.png"), ("gesture", "pan")):
            with self.assertRaises(crawl.LeftApp):
                device.ad(*args)
        with self.assertRaises(crawl.LeftApp):
            device.guard("key")
        self.assertEqual(device.sent, [])

    def test_a_live_crawl_still_needs_the_app_in_front(self):
        device = FakeDevice([])
        device.live = True
        device.front = "com.android.chrome/.Main"
        with self.assertRaises(crawl.LeftApp):
            device.ad("back", "--system")
        with self.assertRaises(crawl.LeftApp):
            device.ad("screenshot", "x.png")
        self.assertEqual(device.sent, [])
        device.front = f"{crawl.PACKAGE}/.MainActivity"
        device.ad("back", "--system")
        self.assertEqual(device.sent, [("back", "--system")])

    def test_a_setting_the_cleanup_could_not_put_back_is_reported(self):
        device = self.demo_device()
        out = tempfile.TemporaryDirectory()
        self.addCleanup(out.cleanup)
        device.out = Path(out.name)
        device.shot = lambda name: None
        device.settings = {"airplane_mode_on": "0", "zen_mode": "0"}

        original = device.adb

        def adb(*args, timeout=60):
            if args[:2] == ("shell", "monkey"):
                device.settings["airplane_mode_on"] = "1"
            return original(*args, timeout=timeout)

        device.adb = adb
        device.monkey(10, 7)
        self.assertTrue(any("airplane_mode_on" in flag for flag in device.flags), device.flags)
        self.assertFalse(any("zen_mode" in flag for flag in device.flags), device.flags)

    def test_bars_left_disabled_are_reported(self):
        device = self.demo_device()
        device.statusbar = "  mDisabled1=0x3200000 mDisabled2=0x0"
        device.restore_system_bars()
        self.assertEqual(len(device.flags), 1, device.flags)
        self.assertIn("send-disable-flag none", device.flags[0])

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

    def test_a_player_that_turns_up_later_is_not_pressed(self):
        device = FakeDevice([], pid="123")
        device.skip_old_log()
        device.lines.append(logged("123", DEMO))
        crawl_demo_marked, crawl.demo_marked = crawl.demo_marked, lambda serial: True
        sleep, crawl.time.sleep = crawl.time.sleep, lambda seconds: None
        try:
            device.ensure_demo()
            device.media = "\n".join(
                [f"    package={crawl.PACKAGE}", "      state=PlaybackState {state=PLAYING(3), position=0}"]
            )

            def podcast_starts(args):
                if args[:1] == ("home",):
                    device.media += "\n    package=com.example.podcasts\n      state=PlaybackState {state=PLAYING(3)}"

            device.on_ad = podcast_starts
            device.check_background()
        finally:
            crawl.demo_marked = crawl_demo_marked
            crawl.time.sleep = sleep
        presses = [args for args in device.sent if args[:1] in (("press",), ("snapshot",))]
        self.assertEqual(presses, [], "it pressed a button in the shade")
        self.assertTrue(any("com.example.podcasts" in note for note in device.notes), device.notes)
        self.assertFalse(device.in_shade)


class PlaybackStateTest(unittest.TestCase):
    def test_named_and_numbered_states_read_alike(self):
        self.assertEqual(crawl.playback_state("PLAYING(3), position 0"), "PLAYING")
        # Before Android 13 the state is a bare number.
        self.assertEqual(crawl.playback_state("3, position=0"), "PLAYING")
        self.assertEqual(crawl.playback_state("PAUSED(2), position=0"), "PAUSED")


if __name__ == "__main__":
    unittest.main()
