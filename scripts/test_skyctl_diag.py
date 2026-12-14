#!/usr/bin/env python3
"""Tests for scripts/skyctl-diag: what it removes, that every step survives a machine without the tools, and that the bundle is made."""
import importlib.machinery
import importlib.util
import json
import os
import sys
import tarfile
import tempfile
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
            for want in ("system.txt", "usb.txt", "dmesg.txt", "app-journal.txt", "settings.json", "camera-test.txt", "README.txt"):
                self.assertTrue(any(n.endswith("/" + want) for n in names), want)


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
