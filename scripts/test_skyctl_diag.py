#!/usr/bin/env python3
"""Tests for scripts/skyctl-diag: what it removes, that every step survives a machine without the tools, and that the bundle is made."""
import base64
import importlib.machinery
import importlib.util
import datetime
import hashlib
import http.server
import json
import math
import os
import sys
import tarfile
import tempfile
import threading
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
loader = importlib.machinery.SourceFileLoader("rfdiag", os.path.join(HERE, "skyctl-diag"))
spec = importlib.util.spec_from_loader("rfdiag", loader)
d = importlib.util.module_from_spec(spec)
loader.exec_module(d)


class Redaction(unittest.TestCase):
    def test_serial_numbers_coordinates_tokens_and_addresses_go(self):
        t = ("  iSerial                 3 CAMPXX0000000000000\n"
             "usb-ZWO_ASI533MC_Pro_0123456789ABCDEF-if00\n"
             '{"latitude": 9.93, "longitude": -84.08, "ble_token": "abc123"}\n'
             "lat=9.9312 lon=-84.0833\nMount at C4:5B:BE:12:34:56 password=hunter2\n")
        r = d.redact_text(t)
        for secret in ("CAMPXX0000000000000", "0123456789ABCDEF", "9.93", "84.08", "abc123", "C4:5B:BE:12:34:56", "hunter2"):
            self.assertNotIn(secret, r)
        r2 = d.redact_text("Mount :SLA+01234567# and :SLO-07654321# and :St+09:55:28# CAM Apollo-M MINI (CAMPXX0000000000000)\n  iSerial                 0 \n  bNumConfigurations      1\nusb 2-1: SerialNumber: ABCD1234 usb usb1: SerialNumber: xhci-hcd.0")
        for secret in ("01234567", "07654321", "09:55:28", "CAMPXX", "ABCD1234"):
            self.assertNotIn(secret, r2)
        self.assertIn("bNumConfigurations      1", r2)  # an empty iSerial must not eat the next line
        self.assertIn("xhci-hcd.0", r2)
        r3 = d.redact_text('{"t":"x","cmd":":GLS#","reply":"-0765432135972784010211","ms":13}\n{"cmd":":GU#","reply":"nNGM"}')
        self.assertNotIn("0765432", r3)
        self.assertIn("nNGM", r3)
        self.assertIn("ASI533MC", r)  # what we need to see stays

    def test_json_keys_are_removed_at_any_depth(self):
        j = d.redact_json({"a": {"site": {"latitude": 1.5}, "serial": "X", "name": "ok"}, "l": [{"token": "t"}]})
        self.assertEqual(j["a"]["site"], "<removed>")
        self.assertEqual(j["a"]["serial"], "<removed>")
        j2 = d.redact_json({"site_time": {"latitude_deg": 9.9, "longitude_deg": -84.1}, "Apollo-M MINI (CAMPXX0000000000000)": "x"})
        self.assertEqual(j2["site_time"], {"latitude_deg": "<removed>", "longitude_deg": "<removed>"})
        self.assertNotIn("CAMPXX", json.dumps(j2))
        self.assertEqual(j["a"]["name"], "ok")
        self.assertEqual(j["l"][0]["token"], "<removed>")


class AccessSecrets(unittest.TestCase):
    """Slice 2 of the setup track: the box keeps a password hash, sessions, tokens, pairing and reset codes and an audit log (ADRs 0064 to 0067).
    None of it may reach a diagnostics bundle."""

    CANARIES = ("sk_d_Zx9Qw3Er5Ty7Ui1Op2As4Df6Gh8Jk0Lm", "$argon2id$v=19$m=19456,t=2,p=1$c2FsdHNhbHRzYWx0$aGFzaGhhc2hoYXNoaGFzaA", "canaryCookieSecretValue0123456789abcdefABCDEF", "RESETCANARY-XYZ")

    def test_a_line_that_quotes_a_token_a_hash_or_a_cookie_is_cleaned(self):
        t = ('Authorization: Bearer sk_d_Zx9Qw3Er5Ty7Ui1Op2As4Df6Gh8Jk0Lm\n'
             '{"password": "$argon2id$v=19$m=19456,t=2,p=1$c2FsdHNhbHRzYWx0$aGFzaGhhc2hoYXNoaGFzaA"}\n'
             'Cookie: skyctl_session=canaryCookieSecretValue0123456789abcdefABCDEF; other=1\n')
        r = d.redact_text(t)
        for secret in self.CANARIES[:3]:
            self.assertNotIn(secret, r)
        self.assertIn("other=1", r)

    def test_the_json_keys_of_the_access_files_are_removed(self):
        j = d.redact_json({"password": "$argon2id$x", "sessions": [{"hash": "abc", "label": "phone"}], "hash": "abc", "reset_code": "RESETCANARY-XYZ", "cookie": "c", "label": "ok"})
        text = json.dumps(j)
        self.assertNotIn("abc", text)
        self.assertNotIn("RESETCANARY", text)
        self.assertEqual(j["label"], "ok")

    def test_the_bundle_never_reads_the_access_files_even_when_they_are_in_the_data_folder(self):
        with tempfile.TemporaryDirectory() as t:
            data = os.path.join(t, "data")
            os.makedirs(os.path.join(data, "audit"))
            os.makedirs(os.path.join(data, "logs", "2026-12-15"))
            with open(os.path.join(data, "auth.json"), "w") as f:
                f.write(json.dumps({"password": self.CANARIES[1], "sessions": [{"hash": self.CANARIES[2]}], "tokens": [{"hash": self.CANARIES[0]}]}))
            with open(os.path.join(data, "reset-code.json"), "w") as f:
                f.write(json.dumps({"hash": self.CANARIES[3]}))
            with open(os.path.join(data, "audit", "2026-12-15.jsonl"), "w") as f:
                f.write('{"seq":1,"event":"security.login_failed","address":"192.168.1.23"}\n')
            with open(os.path.join(data, "skyctl.json"), "w") as f:
                f.write(json.dumps({"box": {"name": "x"}}))
            with open(os.path.join(data, "logs", "2026-12-15", "events.jsonl"), "w") as f:
                f.write('{"event":"x"}\n')
            d.STATE_DIR = os.path.join(t, "state")
            d.APP_DIR = os.path.join(t, "no-app")
            d.APP_DATA = data
            d.API = "https://127.0.0.1:1"
            target = d.collect(assume_yes=True, camera=True, out_dir=t)
            with tarfile.open(target) as tar:
                names = tar.getnames()
                body = b"".join(tar.extractfile(m).read() for m in tar.getmembers() if m.isfile())
            for n in names:
                for bad in ("auth.json", "reset-code", "audit"):
                    self.assertNotIn(bad, os.path.basename(n), n)
            for secret in self.CANARIES:
                self.assertNotIn(secret.encode(), body)
            self.assertNotIn(b"192.168.1.23", body)
            self.assertTrue(any(n.endswith("/settings.json") for n in names))


