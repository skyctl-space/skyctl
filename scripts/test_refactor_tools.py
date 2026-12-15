#!/usr/bin/env python3
"""Tests for scripts/check-move.sh, scripts/refactor/move.py and scripts/refactor/where.py, on a tiny fake engine in a temporary git repository."""
import os
import shutil
import subprocess
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
CHECK = os.path.join(HERE, "check-move.sh")
MOVE = os.path.join(HERE, "refactor", "move.py")
ITEMS = os.path.join(HERE, "refactor", "move_items.py")
WHERE = os.path.join(HERE, "refactor", "where.py")

ENGINE = '''//! The engine (fake).
use std::time::Duration;

mod wheel;

const LIMIT: u32 = 3; // a constant

pub struct Engine {
    n: u32,
}

impl Engine {
    /// Says the noun.
    /// Two lines of doc.
    #[allow(dead_code)]
    fn noun(&self) -> &'static str {
        // a comment in the body
        let s = "a } brace in a string";
        let c = '}';
        let _ = (s, c);
        "Sun"
    }

    pub fn step_guide(&mut self) -> u32 {
        self.n += LIMIT;
        self.noun().len() as u32 + self.n
    }

    fn pause(&self) {
        std::thread::sleep(Duration::from_millis(1));
    }
}

impl Engine {
    fn second_block(&self) -> u32 {
        7
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn noun() {}
}
'''

WHEEL = '''//! The wheel (fake).
use super::*;

impl Engine {
    pub(super) fn turn(&mut self) {
        self.n += 1;
    }
}
'''


def run(cmd, cwd, check=True):
    p = subprocess.run(cmd, cwd=cwd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, universal_newlines=True)
    if check and p.returncode != 0:
        raise AssertionError("%s failed (%d):\n%s" % (cmd, p.returncode, p.stdout))
    return p


