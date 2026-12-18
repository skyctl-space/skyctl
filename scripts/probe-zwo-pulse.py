#!/usr/bin/env python3
"""Spike P: how long does a ZWO AM3 (or AM5) guide pulse really last, and how far does it move the mount? (stage 1 plan, Track D2; PR 22c waits for this.)

Written for the AM3 (the only mount whose protocol was ever checked, firmware 1.8.8). The AM5 answers `:GVP#` as `AM5` and the app's driver treats it
like the AM3, but nobody has run this script, or the app, on an AM5 with real pulses: the first read-only step prints the model; on an AM5 the
numbers are the first ones ever taken, so read them as new data, not as a check of old ones.

    python3 scripts/probe-zwo-pulse.py --dry-run                    (a built-in fake mount: try it first, anywhere, moves nothing)
    python3 scripts/probe-zwo-pulse.py /dev/ttyACM0                 (USB serial, 9600 baud; macOS: /dev/cu.usbmodem...)
    python3 scripts/probe-zwo-pulse.py tcp://192.168.x.y:4030       (the mount's Wi-Fi, ZWO text protocol over TCP; untested, and SkyCtl itself has NO Wi-Fi driver)
    python3 scripts/probe-zwo-pulse.py ble://<mount's name>         (Bluetooth, the name the mount advertises, AM3_... or AM5_...; needs `pip install bleak`; untested, see docs/project/zwo-ble-protocol.md)

THIS MOVES THE MOUNT. Run it only with the owner present, the mount tracking, the telescope clear of the pier and cables, a hand on the power switch.
Close SkyCtl's mount connection first (stop the service on the Pi: only one client can talk to the mount, and the app would stop the moves it
does not know). Nothing is sent without your typing `y` at a prompt that shows the exact commands (there is no --yes); the key `q` (or Ctrl-C)
aborts at any moment: the four guide stops are sent and the run ends. The script NEVER sends `:Q#` (it may stop tracking on an AM3, never
checked), a slew, a go to, a sync, or any setting but the guide rate `:Rg<x>#`.

What it does, in this order (shortest and Dec first, so the first moves are the smallest and the easiest to see):
  1. read-only: model (:GVP#), flags (:GU#), position (:GAST#); asks to proceed.
  2. timing, per length (10, 20, 50, 100, 200, 400, 1000, 2500 ms): ONE pulse, then :GU# is read as fast as the link allows and the time the
     guide-active flag (the digit after `GM010`, section 8a of the protocol notes) stays on is recorded. The reads cost 60 to 200 ms each, so a
     pulse shorter than that may never be seen on: that is a result too (`flag_seen=0`).
  3. displacement, per length and axis: N pulses in one direction, N in the other (the mount ends where it started), the position read before
     and after each series; displacement per pulse = (after - before) / N, against the expected one (guide rate x length). Averaging N pulses is
     what makes a 10 ms pulse measurable (the RA read is quantised to 1 s of time = 15 arcsec, Dec to 1 arcsec).
The output is `zwo-pulse-<stamp>.csv` and `zwo-pulse-<stamp>-summary.txt` in the folder given with --out (default: the current one). Nothing
about the place is written: no device path, address, name or coordinate (only differences of position), and the files are checked for it before
they are written. Needs Python 3 only (pyserial and bleak are used if present).
"""
import argparse
import csv
import math
import os
import re
import select
import socket
import sys
import time

LENGTHS_MS = [10, 20, 50, 100, 200, 400, 1000, 2500]   # safe order: ascending
STOPS = [":Mge0000#", ":Mgw0000#", ":Mgn0000#", ":Mgs0000#"]
SIDEREAL_ARCSEC_PER_S = 15.0410686
BLE_SERVICE_CHAR = "0000ff01-0000-1000-8000-00805f9b34fb"
BLE_OPENER = ":BS20240222071513#"
# what each command is allowed to be: the whole vocabulary of this script, checked before anything is written to a port
ALLOWED = re.compile(r"^:(GVP|GU|GAST|BS\d{14}|Rg0\.[1-9]|Mg[ewns]\d{4})#$")
CSV_FIELDS = ["phase", "axis", "direction", "length_ms", "pulses", "guide_rate_mult", "expected_arcsec_per_pulse", "measured_arcsec_per_pulse",
              "ratio", "flag_seen", "flag_on_ms", "read_interval_ms", "note"]