class Links(unittest.TestCase):
    """N7 of the second review of #507: the collector runs as root and the state folder belongs to the service's account."""

    def test_a_link_in_the_state_folder_is_never_followed(self):
        with tempfile.TemporaryDirectory() as t:
            data = os.path.join(t, "data")
            os.makedirs(os.path.join(data, "audit"))
            os.makedirs(os.path.join(data, "logs", "2026-12-14"))
            os.makedirs(os.path.join(data, "logs", "2026-12-15"))
            secret = os.path.join(t, "root-only.txt")
            with open(secret, "w") as f:
                f.write('{"event":"ROOT-ONLY-CANARY"}\n')
            with open(os.path.join(data, "audit", "2026-12-15.jsonl"), "w") as f:
                f.write('{"event":"AUDIT-CANARY"}\n')
            with open(os.path.join(data, "logs", "2026-12-14", "events.jsonl"), "w") as f:
                f.write('{"event":"fine"}\n')
            os.symlink(secret, os.path.join(data, "logs", "2026-12-15", "x.jsonl"))          # a file that is a link
            os.symlink(os.path.join(data, "audit"), os.path.join(data, "logs", "2026-12-16"))  # a day folder that is a link
            os.symlink(secret, os.path.join(data, "skyctl.json"))                              # the settings file that is a link
            d.APP_DATA = data
            out = os.path.join(t, "out")
            d.app_internal_logs(out)
            body = ""
            for root, _, files in os.walk(out):
                for name in files:
                    body += open(os.path.join(root, name)).read()
            self.assertIn("fine", body)
            self.assertNotIn("ROOT-ONLY-CANARY", body)
            self.assertNotIn("AUDIT-CANARY", body)
            self.assertNotIn("ROOT-ONLY-CANARY", d.settings_json())


class LocalToken(unittest.TestCase):
    """F1 and F6 of the third review of #507."""

    def test_the_collector_signs_in_with_the_boxs_own_read_only_token_first(self):
        with tempfile.TemporaryDirectory() as t:
            d.APP_DATA = t
            old = d.service_setting
            try:
                d.service_setting = lambda k: {"SKYCTL_PASSWORD": "service-password-123", "SKYCTL_TOKEN": "sk_d_fromsettings000000000000"}.get(k, "")
                self.assertTrue(d.credential()[0].startswith("Bearer sk_d_"), "SKYCTL_TOKEN before the password")
                with open(os.path.join(t, "local-read-token"), "w") as f:
                    f.write("sk_r_" + "a" * 43 + "\n")
                os.chmod(os.path.join(t, "local-read-token"), 0o600)
                header, secrets = d.credential()
                self.assertEqual(header, "Bearer sk_r_" + "a" * 43, "the local token wins")
                self.assertIn("sk_r_" + "a" * 43, secrets)
                # what the bundle carries is cleaned of it
                self.assertNotIn("sk_r_" + "a" * 43, d.redact_text("Authorization: Bearer sk_r_" + "a" * 43))
                # a link or a hard link is not the token (a file of the box that is not this)
                os.remove(os.path.join(t, "local-read-token"))
                os.symlink(os.path.join(t, "x"), os.path.join(t, "local-read-token"))
                self.assertTrue(d.credential()[0].startswith("Bearer sk_d_"), "a link is not read")
            finally:
                d.service_setting = old

    def test_a_hard_link_to_another_file_of_the_state_folder_is_not_a_log(self):
        with tempfile.TemporaryDirectory() as t:
            data = os.path.join(t, "data")
            os.makedirs(os.path.join(data, "audit"))
            os.makedirs(os.path.join(data, "logs", "2026-12-15"))
            with open(os.path.join(data, "audit", "2026-12-15.jsonl"), "w") as f:
                f.write('{"event":"AUDIT-CANARY"}\n')
            os.link(os.path.join(data, "audit", "2026-12-15.jsonl"), os.path.join(data, "logs", "2026-12-15", "x.jsonl"))
            with open(os.path.join(data, "logs", "2026-12-15", "events.jsonl"), "w") as f:
                f.write('{"event":"fine"}\n')
            d.APP_DATA = data
            out = os.path.join(t, "out")
            d.app_internal_logs(out)
            body = ""
            for root, _, files in os.walk(out):
                for name in files:
                    body += open(os.path.join(root, name)).read()
            self.assertIn("fine", body)
            self.assertNotIn("AUDIT-CANARY", body)


