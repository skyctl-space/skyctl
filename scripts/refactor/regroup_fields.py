#!/usr/bin/env python3
"""Regroup fields of `Engine` into a named group struct (PR 18, docs/project/engine-field-groups.md).

    scripts/refactor/regroup_fields.py <group-name>     # one of the keys of GROUPS below

A RENAME OF FIELD PATHS ONLY: `self.pad_lease` becomes `self.pad.lease`. The field lines (with their doc comments) move out of
`pub struct Engine` into a new struct in `engine/state.rs`, the initial values move out of the literal in `engine/boot.rs` into a
nested literal (same expressions), and every `self.<old>` in crates/server/src becomes `self.<group>.<new>`. What the script does
not catch (a receiver that is not `self`: tests) the compiler names; fix those by the same rename.
"""
import re, sys, pathlib

ROOT = pathlib.Path(__file__).resolve().parents[2]
SRC = ROOT / "crates/server/src"

# group -> (struct name, field name in Engine, [(old field, new field)])
GROUPS = {
    "mount": ("MountUnit", "mnt", [
        ("mount", "mount"), ("mount_tracking", "tracking"), ("mount_rate", "rate"), ("power_on_doubt", "power_on_doubt"),
        ("rate_source", "rate_source"), ("rate_persisted", "rate_persisted"), ("rate_record", "rate_record"),
        ("mount_state", "state"), ("last_mount_poll", "last_poll"), ("mount_pointing", "pointing"),
        ("pointing_read_moving", "pointing_read_moving"), ("own_stop_until", "own_stop_until"),
        ("last_pointing_read", "last_pointing_read"), ("pointing_read_ms", "pointing_read_ms"),
        ("mount_poll_failures", "poll_failures"), ("pending_mount", "pending"), ("mount_link_was_lost", "link_was_lost"),
        ("sync_ha_ref", "sync_ha_ref"), ("position_synced_at", "position_synced_at"),
        ("tracking_off_since", "tracking_off_since"), ("tracking_off_noticed", "tracking_off_noticed")]),
    "pad": ("PadState", "pad", [
        ("manual_slew_until", "manual_slew_until"), ("stop_watch", "stop_watch"), ("pad_axes", "axes"),
        ("pad_speed", "speed"), ("pad_lease", "lease")]),
    "pointing": ("PointingState", "pointing", [
        ("pointing", "store"), ("pointing_centred_since", "centred_since"), ("pointing_last_learn", "last_learn"),
        ("pointing_used", "used"), ("pointing_prompt_after", "prompt_after")]),
}


def main():
    if len(sys.argv) != 2 or sys.argv[1] not in GROUPS:
        print(__doc__); return 2
    sname, fname, pairs = GROUPS[sys.argv[1]]
    olds = {o: n for o, n in pairs}
    eng = SRC / "engine.rs"
    lines = eng.read_text().split("\n")
    start = next(i for i, l in enumerate(lines) if l.startswith("pub struct Engine {"))
    end = next(i for i in range(start, len(lines)) if lines[i] == "}")
    out, block, grp = [], [], {}
    first_at = None
    for i in range(start + 1, end):
        l = lines[i]
        if l.strip().startswith("///"):
            block.append(l); continue
        m = re.match(r"    ([a-z_0-9]+): (.*),$", l)
        if m and m.group(1) in olds:
            grp[m.group(1)] = (block + [l])
            if first_at is None: first_at = len(out)
            block = []
        else:
            out.extend(block); out.append(l); block = []
    assert len(grp) == len(olds), set(olds) - set(grp)
    out.insert(first_at, f"    {fname}: {sname},")
    lines[start + 1:end] = out
    eng.write_text("\n".join(lines))
    # the group struct
    st = SRC / "engine/state.rs"
    body = st.read_text() if st.exists() else "use super::*;\n"
    body += f"\npub(super) struct {sname} {{\n"
    for o, n in pairs:
        for l in grp[o]:
            m = re.match(r"    ([a-z_0-9]+): (.*),$", l)
            body += (f"    pub(super) {n}: {m.group(2)},\n" if m else l + "\n")
    body += "}\n"
    st.write_text(body)
    # the initial values in boot.rs
    boot = SRC / "engine/boot.rs"
    bl = boot.read_text().split("\n")
    s0 = next(i for i, l in enumerate(bl) if l.strip().startswith("let engine = Engine {"))
    e0 = next(i for i in range(s0, len(bl)) if bl[i] == "    };")
    keep, vals, at = [], {}, None
    for i in range(s0 + 1, e0):
        m = re.match(r"        ([a-z_0-9]+): (.*),$", bl[i])
        if m and m.group(1) in olds:
            vals[m.group(1)] = m.group(2)
            if at is None: at = len(keep)
        else:
            keep.append(bl[i])
    assert len(vals) == len(olds), set(olds) - set(vals)
    lit = [f"        {fname}: {sname} {{"] + [f"            {n}: {vals[o]}," for o, n in pairs] + ["        },"]
    keep[at:at] = lit
    bl[s0 + 1:e0] = keep
    boot.write_text("\n".join(bl))
    # the uses
    pat = re.compile(r"(?<![\w.])self\.(" + "|".join(sorted(olds, key=len, reverse=True)) + r")\b")
    for f in SRC.rglob("*.rs"):
        if f.name == "state.rs": continue
        t = f.read_text()
        n = pat.sub(lambda m: f"self.{fname}.{olds[m.group(1)]}", t)
        if n != t: f.write_text(n)


sys.exit(main())
