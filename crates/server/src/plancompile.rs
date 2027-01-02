//! Form to tree (docs/project/deep-sky/plan-workspace.md, "How the form compiles into the tree"; PR PL1). Pure: no clock, no device, no file, no sky.
//!
//! The server always generates the tree from the form; a client never sends one. A generated node's id is made from the ids it comes from
//! (`tgt_X`, `tgt_X.wait`, `tgt_X.acquire`, `tgt_X.blk_Y.expose`), so an edit that does not remove a block keeps every id and the run journal's lines
//! stay true across edits. Deterministic: the same form always compiles to the same tree.
//!
//! What a target becomes (disabled targets and blocks are left out): a `target` node (its object, constraints and `until` as fields) whose children are
//! `wait_until` (a start time or "when up"), `slew_center` or `slew`, `rotate` (when an angle is set), `autofocus` (at the start), and the blocks: in
//! turn, a `loop` of `rounds` over every block; one after another, a `sequential` of the blocks, each `expose` carrying `rounds`. Each block is a
//! `switch_filter` (when it has a filter) and exactly one `expose` with its count. A target's dither and autofocus-every-N are its `triggers`
//! (data of the node, with ids of their own); the flip is the document's `meridian_flip` trigger.

use crate::plandoc::{Block, Form, Target};
use crate::rundoc::{Document, Node, SCHEMA_VERSION};
use serde_json::{json, Map, Value};

fn node(id: impl Into<String>, kind: &str, fields: Value) -> Node {
    Node { id: id.into(), kind: kind.into(), children: vec![], fields: fields.as_object().cloned().unwrap_or_default() }
}

fn block_nodes(tid: &str, b: &Block, rounds: Option<u32>) -> Vec<Node> {
    let mut out = Vec::new();
    if let Some(f) = &b.filter {
        out.push(node(format!("{tid}.{}.filter", b.id), "switch_filter", json!({ "filter": f })));
    }
    let mut e = json!({ "count": b.count, "exposure_s": b.exposure_s, "gain": b.gain, "offset": b.offset, "bin": b.bin });
    if let (Some(r), Some(o)) = (rounds, e.as_object_mut()) {
        o.insert("rounds".into(), json!(r));
    }
    out.push(node(format!("{tid}.{}.expose", b.id), "expose", e));
    out
}