class Crash(unittest.TestCase):
    def test_a_segfault_is_named(self):
        self.assertIn("SIGSEGV", d.describe_exit({"Result": "core-dump", "ExecMainStatus": "11"}))
        self.assertIn("SIGSEGV", d.describe_exit({"Result": "signal", "ExecMainStatus": "11"}))
        self.assertIn("out-of-memory", d.describe_exit({"Result": "oom-kill"}))
        self.assertIn("code 1", d.describe_exit({"Result": "exit-code", "ExecMainStatus": "1"}))

    def test_record_crash_writes_the_evidence(self):
        with tempfile.TemporaryDirectory() as t:
            d.STATE_DIR = t
            out = d.record_crash("abc", {"Result": "core-dump", "ExecMainStatus": "11"}, "signal 11")
            names = set(os.listdir(out))
            self.assertTrue({"summary.txt", "kernel.txt", "usb.txt", "machine.txt", "app-log-before-the-end.txt"} <= names)

    def test_the_log_is_rotated(self):
        with tempfile.TemporaryDirectory() as t:
            p = os.path.join(t, "w.jsonl")
            open(p, "w").write("x" * 10)
            d.WATCH_LOG_MAX = 5
            d.append(p, {"a": 1})
            self.assertTrue(os.path.exists(p + ".1"))
            self.assertEqual(json.loads(open(p).read())["a"], 1)


class Bundle(unittest.TestCase):
    def test_a_machine_without_any_of_the_tools_still_gives_a_bundle(self):
        with tempfile.TemporaryDirectory() as t:
            d.STATE_DIR = os.path.join(t, "state")
            d.APP_DIR = os.path.join(t, "no-app")
            d.APP_DATA = os.path.join(t, "no-data")
            d.API = "https://127.0.0.1:1"  # nothing listens
            target = d.collect(assume_yes=True, camera=True, out_dir=t)
            with tarfile.open(target) as tar:
                names = tar.getnames()
            for want in ("system.txt", "usb.txt", "dmesg.txt", "app-journal.txt", "settings.json", "camera-test.txt", "README.txt", "summary.txt", "manifest.json"):
                self.assertTrue(any(n.endswith("/" + want) for n in names), want)


class CameraPath(unittest.TestCase):
    def test_the_summary_line_is_the_newest_the_app_logged(self):
        with tempfile.TemporaryDirectory() as root:
            self.assertEqual(d.camera_path_line(root), "")
            os.makedirs(os.path.join(root, "journal"))
            with open(os.path.join(root, "journal", "app-journal.txt"), "w") as f:
                f.write("x camera path: the engine thread\ny camera opened: A (b), camera path: a thread of its own\nz\n")
            self.assertEqual(d.camera_path_line(root), "camera path: a thread of its own")


class ApiReach(unittest.TestCase):
    """The collector finds the app at the service's own address and signs in when there is a password."""

    def serve(self, password=None):
        seen = []

        class H(http.server.BaseHTTPRequestHandler):
            def do_GET(self):  # noqa: N802
                seen.append(self.headers.get("Authorization"))
                want = ("Basic " + base64.b64encode(b"skyctl:" + password.encode()).decode()) if password else None
                ok = want is None or self.headers.get("Authorization") == want
                body = json.dumps({"ok": True}).encode() if ok else b"{}"
                self.send_response(200 if ok else 401)
                self.end_headers()
                self.wfile.write(body)

            def log_message(self, *a):
                pass

        srv = http.server.HTTPServer(("127.0.0.1", 0), H)
        threading.Thread(target=srv.serve_forever, daemon=True).start()
        self.addCleanup(srv.server_close)
        self.addCleanup(srv.shutdown)
        return srv.server_address[1], seen

    def setUp(self):
        self.saved = (d.API, d.ENV_FILES, dict(os.environ))
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        d.API = ""
        for k in ("SKYCTL_BIND", "SKYCTL_PASSWORD"):
            os.environ.pop(k, None)
        d._LEARNED.clear()

    def tearDown(self):
        d.API, d.ENV_FILES = self.saved[0], self.saved[1]
        os.environ.clear()
        os.environ.update(self.saved[2])
        d._LEARNED.clear()

    def env_file(self, text):
        p = os.path.join(self.tmp.name, "default")
        with open(p, "w") as f:
            f.write(text)
        d.ENV_FILES = (p,)

    def test_the_default_is_plain_http_on_the_loopback_port_8080(self):
        d.ENV_FILES = (os.path.join(self.tmp.name, "none"),)
        self.assertEqual(d.api_base(), "http://127.0.0.1:8080")

    def test_the_bind_of_the_settings_file_is_used(self):
        self.env_file("# c\nSKYCTL_BIND=0.0.0.0:8123\n")
        self.assertEqual(d.api_base(), "http://127.0.0.1:8123")
        self.env_file("SKYCTL_BIND=[::]:80\n")
        self.assertEqual(d.api_base(), "http://127.0.0.1:80")
        self.env_file('SKYCTL_BIND="192.168.1.5:9000"\n')
        self.assertEqual(d.api_base(), "http://192.168.1.5:9000")

    def test_the_override_wins_and_may_be_https(self):
        d.API = "https://localhost:8443/"
        self.assertEqual(d.api_base(), "https://localhost:8443")

    def test_it_reads_the_app_without_a_password(self):
        port, seen = self.serve()
        self.env_file(f"SKYCTL_BIND=127.0.0.1:{port}\n")
        self.assertEqual(d.api("/api/status"), {"ok": True})
        self.assertEqual(seen, [None])

    def test_it_signs_in_when_there_is_a_password_and_remembers_it_for_the_sweep(self):
        port, seen = self.serve("s3cret-pw")
        self.env_file(f"SKYCTL_BIND=127.0.0.1:{port}\nSKYCTL_PASSWORD=s3cret-pw\n")
        self.assertEqual(d.api("/api/status"), {"ok": True})
        self.assertTrue(seen[0].startswith("Basic "))
        self.assertIn("s3cret-pw", d._LEARNED)

    def test_a_refusal_is_said_plainly_without_the_password(self):
        port, _ = self.serve("right-one")
        self.env_file(f"SKYCTL_BIND=127.0.0.1:{port}\nSKYCTL_PASSWORD=wrong-one\n")
        r = d.api("/api/status")
        self.assertIn(f"http://127.0.0.1:{port}/api/status", r["api_error"])
        self.assertIn("401", r["api_error"])
        self.assertNotIn("wrong-one", json.dumps(r))

    def test_nothing_listening_is_said_with_the_address(self):
        self.env_file("SKYCTL_BIND=127.0.0.1:1\n")
        self.assertIn("http://127.0.0.1:1/api/status", d.api("/api/status")["api_error"])


