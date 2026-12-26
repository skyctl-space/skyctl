#!/usr/bin/env python3
"""The version mapping of scripts/version.py and what hangs on it: dpkg's order, the apt redirect, the updaters' json files.
The order the updaters use (SemVer) is tested where the updater's crate is: desktop/shell/logic. dpkg's order needs dpkg (CI has it)."""
import importlib.util
import json
import os
import shutil
import subprocess
import sys
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))


def load(name, file):
    spec = importlib.util.spec_from_file_location(name, os.path.join(HERE, file))
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


version = load("version", "version.py")
redirects = load("redirects", "apt-pool-redirects.py")


class Mapping(unittest.TestCase):
    def test_a_beta(self):
        self.assertEqual(version.upstream("1.0.0-beta1"), "1.0.0~beta1")
        self.assertEqual(version.deb("1.0.0-beta1"), "1.0.0~beta1-1")
        self.assertEqual(version.asset("1.0.0-beta1", "arm64"), "skyctl_1.0.0-beta1-1_arm64.deb")
        self.assertEqual(version.numeric("1.0.0-beta1"), "1.0.0")

    def test_a_final_release(self):
        self.assertEqual(version.deb("1.0.0"), "1.0.0-1")
        self.assertEqual(version.asset("0.37.0", "amd64"), "skyctl_0.37.0-1_amd64.deb")
        self.assertEqual(version.numeric("1.0.0"), "1.0.0")

    def test_shapes(self):
        for good in ("0.37.0", "1.0.0-alpha1", "1.0.0-beta9", "10.2.33-rc1"):
            self.assertEqual(version.check(good), good)
        for bad in ("v1.0.0", "1.0", "1.0.0-beta", "1.0.0-beta.1", "1.0.0-beta10", "1.0.0-beta0", "1.0.0~beta1", "1.0.0-1", "1.0.0+1", "01.0.0"):
            with self.assertRaises(SystemExit, msg=bad):
                version.check(bad)

    def test_the_cargo_version_is_a_release_version(self):
        version.check(version.cargo_version())

    def test_apt_redirect_takes_the_tag_from_the_file_name(self):
        base = "https://github.com/skyctl-space/skyctl/releases/download/"
        for v in ("1.0.0-beta1", "1.0.0-rc2", "1.0.0"):
            for arch in ("arm64", "amd64"):
                name = version.asset(v, arch)
                self.assertNotIn("~", name)
                self.assertEqual(redirects.map_filename(f"pool/main/{arch}/{name}"), f"{base}v{v}/{name}")


@unittest.skipUnless(shutil.which("dpkg") or os.environ.get("CI"), "no dpkg here")
class DpkgOrder(unittest.TestCase):
    def test_each_is_an_upgrade_of_the_one_before(self):
        order = ["0.37.0-1", "0.37.0+dev202612250000.abc", "1.0.0~beta1-1", version.upstream("1.0.0-beta1") + "+dev202612260000.abc",
                 version.deb("1.0.0-beta2"), version.deb("1.0.0-rc1"), version.deb("1.0.0"), version.deb("1.0.1-beta1")]
        for low, high in zip(order, order[1:]):
            subprocess.run(["dpkg", "--compare-versions", low, "lt", high], check=True)


class UpdaterJson(unittest.TestCase):
    def test_both_name_the_beta_and_its_assets(self):
        v = "1.0.0-beta1"
        for script, platform, asset in (("windows-latest-json.py", "windows-x86_64", f"SkyCtl-Windows_{v}_x64-setup.exe"),
                                        ("macos-latest-json.py", "darwin-aarch64", f"SkyCtl-macOS_{v}_arm64.app.tar.gz")):
            with tempfile.TemporaryDirectory() as d:
                sig, out = os.path.join(d, "a.sig"), os.path.join(d, "latest.json")
                with open(sig, "w") as f:
                    f.write("sig\n")
                url = f"https://github.com/skyctl-space/skyctl/releases/download/v{v}/{asset}"
                subprocess.run([sys.executable, "-I", os.path.join(HERE, script), v, sig, url, out], check=True)
                with open(out) as f:
                    j = json.load(f)
                self.assertEqual(j["version"], v)
                self.assertEqual(j["platforms"][platform]["url"], url)


if __name__ == "__main__":
    unittest.main()
