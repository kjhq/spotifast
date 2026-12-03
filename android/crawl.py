# /// script
# requires-python = ">=3.11"
# dependencies = ["pillow"]
# ///
"""Crawls Spotifast on an Android emulator with real finger gestures and
reports what looks broken, so a phone build is not shipped untried.

It drives the device through agent-device (the T3 Device panel's CLI, given
by `--agent-device` or `$AGENT_DEVICE`) and reads only logs over adb. For each
tab it:

- swipes up from several places and checks the page moved (a stuck page is
  how the first phone build shipped);
- swipes sideways across each band of the screen and checks the page did
  not move up or down under it (a shelf may move, the page may not);
- taps a grid of points, checks the screen answered, presses back and
  checks it came back to the tab (flagged when the selected tab changed);
- after every step, checks the app is still running and its log has no
  panic, crash or page laid out wider than the screen;
- with the app hidden behind the home screen, presses Next and Pause in the
  notification shade's player and checks the app's media session answered
  at once (a hidden app once ran none of its logic until it was reopened).

It writes `report.md`, every screenshot and a contact sheet to `--out`.
Exit code 1 when anything was flagged.

Start the app on demo data first, so no Spotify sign-in is needed:

    adb -s emulator-5554 shell run-as dev.kjhq.spotifast touch files/demo
    uv run android/crawl.py --out ~/.cache/spotifast-dev/crawl

It refuses a serial that is not an emulator unless `--allow-device`, and an
app that does not open on demo data (marker present and the app's own log
line after every launch) unless `--allow-live`. It never clears the device's
log; it reads only lines logged since it started. Every agent-device command
gets `--serial`, so input and screenshots go to the device adb checks.
"""

from __future__ import annotations

import argparse
import os
import subprocess
import sys
import time
from dataclasses import dataclass, field
from pathlib import Path

from PIL import Image, ImageChops, ImageDraw

PACKAGE = "dev.kjhq.spotifast"
# What a demo build logs when it opens on the sample data (src/android.rs).
DEMO_LOG_LINE = "opened on the sample data"
# agent-device commands that send input to the device or capture it.
GUARDED = {
    "press", "click", "fill", "type", "longpress", "swipe", "scroll", "gesture", "back", "home",
    "screenshot", "snapshot",
}
CAPTURES = {"screenshot", "snapshot"}
# The window that holds the open notification shade.
SHADE = "NotificationShade"


class LeftApp(Exception):
    """The app is not the window in front, so an input or a picture would
    reach something else; the step that caused it can flag it and relaunch."""


# PlaybackState's numbers, which older Android images print alone.
STATE_NAMES = {"0": "NONE", "1": "STOPPED", "2": "PAUSED", "3": "PLAYING", "6": "BUFFERING"}


def log_pid(line: str) -> str:
    """The process ID of a `logcat -v threadtime` line:
    `MM-DD hh:mm:ss.mmm  PID  TID L TAG: message`."""
    fields = line.split(maxsplit=3)
    return fields[2] if len(fields) > 3 else ""


def media_sessions(dump: str) -> dict[str, tuple[str, str]]:
    """Each app's media session from `dumpsys media_session`: its state and
    song. A session's details end where the next `package=` line begins, so
    one app's state is never read as another's."""
    sessions: dict[str, tuple[str, str]] = {}
    package = None
    for line in dump.splitlines():
        if line.strip().startswith("package="):
            package = line.strip().removeprefix("package=")
            sessions.setdefault(package, ("", ""))
            continue
        if package is None:
            continue
        state, song = sessions[package]
        if not state and "state=PlaybackState {state=" in line:
            state = playback_state(line.split("state=PlaybackState {state=", 1)[1])
        if not song and "description=" in line:
            song = line.split("description=", 1)[1].split(",", 1)[0]
        sessions[package] = (state, song)
    return sessions


def playback_state(text: str) -> str:
    """The state's name from "PLAYING(3), ..." or, before Android 13, "3, ..."."""
    head = text.split(",", 1)[0].strip()
    name = head.split("(", 1)[0]
    return STATE_NAMES.get(name, name)