# ---- the privacy canary (issue 479): a bundle made on a box with an INVENTED site must not let anyone find that site ----

FAKE_LAT, FAKE_LON = 41.8731, -87.6162  # an invented site (not anybody's)
FAKE_SERIAL = "CANARYSERIAL0042XYZ"
FAKE_MAC = "AA:BB:CC:DD:EE:FF"
FAKE_TOKEN = "canary-token-9f8e7d6c"
FAKE_PASSWORD = "canary-pass-w0rd!"
FAKE_UTC = datetime.datetime(2026, 6, 21, 17, 30, 0, tzinfo=datetime.timezone.utc)


def gmst_hours(when):
    n = when.timestamp() / 86400.0 + 2440587.5 - 2451545.0
    return (18.697374558 + 24.06570982441908 * n) % 24


def sun_at(when, lat, lon):
    """Low-precision Sun (about 0.01 degree) and what the site makes of it: RA h, Dec deg, hour angle h, altitude deg, azimuth deg."""
    n = when.timestamp() / 86400.0 + 2440587.5 - 2451545.0
    L = (280.460 + 0.9856474 * n) % 360
    g = math.radians((357.528 + 0.9856003 * n) % 360)
    lam = math.radians(L + 1.915 * math.sin(g) + 0.020 * math.sin(2 * g))
    eps = math.radians(23.439 - 0.0000004 * n)
    ra = math.degrees(math.atan2(math.cos(eps) * math.sin(lam), math.cos(lam))) % 360 / 15
    dec = math.asin(math.sin(eps) * math.sin(lam))
    ha = ((gmst_hours(when) + lon / 15 - ra + 12) % 24) - 12
    phi, h = math.radians(lat), math.radians(ha * 15)
    alt = math.asin(math.sin(phi) * math.sin(dec) + math.cos(phi) * math.cos(dec) * math.cos(h))
    az = math.degrees(math.atan2(-math.sin(h) * math.cos(dec), math.sin(dec) * math.cos(phi) - math.cos(dec) * math.sin(phi) * math.cos(h))) % 360
    return ra, math.degrees(dec), ha, math.degrees(alt), az


def longitude_from(ra, ha, when):
    """What an attacker does with an hour angle and the time (which the bundle must keep): HA = GMST + lon - RA."""
    return ((ha + ra - gmst_hours(when)) * 15 + 180) % 360 - 180


class Fixture(http.server.BaseHTTPRequestHandler):
    answers = {}

    password = None

    def do_GET(self):  # noqa: N802
        if self.password and self.headers.get("Authorization") != "Basic " + base64.b64encode(b"skyctl:" + self.password.encode()).decode():
            self.send_response(401)
            self.end_headers()
            return
        body = json.dumps(self.answers.get(self.path, {})).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *a):
        pass