class Fake(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.mkdtemp(prefix="movetools")
        self.addCleanup(shutil.rmtree, self.dir, True)
        os.makedirs(os.path.join(self.dir, "crates/server/src/engine"))
        self.write("crates/server/src/engine.rs", ENGINE)
        self.write("crates/server/src/engine/wheel.rs", WHEEL)
        for c in (["git", "init", "-q", "-b", "main"], ["git", "config", "user.email", "t@example.org"], ["git", "config", "user.name", "t"],
                  ["git", "add", "-A"], ["git", "commit", "-q", "-m", "base"]):
            run(c, self.dir)

    def write(self, rel, text):
        p = os.path.join(self.dir, rel)
        os.makedirs(os.path.dirname(p), exist_ok=True)
        with open(p, "w") as f:
            f.write(text)

    def read(self, rel):
        with open(os.path.join(self.dir, rel)) as f:
            return f.read()

    def commit(self):
        run(["git", "add", "-A"], self.dir)
        run(["git", "commit", "-q", "-m", "change"], self.dir)

    def check(self, *extra):
        return run([CHECK, "HEAD~1"] + list(extra), self.dir, check=False)


class CheckMove(Fake):
    def test_no_change_passes(self):
        self.commit() if False else None
        p = run([CHECK, "HEAD"], self.dir, check=False)
        self.assertEqual(p.returncode, 0, p.stdout)

    def test_a_hand_made_move_passes(self):
        # noun() goes to wheel.rs as pub(super), with a new use line and an `impl Engine {` wrapper already there
        e = self.read("crates/server/src/engine.rs")
        start = e.index("    /// Says the noun.")
        end = e.index("    pub fn step_guide")
        moved = e[start:end].rstrip("\n") + "\n"
        self.write("crates/server/src/engine.rs", e[:start] + e[end:])
        w = self.read("crates/server/src/engine/wheel.rs")
        moved = moved.replace("    fn noun", "    pub(super) fn noun")
        self.write("crates/server/src/engine/wheel.rs", w.replace("use super::*;", "use super::*;\nuse std::time::Instant;").rstrip("\n")[:-1] + "\n" + moved + "}\n")
        self.commit()
        p = self.check()
        self.assertEqual(p.returncode, 0, p.stdout)
        self.assertIn("OK", p.stdout)

    def test_a_move_into_a_new_file_with_a_new_wrapper_passes(self):
        e = self.read("crates/server/src/engine.rs")
        start = e.index("    fn pause")
        end = e.index("}\n\nimpl Engine {\n    fn second_block")
        moved = e[start:end]
        self.write("crates/server/src/engine.rs", e[:start].rstrip("\n") + "\n" + e[end:])
        self.write("crates/server/src/engine/pause.rs", "use super::*;\n\nimpl Engine {\n" + moved.replace("fn pause", "pub(super) fn pause") + "}\n")
        self.commit()
        p = self.check()
        self.assertEqual(p.returncode, 0, p.stdout)

    def test_a_hand_made_edit_fails_and_names_the_line(self):
        e = self.read("crates/server/src/engine.rs")
        self.write("crates/server/src/engine.rs", e.replace("const LIMIT: u32 = 3;", "const LIMIT: u32 = 4;"))
        self.commit()
        p = self.check()
        self.assertEqual(p.returncode, 1, p.stdout)
        self.assertIn("const LIMIT: u32 = 4; // a constant", p.stdout)
        self.assertIn("const LIMIT: u32 = 3; // a constant", p.stdout)
        self.assertIn("crates/server/src/engine.rs:", p.stdout)

    def test_an_edited_comment_is_an_edit(self):
        e = self.read("crates/server/src/engine.rs")
        self.write("crates/server/src/engine.rs", e.replace("// a comment in the body", "// another comment"))
        self.commit()
        self.assertEqual(self.check().returncode, 1)

    def test_a_new_sleep_in_a_moved_file_fails(self):
        e = self.read("crates/server/src/engine.rs")
        # a duplicate of the sleep line: the multiset gains one, and the sleep rule names it
        self.write("crates/server/src/engine/wheel.rs", self.read("crates/server/src/engine/wheel.rs").replace(
            "self.n += 1;", "self.n += 1;\n        std::thread::sleep(Duration::from_millis(1));"))
        self.commit()
        p = self.check()
        self.assertEqual(p.returncode, 1, p.stdout)
        self.assertIn("thread::sleep", p.stdout)
        del e

    def test_a_swallowed_brace_fails(self):
        e = self.read("crates/server/src/engine.rs")
        self.write("crates/server/src/engine.rs", e.replace("        7\n    }\n", "        7\n"))
        self.commit()
        self.assertEqual(self.check().returncode, 1)

    def test_a_deleted_function_fails(self):
        e = self.read("crates/server/src/engine.rs")
        start = e.index("    fn pause")
        end = e.index("}\n\nimpl Engine {\n    fn second_block")
        self.write("crates/server/src/engine.rs", e[:start].rstrip("\n") + "\n" + e[end:])
        self.commit()
        p = self.check()
        self.assertEqual(p.returncode, 1)
        self.assertIn("removed", p.stdout)

    def test_a_bad_base_is_a_usage_error(self):
        p = run([CHECK, "no-such-ref"], self.dir, check=False)
        self.assertEqual(p.returncode, 2, p.stdout)

    def test_body_mode_allows_an_arm_becoming_a_function(self):
        base = ENGINE.replace("    pub fn step_guide(&mut self) -> u32 {\n        self.n += LIMIT;\n        self.noun().len() as u32 + self.n\n    }\n",
                              "    fn handle(&mut self, c: Command) -> u32 {\n        match c {\n            Command::Go { x } => {\n                self.n += x;\n"
                              "                self.n\n            }\n        }\n    }\n")
        self.write("crates/server/src/engine.rs", base)
        run(["git", "commit", "-qam", "arm"], self.dir)
        after = base.replace("            Command::Go { x } => {\n                self.n += x;\n                self.n\n            }\n",
                             "            Command::Go { x } => self.cmd_go(x),\n").replace(
            "    fn pause", "    fn cmd_go(&mut self, x: u32) -> u32 {\n                self.n += x;\n                self.n\n    }\n\n    fn pause")
        self.write("crates/server/src/engine.rs", after)
        self.commit()
        self.assertEqual(self.check().returncode, 1)  # not a pure move without --body
        p = self.check("--body")
        self.assertEqual(p.returncode, 0, p.stdout)
        # and an edited body line still fails in body mode
        self.write("crates/server/src/engine.rs", after.replace("self.n += x;\n                self.n\n    }", "self.n += x + 1;\n                self.n\n    }"))
        self.commit()
        self.assertEqual(self.check("--body").returncode, 1)


class Move(Fake):
    def test_moves_into_a_new_file_and_check_move_passes(self):
        p = run([MOVE, "crates/server/src/engine/guide.rs", "noun", "pause"], self.dir)
        self.assertIn("moved noun", p.stdout)
        self.assertIn("moved pause", p.stdout)
        e = self.read("crates/server/src/engine.rs")
        g = self.read("crates/server/src/engine/guide.rs")
        self.assertIn("mod guide;", e)
        self.assertNotIn("fn noun(&self)", e.split("#[cfg(test)]")[0])
        self.assertIn("fn noun() {}", e)  # the test module's own noun stays
        self.assertIn("    /// Says the noun.\n    /// Two lines of doc.\n    #[allow(dead_code)]\n    pub(super) fn noun(&self)", g)
        self.assertIn("pub(super) fn pause(&self)", g)
        self.assertIn("use super::*;", g)
        self.assertIn('let c = \'}\';', g)
        self.commit()
        q = self.check()
        self.assertEqual(q.returncode, 0, q.stdout)

    def test_a_pub_fn_keeps_its_visibility_and_the_mod_line_sits_with_the_others(self):
        run([MOVE, "crates/server/src/engine/guide.rs", "step_guide"], self.dir)
        e = self.read("crates/server/src/engine.rs")
        self.assertIn("mod wheel;\nmod guide;\n", e)
        self.assertIn("    pub fn step_guide(&mut self) -> u32 {", self.read("crates/server/src/engine/guide.rs"))

    def test_appends_to_an_existing_file_and_is_idempotent(self):
        run([MOVE, "crates/server/src/engine/wheel.rs", "second_block"], self.dir)
        w = self.read("crates/server/src/engine/wheel.rs")
        self.assertEqual(w.count("impl Engine {"), 1)
        self.assertIn("pub(super) fn second_block", w)
        self.assertIn("pub(super) fn turn", w)
        self.assertEqual(self.read("crates/server/src/engine.rs").count("mod wheel;"), 1)
        run(["git", "add", "-A"], self.dir)
        run(["git", "commit", "-qm", "moved"], self.dir)
        p = run([MOVE, "crates/server/src/engine/wheel.rs", "second_block"], self.dir)
        self.assertIn("already in", p.stdout)
        self.assertIn("nothing to move", p.stdout)
        self.assertEqual(self.read("crates/server/src/engine/wheel.rs"), w)

    def test_refuses_a_dirty_tree_an_unknown_name_and_a_bad_target(self):
        self.write("crates/server/src/engine/untracked.rs", "// x\n")
        p = run([MOVE, "crates/server/src/engine/guide.rs", "noun"], self.dir, check=False)
        self.assertEqual(p.returncode, 2)
        self.assertIn("not clean", p.stdout)
        os.remove(os.path.join(self.dir, "crates/server/src/engine/untracked.rs"))
        p = run([MOVE, "crates/server/src/engine/guide.rs", "no_such_fn"], self.dir, check=False)
        self.assertEqual(p.returncode, 2)
        self.assertIn("not a function", p.stdout)
        p = run([MOVE, "crates/server/src/other.rs", "noun"], self.dir, check=False)
        self.assertEqual(p.returncode, 2)
        self.assertEqual(self.read("crates/server/src/engine.rs"), ENGINE)  # nothing changed on a refusal


class MoveItems(Fake):
    EXTRA = '''
/// A settings type.
#[derive(Clone)]
pub struct Opts {
    pub a: u32,
    b: u32,
}

impl Default for Opts {
    fn default() -> Self { Opts { a: 1, b: 2 } }
}

impl Opts {
    fn twice(&self) -> u32 { self.b * 2 }
}

pub enum Cmd {
    Go,
}
'''

    def setUp(self):
        super().setUp()
        self.write("crates/server/src/engine.rs", self.read("crates/server/src/engine.rs") + self.EXTRA)
        self.commit()

    def test_moves_items_widens_them_and_check_move_passes(self):
        run([ITEMS, "crates/server/src/engine/types.rs", "Opts", "impl Opts", "LIMIT"], self.dir)
        e = self.read("crates/server/src/engine.rs")
        t = self.read("crates/server/src/engine/types.rs")
        self.assertNotIn("struct Opts", e)
        self.assertIn("mod types;", e)
        self.assertIn("pub use types::*;", e)
        self.assertTrue(t.startswith("use super::*;"))
        self.assertIn("/// A settings type.", t)
        self.assertIn("pub(super) b: u32,", t)
        self.assertIn("pub(super) fn twice", t)
        self.assertIn("pub(super) const LIMIT", t)
        self.commit()
        p = self.check()
        self.assertEqual(p.returncode, 0, p.stdout)

    def test_a_trait_impl_is_not_widened(self):
        run([ITEMS, "crates/server/src/engine/types.rs", "impl Opts"], self.dir)
        t = self.read("crates/server/src/engine/types.rs")
        self.assertIn("    fn default() -> Self", t)
        self.assertNotIn("pub(super) fn default", t)

    def test_refuses_an_unknown_name_and_a_dirty_tree(self):
        self.assertEqual(run([ITEMS, "crates/server/src/engine/types.rs", "Nope"], self.dir, check=False).returncode, 2)
        self.write("crates/server/src/engine.rs", self.read("crates/server/src/engine.rs") + "// dirty\n")
        self.assertEqual(run([ITEMS, "crates/server/src/engine/types.rs", "Opts"], self.dir, check=False).returncode, 2)


class Where(Fake):
    def test_finds_the_file_and_the_line(self):
        p = run([WHERE, "turn"], self.dir)
        self.assertEqual(p.stdout.strip(), "crates/server/src/engine/wheel.rs:5")
        p = run([WHERE, "step_guide"], self.dir)
        self.assertEqual(p.stdout.strip(), "crates/server/src/engine.rs:%d" % (ENGINE.split("\n").index("    pub fn step_guide(&mut self) -> u32 {") + 1))

    def test_follows_a_move_and_reports_a_missing_name(self):
        run([MOVE, "crates/server/src/engine/guide.rs", "step_guide"], self.dir)
        p = run([WHERE, "step_guide"], self.dir)
        self.assertTrue(p.stdout.startswith("crates/server/src/engine/guide.rs:"), p.stdout)
        p = run([WHERE, "nothing_like_it"], self.dir, check=False)
        self.assertEqual(p.returncode, 1)

    def test_a_longer_name_is_not_a_match(self):
        p = run([WHERE, "step"], self.dir, check=False)
        self.assertEqual(p.returncode, 1)


if __name__ == "__main__":
    unittest.main()