class Abort(Exception):
    pass


# ---------------------------------------------------------------------------------------------------------------- parsing

def guide_flag(flags):
    """The guide-active digit of a :GU# reply (`NGM010000211`: the fourth digit after GM; 1 = a guide move runs). None if the reply has no GM part."""
    i = flags.find("GM")
    if i < 0 or len(flags) <= i + 5:
        return None
    return flags[i + 5] == "1"


def tracking_on(flags):
    """:GU# flags are lower case (`n`) when tracking is OFF."""
    return "n" not in flags


def parse_gast(reply):
    """`date&time&offset#RA&Dec#flags#` -> (ra_hours, dec_degrees, flags) or None. The date, time and offset (they say where the mount is) are dropped."""
    parts = reply.split("#")
    if len(parts) < 3 or "&" not in parts[1]:
        return None
    ra, dec = parts[1].split("&", 1)
    try:
        h, m, s = (float(v) for v in ra.strip().split(":"))
        dec = dec.strip()
        sign = -1.0 if dec.startswith("-") else 1.0
        d, rest = dec.lstrip("+-").split("*")
        mi, se = rest.split(":")
        return h + m / 60 + s / 3600, sign * (float(d) + float(mi) / 60 + float(se) / 3600), parts[2]
    except ValueError:
        return None


def displacement_arcsec(before, after, axis):
    """Signed displacement between two (ra_h, dec_deg) positions along `axis` ('dec': north positive; 'ra': east positive), in arcsec on the sky."""
    if axis == "dec":
        return (after[1] - before[1]) * 3600.0
    dra = after[0] - before[0]
    if dra > 12:
        dra -= 24
    if dra < -12:
        dra += 24
    return dra * 15.0 * 3600.0 * math.cos(math.radians((before[1] + after[1]) / 2))


def expected_arcsec(length_ms, mult):
    return mult * SIDEREAL_ARCSEC_PER_S * length_ms / 1000.0


def redact(text):
    """Takes out what must not be in a file that is sent around: device paths, hosts and addresses, MAC addresses, mount names, coordinates."""
    t = re.sub(r"(/dev/[\w./-]+|COM\d+)", "<port>", text)
    t = re.sub(r"\b(?:[0-9A-Fa-f]{2}[:-]){5}[0-9A-Fa-f]{2}\b", "<address>", t)
    t = re.sub(r"\b\d{1,3}(?:\.\d{1,3}){3}(?::\d+)?\b", "<host>", t)
    t = re.sub(r"(tcp|ble)://\S+", r"\1://<host>", t)
    t = re.sub(r"\bAM[35]\w*_\S+", "AM_<name>", t)
    t = re.sub(r"[+-]\d{1,3}\*\d{2}:\d{2}", "<coordinate>", t)
    t = re.sub(r"\b\d{2}/\d{2}/\d{2}&\d{2}:\d{2}:\d{2}&[+-]\d{2}:\d{2}", "<date and time>", t)
    return t