class PrivacyCanary(unittest.TestCase):
    def setUp(self):
        self.ra, self.dec, self.ha, self.alt, self.az = sun_at(FAKE_UTC, FAKE_LAT, FAKE_LON)
        self.mins = -self.ha * 60.0 * 0.9972696  # minutes to the meridian (negative: since)
        self.lst = (gmst_hours(FAKE_UTC) + FAKE_LON / 15) % 24
        self.saved = {k: getattr(d, k) for k in ("run", "camera_test", "STATE_DIR", "APP_DIR", "APP_DATA", "API")}
        self.tmp = tempfile.TemporaryDirectory()
        t = self.tmp.name
        data = os.path.join(t, "data")
        os.makedirs(os.path.join(data, "logs", "2026-06-21"))
        # the settings: the site, a Bluetooth token and address, serial numbers, a password
        with open(os.path.join(data, "skyctl.json"), "w") as f:
            json.dump({"site": {"latitude": FAKE_LAT, "longitude": FAKE_LON, "name": "Canary Observatory"}, "zwo_ble_token": FAKE_TOKEN, "zwo_ble_address": FAKE_MAC,
                       "ui_password": FAKE_PASSWORD, "camera_serials": [FAKE_SERIAL], "min_altitude_deg": 15.0}, f)
        # the always-on logs: events with the sky position in them, mount commands with the site and the pointing
        ev = [{"t": FAKE_UTC.isoformat(), "event": "goto", "detail": {"target": "sun", "ra_hours": self.ra, "dec_deg": self.dec, "altitude_deg": self.alt}},
              {"t": FAKE_UTC.isoformat(), "event": "flip_done", "detail": {"mount_hour_angle_h": self.ha, "mount_minutes_to_meridian": self.mins, "side_judged": "west", "ended_in": "tracking"}},
              {"t": FAKE_UTC.isoformat(), "event": "guide_started", "detail": {"hour_angle_h": self.ha, "sync_ha_ref_h": self.ha + 0.0123, "side_judged": "west", "serial": FAKE_SERIAL}}]
        mt = [{"t": FAKE_UTC.isoformat(), "cmd": ":GLS#", "reply": "%+010d%+09d" % (FAKE_LON * 360000, FAKE_LAT * 360000)},
              {"t": FAKE_UTC.isoformat(), "cmd": ":GAC#", "reply": "%+09d%09d" % (self.alt * 360000, self.az * 360000)},
              {"t": FAKE_UTC.isoformat(), "cmd": ":SLO-87.6162#", "reply": "1"},
              {"t": FAKE_UTC.isoformat(), "cmd": ":GU#", "reply": "nNGM"}]
        with open(os.path.join(data, "logs", "2026-06-21", "events.jsonl"), "w") as f:
            f.write("".join(json.dumps(x) + "\n" for x in ev))
        with open(os.path.join(data, "logs", "2026-06-21", "mount.jsonl"), "w") as f:
            f.write("".join(json.dumps(x) + "\n" for x in mt))
        diagdir = os.path.join(t, "diagstate")
        os.makedirs(diagdir)
        with open(os.path.join(diagdir, "watch.jsonl"), "w") as f:
            f.write(json.dumps({"t": "x", "event": "usb_changed", "dmesg": f"usb 1-1: SerialNumber: {FAKE_SERIAL} mac {FAKE_MAC}"}) + "\n")
        Fixture.answers = {
            "/api/status": {"site": {"latitude": FAKE_LAT, "longitude": FAKE_LON},
                            "sun": {"altitude_deg": self.alt, "azimuth_deg": self.az, "ra_hours": self.ra, "dec_deg": self.dec, "hour_angle_h": self.ha, "minutes_to_meridian": self.mins},
                            "pointing": {"ra_hours": self.ra, "dec_deg": self.dec, "altitude_deg": self.alt, "azimuth_deg": self.az, "hour_angle_h": self.ha, "minutes_to_meridian": self.mins},
                            "mount": {"model": "ZWO AM3", "ble_address": FAKE_MAC, "ble_token": FAKE_TOKEN, "side": "west", "serial_port": "/dev/ttyUSB0"},
                            "cameras": [{"name": f"ASI533MC Pro ({FAKE_SERIAL})", "serial_number": FAKE_SERIAL}], "auth": {"api_token": FAKE_TOKEN, "password": FAKE_PASSWORD}},
            "/api/debug/state": {"mount_hour_angle_h": self.ha, "lst_hours": self.lst, "note": f"Sun altitude {self.alt:.2f} degrees, hour angle {self.ha:.3f}"},
        }
        self.srv = http.server.HTTPServer(("127.0.0.1", 0), Fixture)
        threading.Thread(target=self.srv.serve_forever, daemon=True).start()

        def fake_run(cmd, timeout=30):
            c = " ".join(cmd)
            if "journalctl" in c and "-u" in cmd:
                return (f"2026-06-21T17:30:00+0000 skyctl[1]: mount opened at {FAKE_MAC} token={FAKE_TOKEN} password={FAKE_PASSWORD}\n"
                        f"2026-06-21T17:30:01+0000 skyctl[1]: saved site lat={FAKE_LAT} lon={FAKE_LON}\n"
                        f"2026-06-21T17:30:02+0000 skyctl[1]: error: the Sun is below the horizon (altitude {self.alt:.1f} degrees), hour angle {self.ha:.3f}\n")
            if "lsusb" in c and "-v" in c:
                return f"  iSerial                 3 {FAKE_SERIAL}\n  bNumConfigurations      1\n"
            if "lsusb" in c:
                return "Bus 001 Device 004: ID 03c3:533c ZWO ASI533MC Pro\n"
            if "serial/by-id" in c:
                return f"lrwxrwxrwx usb-ZWO_ASI533MC_Pro_{FAKE_SERIAL}-if00 -> ../../ttyACM0\n"
            if "dmesg" in c or "journalctl" in c:
                return f"usb 2-1: SerialNumber: {FAKE_SERIAL}\nmount at {FAKE_MAC}\n"
            return "(fixture)\n"

        d.run = fake_run
        d.camera_test = lambda assume_yes: f"opening camera ASI533MC Pro ({FAKE_SERIAL}) serial: {FAKE_SERIAL}\nbattery token {FAKE_TOKEN}\n"
        d.STATE_DIR, d.APP_DIR, d.APP_DATA = diagdir, os.path.join(t, "no-app"), data
        # the app asks for a password and the collector finds both the address and the password in the service's settings file, as on a real box
        Fixture.password = FAKE_PASSWORD
        d.API = ""
        self.saved["ENV_FILES"] = d.ENV_FILES
        d.ENV_FILES = (os.path.join(t, "default-skyctl"),)
        with open(d.ENV_FILES[0], "w") as f:
            f.write(f"SKYCTL_BIND=0.0.0.0:{self.srv.server_address[1]}\nSKYCTL_PASSWORD={FAKE_PASSWORD}\n")
        d._LEARNED.clear()

    def tearDown(self):
        Fixture.password = None
        self.srv.shutdown()
        self.srv.server_close()
        for k, v in self.saved.items():
            setattr(d, k, v)
        d._LEARNED.clear()
        self.tmp.cleanup()

    def bundle(self):
        """Every file of the archive as text, and the archive's own entry names, as the person who receives it sees them."""
        target = d.collect(assume_yes=True, camera=True, out_dir=os.path.join(self.tmp.name, "out"))
        texts = {}
        with tarfile.open(target) as tar:
            for m in tar.getmembers():
                texts["NAME " + m.name] = m.name
                if m.isfile():
                    texts[m.name] = tar.extractfile(m).read().decode("utf-8", "replace")
        return texts

    def test_no_canary_string_is_anywhere_in_the_bundle(self):
        texts = self.bundle()
        api_file = next(t for n, t in texts.items() if n.endswith("app-api.json"))
        self.assertNotIn("api_error", api_file, "the collector did not get through to the (password protected) fixture app")
        self.assertTrue(any(n.endswith("app-api.json") for n in texts) and any(n.endswith("events.jsonl") for n in texts) and any(n.endswith("settings.json") for n in texts))
        canaries = [FAKE_SERIAL, FAKE_MAC, FAKE_MAC.lower(), FAKE_TOKEN, FAKE_PASSWORD, "Canary Observatory", repr(FAKE_LAT), repr(FAKE_LON), "41.8731", "87.6162",
                    # the numbers that give the site away by derivation, in the forms they were written in
                    "%.4f" % self.ha, "%.3f" % self.ha, "%.4f" % self.alt, "%.1f degrees" % self.alt, "%.4f" % self.az, "%.4f" % self.mins,
                    repr(self.ha), repr(self.alt), repr(self.az), repr(self.mins), repr(self.lst)]
        for name, text in texts.items():
            for c in canaries:
                self.assertNotIn(c, text, f"{c!r} leaks in {name}")

    def test_no_number_that_gives_the_site_away_is_left_under_a_key(self):
        texts = self.bundle()
        left, parsed = [], 0
        for name, text in texts.items():
            if name.startswith("NAME ") or name.endswith("/manifest.json"):  # the manifest's keys are rule ids ("secret.token") with COUNTS under them, not values
                continue
            blobs = [text] if name.endswith(".json") else [ln for ln in text.splitlines() if ln.startswith("{")]
            for b in blobs:
                try:
                    stack = [json.loads(b)]
                except ValueError:
                    continue
                parsed += 1
                while stack:
                    o = stack.pop()
                    if isinstance(o, dict):
                        for k, v in o.items():
                            if isinstance(v, (int, float)) and not isinstance(v, bool) and d.sensitive_key(k):
                                left.append((name, k, v))
                            stack.append(v)
                    elif isinstance(o, list):
                        stack.extend(o)
        self.assertGreater(parsed, 5)
        self.assertEqual(left, [])

    def test_the_test_would_catch_a_leak(self):
        """The attack itself: from the raw hour angle and the time the longitude comes back, so a surviving hour angle is a leak."""
        self.assertAlmostEqual(longitude_from(self.ra, self.ha, FAKE_UTC), FAKE_LON, delta=0.3)
        self.assertTrue(d.sensitive_key("mount_hour_angle_h") and d.sensitive_key("minutes_to_meridian") and d.sensitive_key("altitude_deg"))
        self.assertIn("<removed>", d.redact_text("the Sun is below the horizon (altitude -3 degrees), hour angle 2.375"))

    def test_what_the_owner_needs_for_flip_and_tracking_analysis_is_kept(self):
        texts = self.bundle()
        events = next(t for n, t in texts.items() if not n.startswith("NAME ") and n.endswith("events.jsonl"))
        self.assertIn('"side_judged":"west"', events)
        self.assertIn('"ended_in":"tracking"', events)
        self.assertIn(FAKE_UTC.isoformat(), events)  # the UTC stamps stay: they are what orders everything
        api = json.loads(next(t for n, t in texts.items() if not n.startswith("NAME ") and n.endswith("app-api.json")))["/api/status"]
        self.assertEqual(api["sun"]["ra_hours"], self.ra)  # the Sun's RA and Dec are the sky, the same everywhere
        self.assertEqual(api["mount"]["side"], "west")
        self.assertEqual(api["mount"]["serial_port"], "/dev/ttyUSB0")
        self.assertIn("min_altitude_deg", json.loads(next(t for n, t in texts.items() if not n.startswith("NAME ") and n.endswith("settings.json"))))  # a chosen limit is a setting, not the site
        self.assertIn("nNGM", next(t for n, t in texts.items() if not n.startswith("NAME ") and n.endswith("mount.jsonl")))

    # ---- bundle version 1 (D-2): the manifest, the sections, the summary, the size cap

    def extract(self, **kw):
        """Make a bundle with collect(); returns (path, {name inside the bundle folder: bytes})."""
        target = d.collect(assume_yes=True, camera=kw.pop("camera", True), out_dir=os.path.join(self.tmp.name, "out"), **kw)
        files = {}
        with tarfile.open(target) as tar:
            for m in tar.getmembers():
                if m.isfile():
                    files[m.name.split("/", 1)[1]] = tar.extractfile(m).read()
        return target, files

    def test_the_manifest_lists_every_file_and_every_listed_file_is_there_with_its_hash(self):
        _t, files = self.extract()
        m = json.loads(files["manifest.json"])
        listed = {f["path"]: f for s in m["sections"] for f in s["files"]}
        self.assertEqual(set(listed), set(files) - {"manifest.json"})
        for path, f in listed.items():
            self.assertEqual(f["size"], len(files[path]), path)
            self.assertEqual(f["sha256"], hashlib.sha256(files[path]).hexdigest(), path)
        self.assertEqual([s["id"] for s in m["sections"]], list(d.SECTION_IDS))

    def test_the_manifest_matches_the_schema_file(self):
        _t, files = self.extract()
        schema = json.load(open(os.path.join(HERE, "..", "docs", "reference", "diag-manifest.schema.json")))
        self.assertEqual(validate(json.loads(files["manifest.json"]), schema, schema), [])
        # the validator itself must be able to fail, or the test proves nothing
        bad = json.loads(files["manifest.json"])
        bad["sections"][0]["files"][0]["sha256"] = "nope"
        del bad["max_bytes"]
        self.assertGreaterEqual(len(validate(bad, schema, schema)), 2)

    def test_the_manifest_counts_what_was_removed_by_rule_and_the_sections_say_where(self):
        _t, files = self.extract()
        m = json.loads(files["manifest.json"])
        for rule in ("serial.usb", "site.coordinates", "net.mac", "secret.token", "site.derived"):
            self.assertGreater(m["redaction"].get(rule, 0), 0, f"{rule} never fired on a bundle full of canaries: {m['redaction']}")
        by_section = {s["id"]: s["redaction"] for s in m["sections"]}
        self.assertTrue(by_section["usb"] and by_section["settings"] and by_section["events"])
        self.assertEqual(sum(sum(r.values()) for r in by_section.values()), sum(m["redaction"].values()))

    def test_a_section_left_out_is_not_in_the_archive_and_says_why(self):
        _t, files = self.extract(sections=["usb", "journal"])
        m = json.loads(files["manifest.json"])
        sec = {s["id"]: s for s in m["sections"]}
        self.assertTrue(sec["usb"]["included"] and sec["journal"]["included"] and sec["summary"]["included"])
        for gone in ("system", "settings", "api", "events", "mount-trace", "camera-test", "crashes"):
            self.assertFalse(sec[gone]["included"], gone)
            self.assertTrue(sec[gone]["reason"], gone)
            self.assertEqual(sec[gone]["files"], [], gone)
        self.assertFalse(any(n.startswith(("settings/", "api/", "events/", "camera-test/")) for n in files))
        self.assertIn("summary.txt", files)
        self.assertEqual(m["options"]["sections"], ["journal", "usb"])
        with self.assertRaises(ValueError):
            d.collect(assume_yes=True, out_dir=os.path.join(self.tmp.name, "out"), sections=["usb", "nonsense"])

    def test_without_the_camera_test_that_section_says_so(self):
        _t, files = self.extract(camera=False)
        sec = {s["id"]: s for s in json.loads(files["manifest.json"])["sections"]}
        self.assertFalse(sec["camera-test"]["included"])
        self.assertIn("switched off", sec["camera-test"]["reason"])

    def test_the_summary_has_the_hardware_by_model_and_the_notice_keys_and_no_canary(self):
        Fixture.answers["/api/status"]["version"] = "9.9.9 (local abc1234)"
        Fixture.answers["/api/status"]["notices"] = [{"level": "warning", "key": "notice.usb.trouble", "text": f"bus trouble at {FAKE_MAC}"}]
        _t, files = self.extract(note=f"the mount does not move, token {FAKE_TOKEN}, serial {FAKE_SERIAL}")
        text = files["summary.txt"].decode()
        self.assertIn("9.9.9 (local abc1234)", text)
        self.assertIn("03c3:533c ZWO ASI533MC Pro", text)
        self.assertIn("warning notice.usb.trouble", text)
        self.assertIn("the mount does not move", text)
        for c in (FAKE_MAC, FAKE_TOKEN, FAKE_SERIAL, FAKE_PASSWORD, repr(FAKE_LAT)):
            self.assertNotIn(c, text)
        self.assertTrue(json.loads(files["manifest.json"])["options"]["note"])

    def test_the_size_cap_cuts_the_oldest_logs_first_and_says_so(self):
        logs = os.path.join(d.APP_DATA, "logs")
        for day in ("2026-06-19", "2026-06-20"):  # with the fixture's 2026-06-21 these are the three days the bundle reads
            os.makedirs(os.path.join(logs, day))
            with open(os.path.join(logs, day, "events.jsonl"), "w") as f:
                f.write("".join(json.dumps({"t": "x", "event": "noise", "detail": os.urandom(48).hex()}) + "\n" for _ in range(1500)))  # does not compress
        _t, files = self.extract(max_mb=0.1)
        m = json.loads(files["manifest.json"])
        self.assertTrue(m["truncated"], "nothing was cut at 100 KB")
        cut_days = [t["what"] for t in m["truncated"] if t["section"] == "events"]
        self.assertEqual(cut_days, sorted(cut_days), "the oldest day goes first")
        self.assertEqual(cut_days[0], "the day 2026-06-19")
        self.assertFalse(any(n.startswith("events/2026-06-19/") for n in files))
        for kept in ("summary.txt", "camera-test/camera-test.txt"):
            self.assertIn(kept, files)
        self.assertFalse(m["over_cap"])
        # the same bundle under the default cap loses nothing
        _t2, files2 = self.extract()
        self.assertEqual(json.loads(files2["manifest.json"])["truncated"], [])
        self.assertIn("events/2026-06-19/events.jsonl", files2)

    def test_a_cap_nothing_can_meet_is_said(self):
        _t, files = self.extract(max_mb=0.0001)
        m = json.loads(files["manifest.json"])
        self.assertTrue(m["over_cap"])
        self.assertIn("summary.txt", files)

    def test_show_prints_the_manifest_and_an_old_bundle_without_one_is_said_plainly(self):
        target, _files = self.extract()
        text = d.show_text(d.load_manifest(target))
        self.assertIn("skyctl.diag/1", text)
        for sid in d.SECTION_IDS:
            self.assertIn(sid, text)
        old = os.path.join(self.tmp.name, "skyctl-diag-old.tgz")
        src = os.path.join(self.tmp.name, "oldsrc")
        os.makedirs(os.path.join(src, "skyctl-diag-old"))
        with open(os.path.join(src, "skyctl-diag-old", "system.txt"), "w") as f:
            f.write("x")
        with tarfile.open(old, "w:gz") as tar:
            tar.add(os.path.join(src, "skyctl-diag-old"), arcname="skyctl-diag-old")
        with self.assertRaises(ValueError) as e:
            d.load_manifest(old)
        self.assertIn("before version 1", str(e.exception))

    def test_the_summary_command_makes_no_bundle_and_leaks_nothing(self):
        text = d.make_summary()
        self.assertIn("SkyCtl diagnostic summary", text)
        for c in (FAKE_MAC, FAKE_TOKEN, FAKE_SERIAL, FAKE_PASSWORD, repr(FAKE_LAT), repr(FAKE_LON)):
            self.assertNotIn(c, text)
        self.assertFalse(os.path.isdir(os.path.join(self.tmp.name, "out")))


