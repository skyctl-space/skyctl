use super::super::*;

#[test]
fn a_fresh_record_comes_back_an_old_or_odd_one_does_not() {
    let j = resume_to_json("sun_disc", Some(1228.5), Some(true), None, 1_000_000);
    let r = resume_from_json(&j, 1_000_300, Instant::now()).expect("five minutes old");
    assert_eq!((r.mode, r.radius, r.guide), ("sun_disc", Some(1228.5), Some(true)));
    // not guiding when the record said so
    assert_eq!(resume_from_json(&resume_to_json("planet", None, None, None, 1_000_000), 1_000_010, Instant::now()).unwrap().guide, None);
    // a quarter of an hour: too old (a session from before), an anchor and an unknown mode: nothing to put back by itself
    assert!(resume_from_json(&j, 1_000_901, Instant::now()).is_none());
    assert!(resume_from_json(&resume_to_json("anchor", None, None, None, 1_000_000), 1_000_010, Instant::now()).is_none(), "an anchor without its place is not put back");
    assert!(resume_from_json(&resume_to_json("whatever", None, None, None, 1_000_000), 1_000_010, Instant::now()).is_none());
    assert!(resume_from_json(&serde_json::Value::Null, 1_000_010, Instant::now()).is_none());
    assert!(resume_from_json(&json!({ "mode": "limb" }), 1_000_010, Instant::now()).is_none(), "no time: not trusted");
}

/// #771: an anchor is put back at the place it held, and only with that place.
#[test]
fn an_anchor_comes_back_at_the_place_it_held() {
    let j = resume_to_json("anchor", None, Some(false), Some((812.5, 430.0)), 1_000_000);
    let r = resume_from_json(&j, 1_000_100, Instant::now()).expect("fresh, with its place");
    assert_eq!((r.mode, r.anchor, r.guide), ("anchor", Some((812.5, 430.0)), Some(false)));
    assert!(resume_from_json(&j, 1_000_901, Instant::now()).is_none(), "a quarter of an hour: not a restart any more");
    assert!(resume_from_json(&json!({ "mode": "anchor", "at": 1_000_000u64, "anchor": { "x": "left" } }), 1_000_010, Instant::now()).is_none());
}
