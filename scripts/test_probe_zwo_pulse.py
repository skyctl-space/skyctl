#!/usr/bin/env python3
"""Tests for scripts/probe-zwo-pulse.py: the parsers, the fake mount, the confirmation rule, the abort, the redaction and the output files. No hardware."""
import importlib.machinery
import importlib.util
import os
import re
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
loader = importlib.machinery.SourceFileLoader("probezwo", os.path.join(HERE, "probe-zwo-pulse.py"))
spec = importlib.util.spec_from_loader("probezwo", loader)
pz = importlib.util.module_from_spec(spec)
loader.exec_module(pz)


class NoKeys:
    def pressed(self):
        return False


class KeyAfter:
    """The abort key is 'pressed' after n looks."""
    def __init__(self, n):
        self.n = n

    def pressed(self):
        self.n -= 1
        return self.n < 0


def run(fake, lengths, repeats=4, axes=("dec", "ra"), keys=None, confirm=None):
    p = pz.Probe(fake, keys or NoKeys(), confirm or (lambda prompt: True), mult=0.5, repeats=repeats, lengths=lengths, axes=axes, out=lambda *_: None)
    return p, p.run()


class Parsers(unittest.TestCase):
    def test_guide_flag_is_the_fourth_digit_after_gm(self):
        self.assertFalse(pz.guide_flag("NGM010000211"))
        self.assertTrue(pz.guide_flag("NGM010100211"))
        self.assertIsNone(pz.guide_flag("garbage"))
        self.assertFalse(pz.guide_flag("nNGM010000211#"))

    def test_tracking_is_lower_case_n(self):
        self.assertTrue(pz.tracking_on("NGM010000211"))
        self.assertFalse(pz.tracking_on("nNGM010000211"))

    def test_gast_is_read_and_the_clock_part_is_dropped(self):
        r = pz.parse_gast("11/21/26&15:20:38&+06:00#01:47:36&-09*30:00#nNHGM040400880#")
        self.assertAlmostEqual(r[0], 1 + 47 / 60 + 36 / 3600)
        self.assertAlmostEqual(r[1], -9.5)
        self.assertEqual(r[2], "nNHGM040400880")
        self.assertIsNone(pz.parse_gast("nonsense#"))

    def test_displacement_wraps_ra_and_scales_by_cos_dec(self):
        self.assertAlmostEqual(pz.displacement_arcsec((1, 10.0), (1, 10.001), "dec"), 3.6, places=3)
        self.assertAlmostEqual(pz.displacement_arcsec((23.9999, 0), (0.0001, 0), "ra"), 0.0002 * 15 * 3600, places=3)
        self.assertAlmostEqual(pz.displacement_arcsec((1, 60), (1.001, 60), "ra"), 0.001 * 15 * 3600 * 0.5, places=3)


class Redaction(unittest.TestCase):
    def test_nothing_that_places_the_mount_survives(self):
        t = "port /dev/ttyACM0 COM3 tcp://192.168.1.20:4030 ble://AM3_Garden AA:BB:CC:DD:EE:FF +09*55:28 12/08/26&10:08:33&+06:00 host 10.0.0.5"
        r = pz.redact(t)
        for bad in ("ttyACM0", "COM3", "192.168", "Garden", "AA:BB", "55:28", "10:08:33", "10.0.0.5"):
            self.assertNotIn(bad, r)


class FakeMountTests(unittest.TestCase):
    def test_the_fake_refuses_anything_outside_the_vocabulary(self):
        f = pz.FakeMount()
        for bad in (":Q#", ":MS#", ":Ms#", ":Td#", ":Mge12345#", ":SC#"):
            with self.assertRaises(AssertionError):
                f.ask(bad)

    def test_a_pulse_moves_dec_by_rate_times_length_and_the_flag_follows(self):
        f = pz.FakeMount()
        f.ask(":Rg0.5#")
        d0 = f.dec
        f.ask(":Mgn1000#")
        self.assertTrue(pz.guide_flag(f.ask(":GU#", 1)))
        f.sleep(1.2)
        self.assertFalse(pz.guide_flag(f.ask(":GU#", 1)))
        self.assertAlmostEqual((f.dec - d0) * 3600, 0.5 * pz.SIDEREAL_ARCSEC_PER_S, places=3)

    def test_a_stop_ends_a_pulse_early(self):
        f = pz.FakeMount()
        f.ask(":Mgn2500#")
        f.sleep(0.5)
        f.ask(":Mgn0000#")
        f.sleep(5)
        self.assertLess((f.dec - 20.0003) * 3600, 0.5 * pz.SIDEREAL_ARCSEC_PER_S)