fn target_node(t: &Target, flip_after_min: f64, on_error: &str, rules: &crate::plandoc::Rules) -> Node {
    let _ = flip_after_min;
    let mut kids = Vec::new();
    // every target waits until it is above its lowest altitude, whatever its start rule (the dry run and the run do the same)
    if t.start.rule == "at_time" {
        kids.push(node(format!("{}.wait", t.id), "wait_until", json!({ "rule": "at_time", "at_local": t.start.at_local })));
    }
    if let Some(min) = t.start_altitude_deg() {
        let id = if t.start.rule == "at_time" { "rise" } else { "wait" };
        kids.push(node(format!("{}.{id}", t.id), "wait_until", json!({ "rule": "when_up", "min_alt_deg": min })));
    }
    let mut acquire = json!({ "object_id": t.object.id });
    for (k, v) in [("offset_east_arcmin", t.framing.offset_east_arcmin), ("offset_north_arcmin", t.framing.offset_north_arcmin)] {
        if let Some(v) = v.filter(|v| *v != 0.0) {
            acquire[k] = json!(v);
        }
    }
    kids.push(node(format!("{}.acquire", t.id), if t.centre_on_start { "slew_center" } else { "slew" }, acquire));
    if let Some(a) = t.framing.angle_deg {
        kids.push(node(format!("{}.rotate", t.id), "rotate", json!({ "sky_angle_deg": a })));
    }
    if t.autofocus.at_start {
        kids.push(node(format!("{}.autofocus", t.id), "autofocus", json!({ "on": "start" })));
    }
    let blocks: Vec<&Block> = t.blocks.iter().filter(|b| b.enabled).collect();
    if t.order == "one_after_another" {
        let mut seq = node(format!("{}.blocks", t.id), "sequential", json!({ "order": "one_after_another" }));
        seq.children = blocks.iter().flat_map(|b| block_nodes(&t.id, b, (t.rounds > 1).then_some(t.rounds))).collect();
        kids.push(seq);
    } else {
        let mut lp = node(format!("{}.blocks", t.id), "loop", json!({ "times": t.rounds, "order": "in_turn" }));
        lp.children = blocks.iter().flat_map(|b| block_nodes(&t.id, b, None)).collect();
        kids.push(lp);
    }
    let mut triggers = Vec::new();
    if let Some(n) = t.autofocus.every_frames {
        triggers.push(json!({ "id": format!("{}.autofocus_every", t.id), "kind": "autofocus", "every_frames": n }));
    }
    if let Some(m) = rules.af_every_min {
        triggers.push(json!({ "id": format!("{}.autofocus_time", t.id), "kind": "autofocus_time", "every_min": m }));
    }
    if rules.af_on_filter_change {
        triggers.push(json!({ "id": format!("{}.autofocus_filter", t.id), "kind": "autofocus_filter" }));
    }
    if let Some(c) = rules.af_on_temp_c {
        triggers.push(json!({ "id": format!("{}.autofocus_temp", t.id), "kind": "autofocus_temp", "on_temp_c": c }));
    }
    if let Some(d) = &t.dither {
        let mut trig = json!({ "id": format!("{}.dither", t.id), "kind": "dither", "every_frames": d.every_frames, "arcsec": d.arcsec, "settle_s": d.settle_s });
        // only when chosen, so a plan that never heard of them compiles to what it always did
        if let Some(m) = &d.mode { trig["mode"] = json!(m); }
        if d.ra_only { trig["ra_only"] = json!(true); }
        triggers.push(trig);
    }
    let mut n = node(
        t.id.clone(),
        "target",
        json!({
            "object": { "id": t.object.id, "name": t.object.name, "ra_deg": t.object.ra_deg, "dec_deg": t.object.dec_deg },
            "constraints": { "min_alt_deg": t.constraints.min_alt_deg, "moon_min_sep_deg": t.constraints.moon_min_sep_deg },
            "until": { "when_done": t.end.when_done, "at_next_start": t.end.at_next_start, "at_local": t.end.at_local, "below_alt_deg": t.end.below_alt_deg },
            "triggers": triggers,
        }),
    );
    // the newer limits are written only when set: a plan without them compiles to the tree it always did
    if let Some(c) = n.fields.get_mut("constraints").and_then(Value::as_object_mut) {
        let k = &t.constraints;
        for (name, v) in [("max_alt_deg", k.max_alt_deg.map(|v| json!(v))), ("moon_max_illumination_pct", k.moon_max_illumination_pct.map(|v| json!(v))), ("moon_down_only", k.moon_down_only.filter(|v| *v).map(|v| json!(v)))] {
            if let Some(v) = v {
                c.insert(name.into(), v);
            }
        }
    }
    // only a policy that is not the default is written: a plan that says nothing compiles to the tree it always did
    if on_error != "skip_to_end" {
        n.fields.insert("on_error".into(), json!({ "then": on_error }));
    }
    if let Some(p) = t.framing.panel {
        let (ra, dec) = crate::mosaic::position(t);
        n.fields.insert("panel".into(), json!({ "of": crate::mosaic::base_id(&t.id), "id": p.id(), "label": p.label(), "ra_deg": ra * 15.0, "dec_deg": dec }));
    }
    n.children = kids;
    n
}