def validate(v, schema, root, path="$"):
    """The part of JSON Schema the manifest schema uses (the script and its tests are standard library only): type, const, enum, required, properties,
    additionalProperties, items, pattern, minimum, exclusiveMinimum and a local $ref. Returns a list of problems."""
    import re as _re
    if "$ref" in schema:
        node = root
        for part in schema["$ref"].lstrip("#/").split("/"):
            node = node[part]
        return validate(v, node, root, path)
    bad = []
    types = {"object": dict, "array": list, "string": str, "integer": int, "number": (int, float), "boolean": bool, "null": type(None)}
    if "type" in schema:
        allowed = schema["type"] if isinstance(schema["type"], list) else [schema["type"]]
        ok = any(isinstance(v, types[t]) and not (t in ("integer", "number") and isinstance(v, bool)) for t in allowed)
        if not ok:
            return [f"{path}: {v!r} is not {allowed}"]
    if "const" in schema and v != schema["const"]:
        bad.append(f"{path}: {v!r} is not {schema['const']!r}")
    if "enum" in schema and v not in schema["enum"]:
        bad.append(f"{path}: {v!r} not in {schema['enum']}")
    if "pattern" in schema and isinstance(v, str) and not _re.search(schema["pattern"], v):
        bad.append(f"{path}: {v!r} does not match {schema['pattern']}")
    if "minimum" in schema and isinstance(v, (int, float)) and v < schema["minimum"]:
        bad.append(f"{path}: {v} below {schema['minimum']}")
    if "exclusiveMinimum" in schema and isinstance(v, (int, float)) and v <= schema["exclusiveMinimum"]:
        bad.append(f"{path}: {v} not above {schema['exclusiveMinimum']}")
    if isinstance(v, dict):
        for k in schema.get("required", []):
            if k not in v:
                bad.append(f"{path}: missing {k}")
        props = schema.get("properties", {})
        extra = schema.get("additionalProperties", True)
        for k, x in v.items():
            if k in props:
                bad += validate(x, props[k], root, f"{path}.{k}")
            elif extra is False:
                bad.append(f"{path}: unexpected {k}")
            elif isinstance(extra, dict):
                bad += validate(x, extra, root, f"{path}.{k}")
    if isinstance(v, list) and "items" in schema:
        for i, x in enumerate(v):
            bad += validate(x, schema["items"], root, f"{path}[{i}]")
    return bad