class RunTests(unittest.TestCase):
    def test_an_honest_mount_gives_ratios_near_one_and_a_pass_hint(self):
        f = pz.FakeMount()
        p, rows = run(f, [100, 400, 1000])
        disp = [r for r in rows if r["phase"] == "displacement" and r["axis"] == "dec"]
        self.assertEqual(len(disp), 6)
        for r in disp:
            self.assertAlmostEqual(float(r["ratio"]), 1.0, delta=0.25, msg=str(r))
        timing = [r for r in rows if r["phase"] == "timing"]
        self.assertTrue(all(r["flag_seen"] == 1 for r in timing))
        self.assertIn("every Dec ratio from 50 ms up is inside", pz.summarise(rows))

    def test_a_mount_that_rounds_short_pulses_up_fails_the_hint(self):
        f = pz.FakeMount(rounds_up_to=400)
        p, rows = run(f, [50, 100], axes=("dec",))
        self.assertIn("NOT all Dec ratios", pz.summarise(rows))

    def test_a_mount_that_ignores_short_pulses_is_reported_not_crashed(self):
        f = pz.FakeMount(ignores_below=100)
        p, rows = run(f, [20, 400], axes=("dec",))
        short = [r for r in rows if r["phase"] == "displacement" and r["length_ms"] == 20][0]
        self.assertAlmostEqual(float(short["ratio"]), 0.0, delta=0.1)

    def test_only_allowed_commands_are_sent_and_never_q(self):
        f = pz.FakeMount()
        p, _ = run(f, [10, 2500])
        self.assertTrue(p.sent)
        for c in p.sent + f.log:
            self.assertRegex(c, pz.ALLOWED)
            self.assertNotEqual(c, ":Q#")

    def test_nothing_is_sent_without_a_confirmation(self):
        f = pz.FakeMount()
        p, rows = run(f, [10], confirm=lambda prompt: False)
        self.assertEqual(f.log, [])           # not even a read
        self.assertEqual(rows[-1]["phase"], "abort")

    def test_each_step_asks_and_shows_the_exact_commands(self):
        f = pz.FakeMount()
        asked = []
        run(f, [10], repeats=2, axes=("dec",), confirm=lambda prompt: asked.append(prompt) or True)
        self.assertTrue(any(":Mgn0010#" in a for a in asked))
        self.assertTrue(any(":Rg0.5#" in a for a in asked))
        # one confirmation before every group that sends: read, rate, timing, two displacement series
        self.assertGreaterEqual(len(asked), 5)

    def test_the_abort_key_sends_the_four_stops_and_ends(self):
        f = pz.FakeMount()
        p, rows = run(f, [10, 20], keys=KeyAfter(8))
        self.assertEqual(rows[-1]["phase"], "abort")
        self.assertEqual(f.log[-4:], pz.STOPS)

    def test_a_mount_that_is_not_tracking_is_never_pulsed(self):
        f = pz.FakeMount(tracking=False)
        p, rows = run(f, [10])
        self.assertFalse([c for c in f.log if re.match(r":Mg[ewns][1-9]", c)])

    def test_a_flag_left_on_gets_the_stop_series(self):
        f = pz.FakeMount(stuck=True)
        p, rows = run(f, [400], axes=("dec",), repeats=2)
        self.assertTrue(any("stop series" in r["note"] for r in rows))


class Outputs(unittest.TestCase):
    def test_files_are_written_and_hold_no_place(self):
        f = pz.FakeMount()
        p, rows = run(f, [50, 400], axes=("dec",))
        with tempfile.TemporaryDirectory() as d:
            c, t = pz.write_outputs(rows, d, "x", "(transport fake)")
            body = open(c).read() + open(t).read()
            self.assertTrue(body.startswith("phase,") or "phase," in body)
            self.assertNotRegex(body, r"/dev/|\d{2}\*\d{2}:\d{2}|[0-9A-F]{2}(:[0-9A-F]{2}){5}")

    def test_main_dry_run_end_to_end_and_no_yes_flag_for_a_real_mount(self):
        with tempfile.TemporaryDirectory() as d:
            self.assertEqual(pz.main(["--dry-run", "--auto-confirm-fake", "--repeats", "2", "--lengths", "50,100", "--axes", "dec", "--out", d]), 0)
            self.assertEqual(len([n for n in os.listdir(d) if n.endswith(".csv")]), 1)
        with self.assertRaises(SystemExit):
            pz.main(["/dev/null", "--auto-confirm-fake"])


if __name__ == "__main__":
    unittest.main()