def summarise(rows, started_note=""):
    """The short text for the owner: per length the real duration, the displacement ratio, and what R8 asks (pulses honoured down to 50 ms)."""
    out = ["Spike P: ZWO AM3 timed guide pulses " + started_note, ""]
    out.append("length ms | flag on for (ms) | displacement measured / expected, by axis and direction")
    by = {}
    for r in rows:
        by.setdefault(int(r["length_ms"]), []).append(r)
    verdict_ok = True
    for ms in sorted(by):
        timing = [r for r in by[ms] if r["phase"] == "timing"]
        disp = [r for r in by[ms] if r["phase"] == "displacement"]
        t = ""
        if timing:
            r = timing[0]
            t = f"{float(r['flag_on_ms']):.0f}" if str(r["flag_seen"]) == "1" else "never seen on"
            t += f" (read every {float(r['read_interval_ms']):.0f} ms)"
        d = "; ".join(f"{r['axis']} {r['direction']}: {float(r['ratio']):.2f}" if r["ratio"] not in ("", None) else f"{r['axis']} {r['direction']}: n/a" for r in disp)
        out.append(f"{ms:>9} | {t:<30} | {d}")
        if ms >= 50:
            for r in [r for r in disp if r["axis"] == "dec"]:   # RA is read to 15 arcsec: shown, not judged
                try:
                    ratio = float(r["ratio"])
                except (TypeError, ValueError):
                    verdict_ok = False
                    continue
                if not 0.75 <= ratio <= 1.25:
                    verdict_ok = False
    out += ["", "R8 reading (a hint, the owner decides): the real-length pulse is honoured down to 50 ms when every Dec ratio from 50 ms up is between 0.75 and 1.25 (RA is read to 15 arcsec: shown, not judged),",
            "the flag is never still on 1.5 s after a pulse (no `guide_pulse_stuck` look-alike) and the two directions agree.",
            "THIS RUN: " + ("every Dec ratio from 50 ms up is inside 0.75 to 1.25." if verdict_ok and by else "NOT all Dec ratios from 50 ms up are inside 0.75 to 1.25 (or none were measured): do not switch PR 22c on."),
            "Bring back this file and the CSV. A ratio far from 1 below 100 ms means the mount rounds a short pulse up or ignores it."]
    return "\n".join(out) + "\n"


# --------------------------------------------------------------------------------------------------------------- transports

class Transport:
    """ask(cmd, segments): send and read `segments` '#'-terminated parts (0: no reply expected). now() and sleep() so the fake can run on a virtual clock."""
    name = "?"

    def ask(self, cmd, segments=0):
        raise NotImplementedError

    def now(self):
        return time.monotonic()

    def sleep(self, s):
        time.sleep(s)

    def close(self):
        pass


class SerialTransport(Transport):
    name = "serial"

    def __init__(self, path):
        try:
            import serial
            self.port = serial.Serial(path, 9600, timeout=0.3)
            self.fd = None
        except ImportError:
            import termios
            self.port = None
            self.fd = os.open(path, os.O_RDWR | os.O_NOCTTY | os.O_NONBLOCK)
            a = termios.tcgetattr(self.fd)
            a[0] = 0
            a[1] = 0
            a[3] = 0
            a[2] = termios.CS8 | termios.CREAD | termios.CLOCAL
            a[4] = a[5] = termios.B9600
            a[6][termios.VMIN] = 0
            a[6][termios.VTIME] = 0
            termios.tcsetattr(self.fd, termios.TCSANOW, a)
            termios.tcflush(self.fd, termios.TCIOFLUSH)
        time.sleep(1.0)

    def ask(self, cmd, segments=0):
        if self.port:
            self.port.write(cmd.encode())
            if not segments:
                return ""
            out = b""
            for _ in range(segments):
                out += self.port.read_until(b"#")
            return out.decode("latin-1")
        os.write(self.fd, cmd.encode())
        if not segments:
            return ""
        out, end = b"", time.time() + 1.5
        while time.time() < end and out.count(b"#") < segments:
            r, _, _ = select.select([self.fd], [], [], 0.05)
            if r:
                out += os.read(self.fd, 256)
        return out.decode("latin-1")


class TcpTransport(Transport):
    name = "tcp"

    def __init__(self, hostport):
        host, _, port = hostport.partition(":")
        self.sock = socket.create_connection((host, int(port or 4030)), timeout=3)
        self.sock.settimeout(1.5)

    def ask(self, cmd, segments=0):
        self.sock.sendall(cmd.encode())
        out = b""
        while segments and out.count(b"#") < segments:
            try:
                chunk = self.sock.recv(256)
            except socket.timeout:
                break
            if not chunk:
                break
            out += chunk
        return out.decode("latin-1")