class UsbInterfaces(unittest.TestCase):
    def tree(self, root, driver, hidraw):
        sysfs, dev = os.path.join(root, "sys"), os.path.join(root, "dev")
        os.makedirs(os.path.join(sysfs, "1-2.3"))
        os.makedirs(dev)
        for f, v in (("idVendor", "03c3"), ("idProduct", "1f10"), ("product", "ZWO EFF")):
            with open(os.path.join(sysfs, "1-2.3", f), "w") as fh:
                fh.write(v + "\n")
        iface = os.path.join(sysfs, "1-2.3:1.0")
        os.makedirs(iface)
        with open(os.path.join(iface, "bInterfaceClass"), "w") as fh:
            fh.write("03\n")
        if driver:
            os.makedirs(os.path.join(root, "drivers", driver))
            os.symlink(os.path.join(root, "drivers", driver), os.path.join(iface, "driver"))
        if hidraw:
            os.makedirs(os.path.join(iface, "0003:03C3:1F10.0001", "hidraw", hidraw))
            with open(os.path.join(dev, hidraw), "w"):
                pass
            os.chmod(os.path.join(dev, hidraw), 0o664)
        # another maker's HID device (a keyboard): not listed
        os.makedirs(os.path.join(sysfs, "3-1:1.0"))
        os.makedirs(os.path.join(sysfs, "3-1"))
        with open(os.path.join(sysfs, "3-1", "idVendor"), "w") as fh:
            fh.write("046d\n")
        return sysfs, dev

    def test_an_eaf_held_by_usbhid_shows_its_driver_and_node_with_the_permissions(self):
        with tempfile.TemporaryDirectory() as t:
            sysfs, dev = self.tree(t, "usbhid", "hidraw0")
            text = d.usb_interfaces_text(sysfs, dev)
            self.assertIn("1-2.3:1.0  03c3:1f10 (ZWO ZWO EFF)  class 03  driver usbhid", text)
            self.assertIn(os.path.join(dev, "hidraw0") + " mode 0o664", text)
            self.assertNotIn("046d", text)

    def test_an_eaf_held_by_nothing_says_so(self):
        with tempfile.TemporaryDirectory() as t:
            sysfs, dev = self.tree(t, None, None)
            text = d.usb_interfaces_text(sysfs, dev)
            self.assertIn("driver none  hidraw: none", text)

    def test_no_sysfs_is_said_and_never_raises(self):
        self.assertIn("cannot read", d.usb_interfaces_text("/nonexistent/sys", "/nonexistent/dev"))


class X86(unittest.TestCase):
    def test_the_system_file_has_what_a_small_x86_computer_needs_and_never_reads_serials(self):
        text = d.system_text()
        for want in ("maker, model, BIOS", "processor", "USB controllers", "USB power management: autosuspend", "temperatures and mains or battery"):
            self.assertIn(want, text)
        # the machine's serial numbers and ids are not read, only the maker, model and BIOS strings
        for forbidden in ("product_serial", "board_serial", "chassis_serial", "product_uuid", "machine-id"):
            self.assertNotIn(forbidden, text)
        # what it does not copy: the rest of the kernel command line (root device ids), only the USB, PCIe and power options
        self.assertIn("kernel options about USB or the PCIe bus", text)

    def test_the_new_items_say_so_when_a_tool_is_missing_and_never_raise(self):
        old = os.environ.get("PATH", "")
        os.environ["PATH"] = "/nonexistent"
        try:
            text = d.system_text()
        finally:
            os.environ["PATH"] = old
        self.assertIn("USB controllers", text)
        self.assertNotIn("Traceback", text)


if __name__ == "__main__":
    unittest.main()