@dataclass
class Crawl:
    agent_device: str
    serial: str
    out: Path
    width: int = 0
    height: int = 0
    shots: list[tuple[str, Path]] = field(default_factory=list)
    flags: list[str] = field(default_factory=list)
    notes: list[str] = field(default_factory=list)
    count: int = 0
    wide_pages: set[str] = field(default_factory=set)
    # Crawl a signed-in app (`--allow-live`) instead of insisting on demo data.
    live: bool = False
    # Log lines already read, so the device's log is never cleared: it may
    # hold other apps' evidence. Lines read but not yet checked wait in
    # `log_pending`.
    log_seen: set[str] = field(default_factory=set)
    log_pending: list[str] = field(default_factory=list)
    # The app's process that last proved it runs on demo data.
    app_pid: str = ""
    # While true, input and pictures go to the open notification shade
    # instead of the app (the hidden-app check).
    in_shade: bool = False

    # Device ---------------------------------------------------------------

    def guard(self, op: str = "") -> None:
        """Before an input or a capture: a new process of the app must prove
        demo data first, so nothing is sent to or saved from a signed-in
        session that replaced the demo one; and the app (or, in the
        hidden-app check, the shade) must be the window in front, so nothing
        lands on or is kept from another app, live or not. With no process
        running, a picture raises `LeftApp` and an input waits for a process
        that proves demo data, or stops the crawl."""
        if not self.live:
            if not self.app_pid:
                # Before the first launch has proved demo data.
                return
            pid = self.adb("shell", "pidof", PACKAGE).strip()
            if not pid and op in CAPTURES:
                raise LeftApp("the app is not running")
            if pid != self.app_pid:
                self.ensure_demo()
        focus = self.focus()
        if (SHADE if self.in_shade else PACKAGE) not in focus:
            raise LeftApp(f"{focus or 'no window'} is in front")

    def ad(self, *args: str, check: bool = True) -> str:
        if args and args[0] in GUARDED:
            self.guard(args[0])
        # Bound to the serial adb reads, so taps, shots, logs and keyboard
        # all address one device.
        run = subprocess.run(
            [self.agent_device, "--serial", self.serial, *args],
            check=False,
            capture_output=True,
            text=True,
            timeout=120,
        )
        if check and run.returncode != 0:
            raise RuntimeError(f"agent-device {' '.join(args)}: {run.stderr or run.stdout}")
        return run.stdout

    def adb(self, *args: str, timeout: float = 60) -> str:
        return subprocess.run(
            ["adb", "-s", self.serial, *args], check=False, capture_output=True, text=True, timeout=timeout
        ).stdout

    def shot(self, name: str) -> Image.Image:
        self.count += 1
        path = self.out / f"{self.count:03d}-{name}.png"
        self.ad("screenshot", str(path))
        self.shots.append((name, path))
        image = Image.open(path).convert("RGB")
        self.width, self.height = image.size
        return image

    def pan(self, x: float, y: float, dx: float, dy: float, ms: int = 350) -> None:
        """Fractions of the screen, as a finger moves."""
        w, h = self.width, self.height
        self.ad("gesture", "pan", *(str(round(v)) for v in (x * w, y * h, dx * w, dy * h)), str(ms))

    def tap(self, x: float, y: float) -> None:
        self.ad("press", str(round(x * self.width)), str(round(y * self.height)))

    def back(self) -> None:
        self.ad("back", "--system")

    def settle(self, seconds: float = 1.6) -> None:
        # Lets flings, page loads and animations finish before a picture.
        time.sleep(seconds)

    def read_log(self) -> None:
        """Moves log lines not read before into `log_pending`."""
        for line in self.adb("logcat", "-d", "-v", "threadtime").splitlines():
            if line not in self.log_seen:
                self.log_seen.add(line)
                self.log_pending.append(line)

    def skip_old_log(self) -> None:
        """Treats everything logged so far as read, without clearing it."""
        self.read_log()
        self.log_pending.clear()

    def ensure_demo(self) -> None:
        """Stops the crawl unless the running app opened on demo data: the
        marker alone is not enough, as a build without the demo feature
        ignores it and restores the sign-in."""
        if self.live:
            return
        if not demo_marked(self.serial):
            raise SystemExit(f"crawl: the demo marker is gone from {self.serial}; stopping before a live session")
        for _ in range(10):
            # Only this process's own line counts: one from an earlier
            # process, or another app, approves nothing. Earlier lines stay
            # pending for the crash report.
            pid = self.adb("shell", "pidof", PACKAGE).strip()
            self.read_log()
            said = any(DEMO_LOG_LINE in line and log_pid(line) == pid for line in self.log_pending)
            # The same process still runs after the log was read.
            if pid and said and self.adb("shell", "pidof", PACKAGE).strip() == pid:
                self.app_pid = pid
                return
            time.sleep(0.5)
        raise SystemExit(
            "crawl: the app did not report opening on demo data (is it a `demo` build?); "
            "stopping before a live session. Pass --allow-live to crawl a signed-in app."
        )

    def healthy(self, step: str) -> bool:
        pid = self.adb("shell", "pidof", PACKAGE).strip()
        # Started again (Android brought it back after a crash, say): it must
        # prove demo data again before the crawl goes on.
        if pid and pid != self.app_pid:
            self.ensure_demo()
        bad = self.flag_log(step)
        if not pid:
            self.flags.append(f"**{step}**: the app is not running any more.")
            return False
        return not bad

    def flag_log(self, step: str) -> bool:
        """Flags crashes and too-wide pages in the log lines not checked yet;
        true if it found a crash."""
        self.read_log()
        log = "\n".join(self.log_pending)
        self.log_pending.clear()
        bad = [
            line
            for line in log.splitlines()
            if PACKAGE in line
            and any(word in line for word in ("FATAL", "ANR in", "has died"))
            or "panic" in line.lower()
            and ("spotifast" in line.lower() or "Rust" in line)
        ]
        # The app logs a page laid out wider than the screen (ui/mod.rs).
        wide = sorted({line.split("page ", 1)[-1] for line in log.splitlines() if "wider than the screen" in line})
        for line in wide:
            if line not in self.wide_pages:
                self.wide_pages.add(line)
                self.flags.append(f"**{step}**: page {line}")
        if bad:
            self.flags.append(f"**{step}**: crash in the log:\n\n```\n" + "\n".join(bad[-8:]) + "\n```")
        return bool(bad)

    def focus(self) -> str:
        """The window in front, as `dumpsys window` names it."""
        line = next(
            (line for line in self.adb("shell", "dumpsys", "window").splitlines() if "mCurrentFocus=" in line), ""
        )
        return line.split("mCurrentFocus=", 1)[-1].strip()

    def shade_open(self) -> bool:
        return SHADE in self.focus()

    def preflight(self) -> str | None:
        """An emulator's System UI can get stuck so that any pull-down, even
        mid-screen inside an app, opens the notification shade. Every later
        check would then read the shade, so stop early and say how to fix it."""
        self.pan(0.5, 0.3, 0, 0.5, 200)
        self.settle()
        if not self.shade_open():
            return None
        self.adb("shell", "cmd", "statusbar", "collapse")
        return (
            "a pull-down in the middle of the app opened the notification shade, so System UI is stuck; "
            "restart it (adb root; adb shell 'kill $(pidof com.android.systemui)') and crawl again"
        )

    def relaunch(self) -> None:
        self.ad("open", PACKAGE, "--relaunch")
        # A notification shade left open from an earlier session covers the app
        # and makes every check read it instead of the app.
        self.adb("shell", "cmd", "statusbar", "collapse")
        self.settle(2.5)
        self.ensure_demo()

    def session(self) -> tuple[str, str]:
        """The app's media session as Android holds it: state and song."""
        return media_sessions(self.adb("shell", "dumpsys", "media_session")).get(PACKAGE, ("", ""))

    def shade_button(self, identifier: str) -> bool:
        """Presses a button in the open notification shade by its id. The
        shade's buttons do not say whose they are, so another player that
        has turned up since the check before stops it."""
        import json

        others = self.other_players()
        if others:
            raise LeftApp(f"another player has controls in the shade: {', '.join(others)}")

        snapshot = json.loads(self.ad("snapshot", "-i", "--json", check=False) or "{}")
        nodes = snapshot.get("data", {}).get("nodes", [])
        node = next((n for n in nodes if n.get("identifier") == identifier), None)
        if not node:
            return False
        rect = node["rect"]
        # The press leaves the app, which agent-device reports as an error.
        self.ad("press", str(rect["x"] + rect["width"] // 2), str(rect["y"] + rect["height"] // 2), check=False)
        return True

    def other_players(self) -> list[str]:
        """Other apps whose media session is playing or paused: the shade
        could show their controls first, and the check must not press them."""
        sessions = media_sessions(self.adb("shell", "dumpsys", "media_session"))
        return [
            package
            for package, (state, _) in sessions.items()
            if package != PACKAGE and state in ("PLAYING", "PAUSED", "BUFFERING")
        ]

    def check_background(self) -> None:
        """The notification's buttons work while the app is hidden."""
        name = "Hidden app"
        state, song = self.session()
        if state != "PLAYING":
            self.notes.append(f"{name}: skipped, nothing playing (session {state or 'missing'}).")
            return
        others = self.other_players()
        if others:
            self.notes.append(f"{name}: skipped, other players have controls in the shade: {', '.join(others)}.")
            return
        try:
            # Inside the try: a failure here still closes the shade and
            # brings the app back.
            self.ad("home")
            self.settle(2)
            self.adb("shell", "cmd", "statusbar", "expand-notifications")
            self.settle(1.5)
            self.in_shade = True
            if not self.shade_button("com.android.systemui:id/actionNext"):
                self.flags.append(f"**{name}**: no player in the notification shade.")
                return
            # No picture here: the open shade shows other apps' notifications.
            self.settle(2.5)
            after = self.session()
            if after[1] == song:
                self.flags.append(
                    f"**{name}**: Next in the notification did nothing while the app was hidden "
                    f"(still {song!r}, {after[0]})."
                )
            else:
                self.notes.append(f"{name}: Next moved {song!r} to {after[1]!r} at once.")
            self.shade_button("com.android.systemui:id/actionPlayPause")
            self.settle(2)
            paused = self.session()
            if paused[0] != "PAUSED":
                self.flags.append(
                    f"**{name}**: Pause in the notification did nothing while the app was hidden ({paused[0]})."
                )
            else:
                self.notes.append(f"{name}: Pause took at once.")
            # Leave it playing, as the other checks found it.
            self.shade_button("com.android.systemui:id/actionPlayPause")
            self.settle(1.5)
        except LeftApp as left:
            self.notes.append(f"{name}: stopped, {left}.")
        finally:
            self.in_shade = False
            self.adb("shell", "cmd", "statusbar", "collapse")
            self.ad("open", PACKAGE)
            self.settle(2)
        self.healthy(name)

    # Comparing ---------------------------------------------------------------

    def changed(self, a: Image.Image, b: Image.Image, top: float, bottom: float) -> float:
        """Share of pixels that changed clearly between two pictures, within
        a band of the screen given as fractions of its height."""
        if bottom - top < 0.02:
            return 0.0
        box = (0, round(top * self.height), self.width, round(bottom * self.height))
        diff = ImageChops.difference(a.crop(box), b.crop(box)).convert("L")
        diff = diff.resize((diff.width // 4, diff.height // 4))
        counts = diff.histogram()
        return sum(counts[41:]) / max(sum(counts), 1)

    # Checks ----------------------------------------------------------------

    def tab(self, name: str, x: float) -> Image.Image:
        # A second tap on the lit tab does that tab's own thing (Search
        # opens its recent searches, as Spotify's does), so come from
        # another tab first.
        if x != TABS["Home"]:
            self.tap(TABS["Home"], TAB_Y)
            self.settle(0.5)
        self.tap(x, TAB_Y)
        self.settle(0.8)
        # Back to the top of the tab's page.
        for _ in range(2):
            self.pan(0.5, 0.3, 0, 0.5, 200)
        self.settle()
        return self.shot(f"{name}-top")

    def check_colours(self, name: str, x_tab: float) -> None:
        """The page's commonest colour is the dark theme's #121212, as the
        status bar (set by Java, not drawn by egui) shows it. A see-through
        surface once lifted every colour about 12% toward white, and so did
        Android's focus highlight once a key press left touch mode, so the
        page is looked at again after one."""
        self.colour_matches(name, self.tab(name, x_tab))
        # A key (keyboard, remote, D-pad) takes the phone out of touch mode.
        self.guard("key")
        self.adb("shell", "input", "keyevent", "KEYCODE_DPAD_DOWN")
        self.settle(0.8)
        self.colour_matches(f"{name} after a key press", self.shot(f"{name}-after-key"))

    def colour_matches(self, name: str, shot: Image.Image) -> None:
        shot = shot.convert("RGB")
        w, h = shot.size
        page = shot.crop((0, int(h * CONTENT_TOP), w, int(h * CONTENT_BOTTOM)))
        _, commonest = max(page.resize((w // 4, page.height // 4)).getcolors(1 << 20))
        status = shot.getpixel((w // 3, max(4, int(h * 0.02))))
        off = max(abs(a - b) for a, b in zip(commonest, status))
        if off > 6:
            # Keep what the compositor held: a stuck splash fade or a
            # see-through surface show here.
            dump = self.out / f"{name.replace(' ', '-')}-colour-layers.txt"
            dump.write_text(
                self.adb("shell", "dumpsys", "SurfaceFlinger")
                + "\n\n"
                + self.adb("shell", "dumpsys", "window", "windows")
            )
            self.flags.append(
                f"**{name}**: the page's commonest colour is {commonest} but the status bar is "
                f"{status}; egui's colours are not reaching the screen as drawn "
                f"(layers: `{dump.name}`)."
            )
        else:
            self.notes.append(f"{name}: page colour {commonest} matches the status bar.")

    def check_vertical(self, name: str, x_tab: float) -> None:
        for x in (0.15, 0.5, 0.85):
            before = self.tab(name, x_tab)
            self.pan(x, 0.62, 0, -0.3)
            self.settle()
            after = self.shot(f"{name}-up-from-x{int(x * 100)}")
            moved = self.changed(before, after, CONTENT_TOP, CONTENT_BOTTOM)
            if moved < 0.05:
                self.flags.append(
                    f"**{name}**: a swipe up from x={x:.0%} moved nothing "
                    f"({moved:.1%} of the page changed)."
                )
            else:
                self.notes.append(f"{name}: swipe up from x={x:.0%} moved the page ({moved:.0%} changed).")
            self.healthy(f"{name} swipe up")

    def check_sideways(self, name: str, x_tab: float) -> None:
        before = self.tab(name, x_tab)
        for y in (0.25, 0.35, 0.45, 0.55, 0.65):
            self.pan(0.8, y, -0.45, 0.0, 300)
            self.settle()
            after = self.shot(f"{name}-sideways-y{int(y * 100)}")
            band = self.changed(before, after, y - 0.1, y + 0.1)
            # Outside the band the page must not move under a sideways swipe.
            above = self.changed(before, after, CONTENT_TOP, max(CONTENT_TOP, y - 0.16))
            below = self.changed(before, after, min(CONTENT_BOTTOM, y + 0.16), CONTENT_BOTTOM)
            outside = max(above, below)
            if outside > 0.25 and band > 0.05:
                self.flags.append(
                    f"**{name}**: a sideways swipe at y={y:.0%} moved the page up or down "
                    f"({outside:.0%} changed outside the swiped band)."
                )
            else:
                what = "moved a shelf" if band > 0.05 else "moved nothing"
                self.notes.append(f"{name}: sideways swipe at y={y:.0%} {what} ({band:.0%} of the band).")
            self.healthy(f"{name} sideways")
            before = after

    def check_taps(self, name: str, x_tab: float) -> None:
        for y in (0.2, 0.35, 0.5, 0.65):
            for x in (0.25, 0.75):
                try:
                    self.check_tap(name, x_tab, x, y)
                except LeftApp as left:
                    # A crash flags itself; anything else that took the
                    # screen is flagged here.
                    if self.healthy(f"{name} tap ({x:.0%}, {y:.0%})"):
                        self.flags.append(f"**{name}**: after a tap at ({x:.0%}, {y:.0%}), {left}.")
                    self.relaunch()

    def check_tap(self, name: str, x_tab: float, x: float, y: float) -> None:
        start = self.tab(name, x_tab)
        self.tap(x, y)
        self.settle()
        opened = self.shot(f"{name}-tap-{int(x * 100)}-{int(y * 100)}")
        answered = self.changed(start, opened, 0.0, 1.0)
        if not self.healthy(f"{name} tap ({x:.0%}, {y:.0%})"):
            self.relaunch()
            return
        if answered < 0.02:
            self.notes.append(f"{name}: tap at ({x:.0%}, {y:.0%}) changed nothing.")
            return
        # A tap opened something: back must return to the tab. A back that
        # leaves the app is caught by the next picture's guard.
        self.back()
        self.settle()
        returned = self.shot(f"{name}-tap-{int(x * 100)}-{int(y * 100)}-back")
        if not self.healthy(f"{name} back"):
            self.relaunch()
            return
        left = self.changed(start, returned, CONTENT_TOP, CONTENT_BOTTOM)
        # Back from whatever the tap opened must not change the tab:
        # its highlight moving means back went a page too far.
        tabs = self.changed(start, returned, TAB_Y - 0.02, TAB_Y + 0.03)
        if tabs > 0.005:
            self.flags.append(
                f"**{name}**: back after a tap at ({x:.0%}, {y:.0%}) landed on another tab "
                f"({tabs:.1%} of the tab bar changed): back went past what the tap opened."
            )
        elif left > 0.3:
            self.notes.append(
                f"{name}: back after a tap at ({x:.0%}, {y:.0%}) did not return to the tab "
                f"({left:.0%} differs); may be a sheet or a scrolled page."
            )

    def monkey(self, events: int, seed: int) -> None:
        """Android's monkey: random taps and swipes on this app only, no
        system keys or app switches, then the same health checks.

        A swipe from the top would still open quick settings and toggle
        airplane mode or Do Not Disturb, so the shade is locked shut for the
        run and those two are put back as they were."""
        airplane = self.adb("shell", "settings", "get", "global", "airplane_mode_on").strip()
        zen = self.adb("shell", "settings", "get", "global", "zen_mode").strip()
        out = ""
        try:
            # Inside the try: a host timeout after the device took the
            # command still puts the shade, Home and Recents back.
            self.adb("shell", "cmd", "statusbar", "send-disable-flag", "statusbar-expansion", "recents", "home")
            # The monkey's events go to whatever process is running then.
            self.guard("monkey")
            out = self.adb(
                "shell", "monkey", "-p", PACKAGE,
                "--pct-syskeys", "0", "--pct-appswitch", "0", "--pct-anyevent", "0",
                "--pct-nav", "0", "--pct-majornav", "5", "--pct-trackball", "0",
                "--pct-touch", "50", "--pct-motion", "35",
                "--throttle", "60", "-s", str(seed), "-v", str(events),
                # 60 ms between events, and a slow frame can double that.
                timeout=120 + events * 0.06 * 4,
            )
        finally:
            self.restore_system_bars()
            if airplane == "0":
                self.adb("shell", "cmd", "connectivity", "airplane-mode", "disable")
            if zen == "0":
                self.adb("shell", "cmd", "notification", "set_dnd", "off")
            # Read back: a setting left changed is said, not assumed fixed.
            for setting, was in (("airplane_mode_on", airplane), ("zen_mode", zen)):
                now = self.adb("shell", "settings", "get", "global", setting).strip()
                if was and now != was:
                    self.flags.append(
                        f"**cleanup**: `{setting}` was {was} before the monkey and is {now} after it."
                    )
        (self.out / f"monkey-{seed}.log").write_text(out)
        if "// CRASH" in out or "// NOT RESPONDING" in out:
            self.flags.append(f"**monkey seed {seed}**: monkey saw a crash or freeze; see monkey-{seed}.log")
        self.notes.append(f"monkey: {events} random events, seed {seed}.")
        if not self.healthy(f"monkey seed {seed}"):
            self.relaunch()
        self.shot(f"after-monkey-{seed}")

    def restore_system_bars(self) -> None:
        """Turns the shade, Home and Recents back on, trying a few times; if
        that fails, the report says how to do it by hand."""
        for _ in range(3):
            try:
                # adb drops the device command's exit status; echo it.
                done = self.adb(
                    "shell", "cmd statusbar send-disable-flag none; echo rc=$?", timeout=20
                )
                self.adb("shell", "cmd", "statusbar", "collapse", timeout=20)
                if "rc=0" in done and not self.bars_disabled():
                    return
            except subprocess.TimeoutExpired:
                pass
            time.sleep(2)
        self.flags.append(
            f"**cleanup**: could not turn the shade, Home and Recents back on; run "
            f"`adb -s {self.serial} shell cmd statusbar send-disable-flag none`"
        )

    def bars_disabled(self) -> bool:
        """Whether System UI still holds a disable flag, from the
        `mDisabled1=0x...` lines of `dumpsys statusbar`. An image that
        prints none cannot be checked, which the notes say."""
        seen = False
        for line in self.adb("shell", "dumpsys", "statusbar", timeout=20).splitlines():
            for field in line.split():
                if field.startswith(("mDisabled1=", "mDisabled2=")):
                    seen = True
                    value = field.split("=", 1)[1]
                    if value not in ("0", "0x0", "0x00000000"):
                        return True
        if not seen:
            self.notes.append("cleanup: this image's `dumpsys statusbar` shows no disable flags to check.")
        return False

    # Report ------------------------------------------------------------------

    def contact_sheet(self) -> Path:
        thumb_w, thumb_h, label = 180, 400, 28
        columns = 8
        rows = (len(self.shots) + columns - 1) // columns
        sheet = Image.new("RGB", (columns * thumb_w, rows * (thumb_h + label)), "white")
        draw = ImageDraw.Draw(sheet)
        for index, (name, path) in enumerate(self.shots):
            x = (index % columns) * thumb_w
            y = (index // columns) * (thumb_h + label)
            sheet.paste(Image.open(path).convert("RGB").resize((thumb_w, thumb_h)), (x, y))
            draw.text((x + 4, y + thumb_h + 6), name[:28], fill="black")
        path = self.out / "contact-sheet.png"
        sheet.save(path)
        return path

    def report(self) -> Path:
        sheet = self.contact_sheet() if self.shots else "none, no screenshots"
        lines = [
            "# Spotifast emulator crawl",
            "",
            f"Device `{self.serial}`, {time.strftime('%Y-%m-%d %H:%M')}, {len(self.shots)} screenshots.",
            "",
            f"## Flags ({len(self.flags)})",
            "",
            *(f"- {flag}" for flag in self.flags),
            *([] if self.flags else ["None."]),
            "",
            "## Notes",
            "",
            *(f"- {note}" for note in self.notes),
            "",
            f"Contact sheet: `{sheet}`",
        ]
        path = self.out / "report.md"
        path.write_text("\n".join(lines) + "\n")
        return path


# The tab bar's buttons and the band of the page between the top chips and
# the mini player, as fractions of a 20:9 phone screen.
TAB_Y = 0.935
TABS = {"Home": 0.125, "Search": 0.375, "Library": 0.625}
CONTENT_TOP = 0.14
CONTENT_BOTTOM = 0.83


def demo_marked(serial: str) -> bool:
    """Whether the app on `serial` starts on demo data (its `files/demo`
    marker), so the crawl touches no Spotify account."""
    run = subprocess.run(
        # adb joins its arguments with spaces for the device's shell, so the
        # script needs its own quotes to reach `sh -c` as one argument.
        ["adb", "-s", serial, "shell", "run-as", PACKAGE, "sh", "-c", "'test -e files/demo && echo demo'"],
        check=False,
        capture_output=True,
        text=True,
        timeout=30,
    )
    return run.stdout.strip() == "demo"


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--agent-device", default=os.environ.get("AGENT_DEVICE"))
    parser.add_argument("--serial", default="emulator-5554")
    parser.add_argument("--out", type=Path, default=Path.home() / ".cache/spotifast-dev/crawl")
    parser.add_argument("--allow-device", action="store_true", help="crawl a real phone too")
    parser.add_argument(
        "--allow-live",
        action="store_true",
        help="crawl without the demo marker, on a signed-in Spotify account",
    )
    parser.add_argument(
        "--checks",
        default="colours,vertical,sideways,taps,background",
        help="comma list: colours,vertical,sideways,taps,background"
    )
    parser.add_argument("--tabs", default=",".join(TABS), help="comma list of " + ",".join(TABS))
    parser.add_argument("--monkey", type=int, default=0, help="random events after the checks")
    parser.add_argument("--seed", type=int, default=7, help="the monkey's seed")
    args = parser.parse_args()
    if not args.agent_device:
        parser.error("give --agent-device or set AGENT_DEVICE (T3's device_open prints it)")
    if not args.serial.startswith("emulator-") and not args.allow_device:
        parser.error(f"{args.serial} is not an emulator; pass --allow-device to crawl it")
    if not args.allow_live and not demo_marked(args.serial):
        parser.error(
            f"{PACKAGE} on {args.serial} has no demo marker, so the crawl would play and record a real "
            f"account; run `adb -s {args.serial} shell run-as {PACKAGE} touch files/demo` and restart "
            "the app, or pass --allow-live"
        )
    run_out = args.out / time.strftime("%Y%m%d-%H%M%S")
    run_out.mkdir(parents=True)
    crawl = Crawl(args.agent_device, args.serial, run_out, live=args.allow_live)
    # The device tool swaps in its own invisible keyboard; put the user's
    # back afterwards, or the next look at a text field shows no keyboard.
    keyboard = crawl.adb("shell", "settings", "get", "secure", "default_input_method").strip()
    if "agentdevice" in keyboard:
        # An earlier session left the tool's own keyboard selected: put back
        # the first real one instead.
        real = [ime for ime in crawl.adb("shell", "ime", "list", "-s").split() if "agentdevice" not in ime]
        keyboard = real[0] if real else ""
    try:
        return crawl_all(crawl, args)
    finally:
        if keyboard and keyboard != "null":
            crawl.adb("shell", "ime", "set", keyboard)
            now = crawl.adb("shell", "settings", "get", "secure", "default_input_method").strip()
            if now != keyboard:
                print(
                    f"crawl: the keyboard is {now}, not {keyboard} as before; "
                    f"run `adb -s {crawl.serial} shell ime set {keyboard}`",
                    file=sys.stderr,
                )


def crawl_all(crawl: Crawl, args: argparse.Namespace) -> int:
    crawl.skip_old_log()
    try:
        crawl.relaunch()
        crawl.shot("launch")  # also learns the screen size
        stuck = crawl.preflight()
        if stuck:
            print(f"crawl: {stuck}", file=sys.stderr)
            return 2
        crawl.healthy("launch")
        checks = args.checks.split(",")
        for name in args.tabs.split(","):
            x = TABS[name]
            if "colours" in checks:
                crawl.check_colours(name, x)
            if "vertical" in checks:
                crawl.check_vertical(name, x)
            if "sideways" in checks:
                crawl.check_sideways(name, x)
            if "taps" in checks:
                crawl.check_taps(name, x)
        if "background" in checks:
            crawl.check_background()
        if args.monkey:
            crawl.monkey(args.monkey, args.seed)
    finally:
        # Also when the crawl stops early: the crashes logged before it
        # stopped and the flags so far still reach the report.
        try:
            crawl.flag_log("end")
        except (OSError, subprocess.SubprocessError) as error:
            crawl.flags.append(f"**end**: could not read the log: {error}")
        path = crawl.report()
        print(path.read_text())
    return 1 if crawl.flags else 0


if __name__ == "__main__":
    sys.exit(main())