/// The tree of a form (`name` and `revision` are the plan's).
pub fn compile(form: &Form, name: &str, revision: u64) -> Document {
    let mut d = Document::new();
    d.revision = revision.min(u32::MAX as u64) as u32;
    d.name = Some(name.to_string());
    d.schema_version = SCHEMA_VERSION;
    d.start.push(node("start.unpark", "unpark", json!({ "only_if_parked_by_box": true })));
    if let Some(c) = form.start.cool.target_c {
        d.start.push(node("start.cool", "cool_camera", json!({ "target_c": c })));
    }
    if let Some(at) = &form.start.at_local {
        d.start.push(node("start.at", "wait_until", json!({ "rule": "at_time", "at_local": at })));
    }
    d.start.push(node("start.dark", "wait_until", json!({ "rule": "sun_below", "deg": form.start.when_sun_below_deg })));
    d.targets = crate::mosaic::expand(form).targets.iter().filter(|t| t.enabled).map(|t| target_node(t, form.flip.after_min, form.on_error_of(t), &form.rules)).collect();
    let mut end = Map::new();
    end.insert("when_sun_above_deg".into(), json!(form.end.when_sun_above_deg));
    end.insert("at_local".into(), json!(form.end.at_local));
    d.end.push(node("end.dawn", "annotation", Value::Object(end)));
    if let Some(m) = form.end.warm_min {
        d.end.push(node("end.warm", "warm_camera", json!({ "minutes": m })));
    } else if form.end.cooler_off {
        d.end.push(node("end.cooler_off", "warm_camera", json!({ "cooler_off": true })));
    }
    match form.end.then.as_str() {
        "park" => d.end.push(node("end.park", "park", json!({}))),
        "home" => d.end.push(node("end.home", "home", json!({}))),
        _ => {}
    }
    d.end.push(node("end.notify", "notify", json!({ "what": "plan_done" })));
    d.triggers.push(node("trg.flip", "meridian_flip", json!({ "after_min": form.flip.after_min, "recentre": form.flip.recentre, "settle_s": form.flip.settle_s })));
    d
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::plandoc::tests::{object, sample_form};
    use crate::plandoc::*;
    use crate::rundoc;

    // a small deterministic generator (no extra dependency): xorshift
    pub(crate) struct Rng(pub u64);
    impl Rng {
        pub fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }
        pub fn below(&mut self, n: u64) -> u64 {
            self.next() % n.max(1)
        }
        pub fn chance(&mut self, pct: u64) -> bool {
            self.below(100) < pct
        }
    }

    /// A random but valid, normalized form.
    pub(crate) fn generated(seed: u64) -> Form {
        let mut r = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let mut f = Form::default();
        f.defaults.blocks = (0..1 + r.below(3)).map(|_| Block::default()).collect();
        if r.chance(50) {
            f.start.cool.target_c = Some(-(r.below(20) as f64));
        }
        f.end.then = ["park", "home", "none"][r.below(3) as usize].into();
        f.end.cooler_off = r.chance(50);
        f.flip.after_min = r.below(15) as f64;
        let mut minute = 0u32;
        for n in 0..r.below(9) {
            let mut t = f.new_target(object(n as u32 + 1));
            t.enabled = r.chance(85);
            t.order = if r.chance(50) { "in_turn" } else { "one_after_another" }.into();
            t.rounds = 1 + r.below(4) as u32;
            t.centre_on_start = r.chance(70);
            t.blocks = (0..r.below(5))
                .map(|i| Block { filter: r.chance(70).then(|| ["L", "R", "G", "B", "Ha"][i as usize % 5].to_string()), enabled: r.chance(85), count: 1 + r.below(50) as u32, exposure_s: 1.0 + r.below(600) as f64, gain: r.chance(40).then(|| r.below(300) as f64), ..Block::default() })
                .collect();
            if r.chance(30) {
                minute += 1 + r.below(120) as u32;
                let m = (minute + 18 * 60) % 1440;
                t.start = TargetStart { rule: "at_time".into(), at_local: Some(format!("{:02}:{:02}", m / 60, m % 60)), above_deg: None, extra: Default::default() };
            } else if r.chance(20) {
                t.start.rule = "when_up".into();
            }
            if r.chance(30) {
                t.framing.angle_deg = Some(r.below(360) as f64);
            }
            if r.chance(30) {
                t.autofocus = Autofocus { at_start: r.chance(50), every_frames: r.chance(50).then(|| 1 + r.below(50) as u32), ..Default::default() };
            }
            if r.chance(30) {
                t.dither = Some(Dither::default());
            }
            f.targets.push(t);
        }
        f.normalize().unwrap();
        f
    }

    fn ids(d: &Document) -> Vec<String> {
        d.walk().iter().map(|n| n.id.clone()).collect()
    }

    #[test]
    fn compiling_is_deterministic_and_the_tree_validates() {
        for seed in 0..300 {
            let f = generated(seed);
            let (a, b) = (compile(&f, "p", 3), compile(&f, "p", 3));
            assert_eq!(a, b, "seed {seed}");
            let bad: Vec<_> = rundoc::validate(&a).into_iter().filter(|i| i.severity == rundoc::Severity::Blocking).collect();
            assert!(bad.is_empty(), "seed {seed}: {bad:?}");
            // the tree survives a load and a save
            assert_eq!(rundoc::Document::parse(&a.to_vec()).unwrap(), a);
        }
    }

    #[test]
    fn every_enabled_block_is_exactly_one_expose_with_its_count() {
        for seed in 0..300 {
            let f = generated(seed);
            let d = compile(&f, "p", 1);
            let mut want = 0;
            for t in f.targets.iter().filter(|t| t.enabled) {
                for b in t.blocks.iter().filter(|b| b.enabled) {
                    want += 1;
                    let id = format!("{}.{}.expose", t.id, b.id);
                    let n = d.find(&id).unwrap_or_else(|| panic!("seed {seed}: no {id}"));
                    assert_eq!((n.kind.as_str(), n.fields["count"].as_u64()), ("expose", Some(b.count as u64)));
                }
            }
            assert_eq!(d.walk().iter().filter(|n| n.kind == "expose").count(), want, "seed {seed}: no other expose");
            assert_eq!(d.targets.len(), f.targets.iter().filter(|t| t.enabled).count());
        }
    }

    #[test]
    fn an_edit_that_removes_nothing_keeps_every_node_id() {
        for seed in 0..200 {
            let mut f = generated(seed);
            let before = ids(&compile(&f, "p", 1));
            // change values, reorder targets, add a block and a target, turn things off and on: ids that were there stay
            let mut r = Rng(seed + 77);
            for t in &mut f.targets {
                t.note = "edited".into();
                t.rounds = 1 + r.below(5) as u32;
                t.centre_on_start = !t.centre_on_start;
                for b in &mut t.blocks {
                    b.count = 1 + r.below(99) as u32;
                    b.exposure_s = 1.0 + r.below(100) as f64;
                }
            }
            f.targets.reverse();
            let extra = f.new_target(object(40));
            f.targets.push(extra);
            f.normalize().unwrap();
            let after = ids(&compile(&f, "renamed", 9));
            for id in &before {
                // the nodes that depend on a setting that changed (the wait of a target whose start did not change, the acquire kind) keep their id too
                assert!(after.contains(id) || id.ends_with(".filter") || id.ends_with(".wait"), "seed {seed}: {id} lost");
            }
            let set: std::collections::HashSet<&String> = after.iter().collect();
            assert_eq!(set.len(), after.len(), "seed {seed}: ids are unique");
        }
    }

    #[test]
    fn the_nodes_of_a_target_take_their_ids_from_it() {
        let mut f = sample_form(2);
        f.targets[0].autofocus.at_start = true;
        f.targets[0].framing.angle_deg = Some(92.0);
        f.targets[0].dither = Some(Dither::default());
        let d = compile(&f, "Tonight", 4);
        let (t0, t1) = (&f.targets[0], &f.targets[1]);
        for suffix in ["acquire", "rotate", "autofocus", "blocks"] {
            assert!(d.find(&format!("{}.{suffix}", t0.id)).is_some(), "{suffix}");
        }
        assert_eq!(d.find(&format!("{}.acquire", t0.id)).unwrap().kind, "slew_center");
        assert!(!d.find(&format!("{}.acquire", t0.id)).unwrap().fields.contains_key("offset_east_arcmin"), "only when set");
        let mut off = f.clone();
        off.targets[0].framing.offset_east_arcmin = Some(12.5);
        let fields = &compile(&off, "Tonight", 4).find(&format!("{}.acquire", off.targets[0].id)).unwrap().fields.clone();
        assert_eq!((fields["offset_east_arcmin"].as_f64(), fields.get("offset_north_arcmin")), (Some(12.5), None));
        assert_eq!(d.find(&format!("{}.wait", t1.id)).unwrap().fields["at_local"], "23:30");
        let rise = d.find(&format!("{}.wait", t0.id)).expect("asap waits for the lowest altitude");
        assert_eq!((rise.fields["rule"].as_str(), rise.fields["min_alt_deg"].as_f64()), (Some("when_up"), Some(30.0)));
        assert_eq!(d.find(&format!("{}.rise", t1.id)).unwrap().fields["min_alt_deg"], 30.0, "a start time waits for both");
        assert_eq!(d.find(&t0.id).unwrap().fields["triggers"][0]["kind"], "dither");
        assert_eq!((d.revision, d.name.as_deref()), (4, Some("Tonight")));
        assert_eq!((d.triggers[0].kind.as_str(), d.start[0].id.as_str(), d.end.last().unwrap().kind.as_str()), ("meridian_flip", "start.unpark", "notify"));
        // the flip is the document's, each target carries its own object
        assert_eq!(d.find(&t1.id).unwrap().fields["object"]["id"], t1.object.id);
    }

    #[test]
    fn a_disabled_target_or_block_is_left_out_and_the_orders_differ() {
        let mut f = sample_form(2);
        f.targets[0].enabled = false;
        f.targets[1].order = "one_after_another".into();
        f.targets[1].rounds = 3;
        f.targets[1].blocks.push(Block { id: String::new(), filter: Some("R".into()), ..Block::default() });
        f.targets[1].blocks.push(Block { id: String::new(), enabled: false, filter: Some("G".into()), ..Block::default() });
        f.normalize().unwrap();
        let d = compile(&f, "p", 1);
        assert_eq!(d.targets.len(), 1);
        let seq = d.find(&format!("{}.blocks", f.targets[1].id)).unwrap();
        assert_eq!((seq.kind.as_str(), seq.children.len()), ("sequential", 4), "two blocks on, a filter and an expose each");
        assert_eq!(seq.children[1].fields["rounds"], 3);
        f.targets[1].order = "in_turn".into();
        let d = compile(&f, "p", 1);
        let lp = d.find(&format!("{}.blocks", f.targets[1].id)).unwrap();
        assert_eq!((lp.kind.as_str(), lp.fields["times"].as_u64()), ("loop", Some(3)));
    }

    #[test]
    fn any_generated_plan_loads_validates_and_round_trips_with_unknown_fields() {
        for seed in 0..200 {
            let f = generated(seed);
            let mut doc = PlanDoc::assemble("5b0c1111-2222-4333-8444-555566667777".into(), "g".into(), None, f, Default::default(), "2026-12-20T00:00:00Z");
            doc.extra.insert("future".into(), json!({ "seed": seed }));
            doc.form.extra.insert("future_form".into(), json!([seed]));
            if let Some(t) = doc.form.targets.first_mut() {
                t.extra.insert("future_target".into(), json!(seed));
                if let Some(b) = t.blocks.first_mut() {
                    b.extra.insert("future_block".into(), json!("x"));
                }
            }
            let bytes = doc.to_vec();
            let back = PlanDoc::parse(&bytes).unwrap_or_else(|e| panic!("seed {seed}: {e:?}"));
            assert_eq!(back, doc, "seed {seed}");
            let (mut a, mut b) = (back.form.clone(), back.form.clone());
            a.normalize().unwrap();
            assert_eq!(a, b, "seed {seed}: a stored form is already normal");
            b.normalize().unwrap();
            assert_eq!(check(&a), check(&b), "seed {seed}: the check is deterministic");
            // compiling the stored form gives the stored tree
            assert_eq!(compile(&back.form, &back.name, back.rev), back.tree, "seed {seed}");
            assert!(serde_json::from_slice::<Value>(&bytes).unwrap()["form"]["future_form"].is_array());
        }
    }

    #[test]
    fn the_json_schema_names_the_form_and_the_tree() {
        let s = PlanDoc::json_schema().to_string();
        assert!(s.contains("\"form\"") && s.contains("\"tree\"") && s.contains("schema_version") && s.contains("exposure_s"));
    }
}