class BleTransport(Transport):
    """Serial-over-BLE as in docs/project/zwo-ble-protocol.md: the session opener, writes with response to ff01, replies as notifications. Needs bleak."""
    name = "ble"

    def __init__(self, name):
        import asyncio
        import threading
        from bleak import BleakClient, BleakScanner
        self.asyncio = asyncio
        self.loop = asyncio.new_event_loop()
        threading.Thread(target=self.loop.run_forever, daemon=True).start()
        self.buf = ""

        async def go():
            dev = await BleakScanner.find_device_by_name(name, timeout=15)
            if dev is None:
                raise SystemExit("no Bluetooth device with that name was found (the mount accepts one client: close the phone app and the SkyCtl service)")
            self.client = BleakClient(dev)
            await self.client.connect()
            await self.client.start_notify(BLE_SERVICE_CHAR, lambda _h, d: setattr(self, "buf", self.buf + bytes(d).decode("latin-1")))
        self._run(go())
        self.ask(BLE_OPENER, 1)

    def _run(self, coro):
        return self.asyncio.run_coroutine_threadsafe(coro, self.loop).result(30)

    def ask(self, cmd, segments=0):
        self.buf = ""
        self._run(self.client.write_gatt_char(BLE_SERVICE_CHAR, cmd.encode(), response=True))
        end = time.time() + 2.0
        while segments and self.buf.count("#") < segments and time.time() < end:
            time.sleep(0.01)
        return self.buf

    def close(self):
        try:
            self._run(self.client.disconnect())
        except Exception:
            pass


class FakeMount(Transport):
    """A fake AM3 on a virtual clock (each command costs `latency` s). It models what the spike asks: the guide flag, a guide move of the length
    asked (or `rounds_up_to`/`ignores_below`, to play a mount that does not honour short pulses), the position, and the stops."""
    name = "fake"

    def __init__(self, latency=0.06, rounds_up_to=0, ignores_below=0, stuck=False, tracking=True):
        self.t = 0.0
        self.latency = latency
        self.rounds_up_to = rounds_up_to
        self.ignores_below = ignores_below
        self.stuck = stuck
        self.tracking = tracking
        self.mult = 0.5
        self.ra_h, self.dec = 6.2501, 20.0003     # synthetic, not a place
        self.moves = []                            # (axis_sign, end_time, start_time, ms)
        self.log = []

    def now(self):
        return self.t

    def sleep(self, s):
        self.t += s
        self._settle()

    def _active(self):
        return any(m[1] > self.t for m in self.moves)

    def _settle(self):
        for m in [m for m in self.moves if m[1] <= self.t]:
            self.moves.remove(m)
            self._apply(m[0], (m[1] - m[2]))

    def _apply(self, axis_dir, seconds):
        arc = self.mult * SIDEREAL_ARCSEC_PER_S * seconds
        axis, sign = axis_dir
        if axis == "dec":
            self.dec += sign * arc / 3600.0
        else:
            self.ra_h += sign * arc / 3600.0 / 15.0 / math.cos(math.radians(self.dec))

    def ask(self, cmd, segments=0):
        assert ALLOWED.match(cmd), f"the fake refuses {cmd!r}"
        self.log.append(cmd)
        self.t += self.latency
        self._settle()
        if cmd == ":GVP#":
            return "AM3#"
        if cmd == ":GU#":
            return ("N" if self.tracking else "nN") + "GM010%d00211#" % (1 if self._active() else 0)
        if cmd == ":GAST#":
            ra = self.ra_h
            q = lambda x, n: round(x * n) / n          # the mount's read resolution: 1 s of RA, 1 arcsec of Dec
            ra_s = int(round(ra * 3600)) % 86400
            dec = self.dec
            ds = int(round(abs(dec) * 3600))
            return "01/01/26&00:00:00&+00:00#%02d:%02d:%02d&%s%02d*%02d:%02d#%s#" % (
                ra_s // 3600, ra_s // 60 % 60, ra_s % 60, "-" if dec < 0 else "+", ds // 3600, ds // 60 % 60, ds % 60, "NGM010000211")
        m = re.match(r":Rg0\.(\d)#", cmd)
        if m:
            self.mult = int(m.group(1)) / 10.0
            return ""
        m = re.match(r":Mg([ewns])(\d{4})#", cmd)
        if m:
            d, ms = m.group(1), int(m.group(2))
            axis, sign = {"e": ("ra", 1), "w": ("ra", -1), "n": ("dec", 1), "s": ("dec", -1)}[d]
            # a stop of one axis (0000) ends that axis' move now (its distance so far is applied)
            for mv in [mv for mv in self.moves if mv[0][0] == axis]:
                self.moves.remove(mv)
                if not self.stuck:
                    self._apply(mv[0], max(0.0, self.t - mv[2]))
                else:
                    self.moves.append(mv)
            if ms == 0 or ms < self.ignores_below:
                return ""
            ms = max(ms, self.rounds_up_to)
            self.moves.append(((axis, sign), self.t + (14.0 if self.stuck else ms / 1000.0), self.t, ms))
            return ""
        raise AssertionError(cmd)


# -------------------------------------------------------------------------------------------------------------------- the run

class Keys:
    """A hard abort key: `q` (or Ctrl-C) at any time. Only on a terminal; the fake run has none."""

    def __init__(self):
        self.old = None
        self.tty = sys.stdin.isatty()

    def __enter__(self):
        if self.tty:
            import termios
            import tty
            self.old = termios.tcgetattr(sys.stdin)
            tty.setcbreak(sys.stdin)
        return self

    def __exit__(self, *a):
        if self.old is not None:
            import termios
            termios.tcsetattr(sys.stdin, termios.TCSADRAIN, self.old)

    def pressed(self):
        if not self.tty:
            return False
        r, _, _ = select.select([sys.stdin], [], [], 0)
        return bool(r) and sys.stdin.read(1).lower() == "q"


class Probe:
    def __init__(self, tr, keys, confirm, mult=0.5, repeats=10, lengths=None, axes=("dec", "ra"), out=print):
        self.tr, self.keys, self.confirm, self.mult, self.repeats = tr, keys, confirm, mult, repeats
        self.lengths, self.axes, self.out = lengths or LENGTHS_MS, axes, out
        self.rows = []
        self.sent = []

    # every command goes through here: allowed vocabulary, and the abort key is looked at before each one
    def send(self, cmd, segments=0):
        if not ALLOWED.match(cmd):
            raise AssertionError(f"not a command of this script: {cmd!r}")
        if self.keys.pressed():
            raise Abort("abort key")
        self.sent.append(cmd)
        return self.tr.ask(cmd, segments)

    def stop_series(self):
        for c in STOPS:
            try:
                self.tr.ask(c, 0)
                self.sent.append(c)
            except Exception as e:   # keep sending the others
                self.out(f"  stop {c} failed: {e}")

    def ok(self, what, cmds):
        shown = "  ".join(cmds)
        if not self.confirm(f"{what}\n  commands: {shown}\n  type y to send them, anything else to end the run (q aborts at any time): "):
            raise Abort("not confirmed")

    def read_state(self):
        flags = self.send(":GU#", 1).strip()
        pos = parse_gast(self.send(":GAST#", 3))
        if pos is None:
            raise RuntimeError("the position reply could not be read; is this a ZWO AM3 or AM5 (its :GAST# answers three parts)?")
        return flags, (pos[0], pos[1])

    def run(self):
        try:
            self.ok("Step 1, read-only: model, flags, position.", [":GVP#", ":GU#", ":GAST#"])
            model = self.send(":GVP#", 1).strip()
            if not model.startswith("AM3"):
                self.out(f"  NOTE: the model reads {model!r}; this script was written for the AM3. Carry on only if you accept that the numbers are new data.")
            flags, pos0 = self.read_state()
            self.out(f"  model {model}, flags {flags}, tracking {'on' if tracking_on(flags) else 'OFF'}")
            if not tracking_on(flags):
                raise Abort("the mount is not tracking; guide pulses need tracking: switch it on first (this script never does)")
            if guide_flag(flags):
                raise Abort("the guide flag is already on: something else is moving the mount")
            self.send_rate()
            for ms in self.lengths:
                self.timing(ms)
            for axis in self.axes:
                for ms in self.lengths:
                    self.displacement(axis, ms)
        except Abort as a:
            self.out(f"ABORT: {a}." + (" Sending the four guide stops." if self.moved() else " Nothing that moves was sent."))
            if self.moved():
                self.stop_series()
            self.rows.append(self.row("abort", "", "", 0, 0, note=str(a)))
        except KeyboardInterrupt:
            self.out("ABORT (Ctrl-C). Sending the four guide stops.")
            self.stop_series()
            self.rows.append(self.row("abort", "", "", 0, 0, note="ctrl-c"))
        return self.rows

    def moved(self):
        """Whether anything that can move the mount has been sent (a stop series is only worth sending then)."""
        return any(c.startswith(":Mg") and not c.endswith("0000#") for c in self.sent)

    def send_rate(self):
        self.ok(f"Guide rate {self.mult} x sidereal for the whole run (it is the only setting this script changes).", [f":Rg{self.mult:.1f}#"])
        self.send(f":Rg{self.mult:.1f}#")

    def row(self, phase, axis, direction, ms, n, **kw):
        r = {k: "" for k in CSV_FIELDS}
        r.update(phase=phase, axis=axis, direction=direction, length_ms=ms, pulses=n, guide_rate_mult=self.mult)
        r.update({k: v for k, v in kw.items()})
        return r

    def timing(self, ms):
        cmd = f":Mgn{ms:04d}#"
        self.ok(f"Timing, {ms} ms north, ONE pulse: the flag is read until it clears.", [cmd, ":GU#", "..."])
        self.settle()
        t0 = self.tr.now()
        self.send(cmd)
        t_sent = self.tr.now()
        reads, first_on, last_on, first_off = 0, None, None, None
        while self.tr.now() - t0 < ms / 1000.0 + 6.0:
            tr0 = self.tr.now()
            f = self.send(":GU#", 1)
            reads += 1
            on = guide_flag(f)
            if on:
                first_on = first_on if first_on is not None else tr0
                last_on = self.tr.now()
            elif first_on is not None or self.tr.now() - t_sent > ms / 1000.0 + 0.5:
                first_off = self.tr.now()
                break
        interval = (self.tr.now() - t_sent) / max(1, reads) * 1000.0
        seen = first_on is not None
        # the flag was on from our send to the first read that found it off; the real length is bracketed by the last read that saw it on and the first that did not
        on_ms = ((first_off or self.tr.now()) - t_sent) * 1000.0 if seen else 0.0
        note = "" if seen else "the flag was never seen on (the pulse is shorter than the read interval, or the mount ignored it)"
        if seen and first_off is None:
            note = "the flag was still on 6 s after the pulse: the stop series is sent"
            self.stop_series()
        self.rows.append(self.row("timing", "dec", "n", ms, 1, flag_seen=int(seen), flag_on_ms=f"{on_ms:.0f}", read_interval_ms=f"{interval:.0f}", note=note))
        self.out(f"  {ms} ms: flag {'on for about %d ms' % on_ms if seen else 'never seen on'} (read every {interval:.0f} ms)")

    def settle(self):
        self.tr.sleep(1.0)

    def displacement(self, axis, ms):
        dirs = [("n", "s")] if axis == "dec" else [("e", "w")]
        # enough pulses for the series to move about 20 arcsec (the position is read to 1 arcsec in Dec and 15 arcsec in RA), at most 50
        need = min(50, math.ceil((20.0 if axis == "dec" else 90.0) / expected_arcsec(ms, self.mult)))
        n = max(self.repeats if ms < 1000 else max(2, self.repeats // 5), need if ms < 1000 else 2)
        for d in dirs[0]:
            cmd = f":Mg{d}{ms:04d}#"
            self.ok(f"Displacement, {axis}, {n} pulses of {ms} ms with {cmd} (about {n * (ms / 1000 + 0.6):.0f} s; the other direction follows with the same count).", [cmd, f"x{n}", ":GAST#"])
            self.settle()
            _, before = self.read_state()
            for _ in range(n):
                self.send(cmd)
                self.tr.sleep(ms / 1000.0 + 0.5)      # the pulse, then the mount's own end: never a second one on top of a running one
            self.tr.sleep(1.0)
            flags, after = self.read_state()
            moved = displacement_arcsec(before, after, axis) / n
            exp = expected_arcsec(ms, self.mult) * (1 if d in "ne" else -1)
            ratio = moved / exp if exp else float("nan")
            note = "the guide flag is still on after the series: stop series sent" if guide_flag(flags) else ""
            if note:
                self.stop_series()
            self.rows.append(self.row("displacement", axis, d, ms, n, expected_arcsec_per_pulse=f"{exp:.2f}", measured_arcsec_per_pulse=f"{moved:.2f}", ratio=f"{ratio:.3f}", note=note))
            self.out(f"  {axis} {d} {ms} ms x{n}: {moved:+.2f} arcsec per pulse, expected {exp:+.2f}, ratio {ratio:.2f}")


def write_outputs(rows, folder, stamp, note):
    os.makedirs(folder, exist_ok=True)
    csv_path = os.path.join(folder, f"zwo-pulse-{stamp}.csv")
    txt_path = os.path.join(folder, f"zwo-pulse-{stamp}-summary.txt")
    summary = summarise(rows, note)
    with open(csv_path, "w", newline="") as f:
        w = csv.DictWriter(f, fieldnames=CSV_FIELDS)
        w.writeheader()
        for r in rows:
            r = dict(r)
            r["note"] = redact(str(r.get("note", "")))
            w.writerow(r)
    with open(txt_path, "w") as f:
        f.write(redact(summary))
    return csv_path, txt_path


def main(argv=None, transport=None, confirm=None):
    ap = argparse.ArgumentParser(description="Spike P: real length and displacement of ZWO AM3 (AM5 untested) guide pulses. Moves the mount; see the top of the file.")
    ap.add_argument("target", nargs="?", help="/dev/ttyACM0, COM3, tcp://host:4030 or ble://<name the mount advertises> (not needed with --dry-run)")
    ap.add_argument("--dry-run", action="store_true", help="talk to a built-in fake mount; moves nothing")
    ap.add_argument("--fake-rounds-up-to", type=int, default=0, help="(dry run) the fake mount rounds a pulse up to this many ms")
    ap.add_argument("--auto-confirm-fake", action="store_true", help="(dry run only) answer the prompts with y, for the tests")
    ap.add_argument("--repeats", type=int, default=10, help="pulses per series for lengths under 1000 ms (default 10; the plan asked for up to 50)")
    ap.add_argument("--rate", type=float, default=0.5, help="guide rate, x sidereal, 0.1 to 0.9 (default 0.5)")
    ap.add_argument("--lengths", default=",".join(map(str, LENGTHS_MS)), help="comma separated, ms (default %(default)s)")
    ap.add_argument("--axes", default="dec,ra", help="dec, ra or dec,ra (default dec,ra)")
    ap.add_argument("--out", default=".", help="folder for the CSV and the summary")
    a = ap.parse_args(argv)
    if a.auto_confirm_fake and not a.dry_run:
        ap.error("--auto-confirm-fake works only with --dry-run: a real mount is never moved without a typed y")
    if not 0.1 <= a.rate <= 0.9:
        ap.error("--rate is 0.1 to 0.9")
    lengths = [int(x) for x in a.lengths.split(",")]
    if any(not 1 <= x <= 3000 for x in lengths):
        ap.error("lengths are 1 to 3000 ms (the AM3's own cap)")
    if transport is None:
        if a.dry_run:
            transport = FakeMount(rounds_up_to=a.fake_rounds_up_to)
        elif not a.target:
            ap.error("give the mount's port, or --dry-run")
        elif a.target.startswith("tcp://"):
            transport = TcpTransport(a.target[6:])
        elif a.target.startswith("ble://"):
            transport = BleTransport(a.target[6:])
        else:
            transport = SerialTransport(a.target)
    if confirm is None:
        confirm = (lambda prompt: (print(prompt + "y (auto, fake mount)") or True)) if a.auto_confirm_fake else (lambda prompt: input(prompt).strip().lower() == "y")
    with Keys() as keys:
        p = Probe(transport, keys, confirm, mult=round(a.rate, 1), repeats=a.repeats, lengths=lengths, axes=tuple(a.axes.split(",")))
        try:
            rows = p.run()
        finally:
            transport.close()
    stamp = time.strftime("%Y%m%d-%H%M%S")
    note = f"(transport {transport.name}, guide rate {p.mult} x sidereal, {a.repeats} pulses per series)"
    csv_path, txt_path = write_outputs(rows, a.out, stamp, note)
    print(open(txt_path).read())
    print(f"written: {os.path.basename(csv_path)} and {os.path.basename(txt_path)} in {a.out}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
