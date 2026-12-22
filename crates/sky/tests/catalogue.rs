//! The pack reader, the catalogue's search and ranking, the visibility report and the optics. Fixed times only: nothing here reads the clock.

use skyctl_sky::catalogue::{key, user_object, Catalogue, Source};
use skyctl_sky::events::Visibility;
use skyctl_sky::horizon::hour_angle_deg;
use skyctl_sky::pack::{parse_names, parse_objects, parse_stars, sha256_hex, Manifest, Pack, PackError};
use skyctl_sky::setup::{fov, AngleSource, Optics};
use skyctl_sky::testpack::{names_file, objects_file, stars_file, write_test_pack};
use skyctl_sky::time::unix_from_civil;
use skyctl_sky::visibility::{night_start, report};
use skyctl_sky::{Site, Target};
use std::path::PathBuf;

fn scratch(name: &str) -> PathBuf {
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let d = std::env::temp_dir().join(format!("skyctl-sky-{name}-{}-{}", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    let _ = std::fs::remove_dir_all(&d);
    d
}

fn catalogue() -> Catalogue {
    let d = scratch("cat");
    write_test_pack(&d).unwrap();
    let pack = Pack::load_dir(&d).unwrap();
    let _ = std::fs::remove_dir_all(&d);
    Catalogue::from_pack(&pack)
}

fn ids(hits: &[skyctl_sky::catalogue::Hit]) -> Vec<String> {
    hits.iter().map(|h| h.object.id.clone()).collect()
}

#[test]
fn the_test_pack_loads_with_its_objects_names_and_named_stars() {
    let d = scratch("load");
    write_test_pack(&d).unwrap();
    let p = Pack::load_dir(&d).unwrap();
    assert_eq!(p.manifest.pack_version, "test.1");
    assert_eq!(p.objects.len(), 9 + 3 + 4, "the first object file, then the second");
    assert_eq!(p.objects[0].names, ["NGC 224", "M 31", "Andromeda Galaxy"]);
    assert_eq!(p.objects[0].constellation, Some("And"));
    assert!((p.objects[0].ra_deg - 10.6847).abs() < 1e-6 && (p.objects[0].dec_deg - 41.2687).abs() < 1e-6);
    assert_eq!(p.objects[0].mag, Some(3.4));
    assert_eq!(p.named_stars.len(), 3, "the star without a name is dropped");
    assert_eq!(p.star_names[&91262][0], (0, "Vega".to_string()));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_file_that_is_not_the_manifests_is_refused_before_it_is_read() {
    let d = scratch("mismatch");
    write_test_pack(&d).unwrap();
    let mut b = std::fs::read(d.join("objects.svo")).unwrap();
    b[40] ^= 1;
    std::fs::write(d.join("objects.svo"), &b).unwrap();
    assert_eq!(Pack::load_dir(&d).unwrap_err(), PackError::Mismatch("objects.svo".into()));
    std::fs::remove_file(d.join("objects.svo")).unwrap();
    assert_eq!(Pack::load_dir(&d).unwrap_err(), PackError::Missing("objects.svo".into()));
    std::fs::remove_file(d.join("manifest.json")).unwrap();
    assert_eq!(Pack::load_dir(&d).unwrap_err(), PackError::Missing("manifest.json".into()));
    let _ = std::fs::remove_dir_all(&d);
    assert!(matches!(Pack::load_dir(&scratch("nothere")), Err(PackError::Missing(_))));
}

#[test]
fn a_manifest_that_breaks_the_formats_rules_is_refused() {
    let good = |files: &str| format!(r#"{{"format":"skyview-pack","format_version":1,"pack_version":"x","files":[{files}]}}"#);
    let f = |p: &str| format!(r#"{{"path":"{p}","role":"objects","sha256":"{}","bytes":1}}"#, "a".repeat(64));
    assert!(Manifest::parse(good(&f("objects.svo")).as_bytes()).is_ok());
    for bad in ["/etc/passwd", "../x", "a/../b", r"a\\b", "c:x", "a//b", ""] {
        assert!(Manifest::parse(good(&f(bad)).as_bytes()).is_err(), "{bad:?}");
    }
    assert!(Manifest::parse(good(&format!("{},{}", f("a"), f("a"))).as_bytes()).is_err(), "a duplicate path");
    assert!(Manifest::parse(br#"{"format":"other","format_version":1,"pack_version":"x","files":[]}"#).is_err());
    assert!(Manifest::parse(br#"{"format":"skyview-pack","format_version":2,"pack_version":"x","files":[]}"#).is_err());
    assert!(Manifest::parse(good(r#"{"path":"a","sha256":"zz","bytes":1}"#).as_bytes()).is_err());
    assert!(Manifest::parse(&vec![b' '; (1 << 20) + 1]).is_err());
    assert!(Manifest::parse(b"not json").is_err());
}

#[test]
fn damaged_binary_files_are_errors_and_never_a_panic() {
    let files: [(&str, Vec<u8>); 3] = [("SVOB", objects_file()), ("SVNM", names_file()), ("SVST", stars_file())];
    for (magic, good) in &files {
        let parse = |b: &[u8]| match *magic {
            "SVOB" => parse_objects(b).map(|v| v.len()),
            "SVNM" => parse_names(b).map(|v| v.len()),
            _ => parse_stars(b).map(|v| v.len()),
        };
        assert!(parse(good).is_ok(), "{magic}");
        // every truncation
        for n in 0..good.len() {
            let _ = parse(&good[..n]);
        }
        assert!(parse(&[]).is_err() && parse(b"XXXX0000000000000000").is_err());
        // an unknown version
        let mut v = good.clone();
        v[4] = 9;
        assert!(parse(&v).is_err(), "{magic} version");
        // every byte flipped, one at a time, and an absurd count
        for i in 0..good.len() {
            let mut m = good.clone();
            m[i] ^= 0xFF;
            let _ = parse(&m);
        }
        let mut huge = good.clone();
        huge[8..12].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(parse(&huge).is_err(), "{magic} count");
    }
}

#[test]
fn names_are_cleaned_of_control_and_direction_characters() {
    let mut b = names_file();
    // replace the first name "Vega" with "Ve\u{202E}a" bytes of the same length is not possible; build a one-name file instead
    b.truncate(16);
    let name = "Ve\u{202E}ga\u{0007}";
    b.extend_from_slice(&5u32.to_le_bytes());
    b.push(0);
    b.push(name.len() as u8);
    b.extend_from_slice(name.as_bytes());
    b[8..12].copy_from_slice(&1u32.to_le_bytes());
    let n = parse_names(&b).unwrap();
    assert_eq!(n[&5][0].1, "Vega");
}

#[test]
fn designations_compare_by_one_key() {
    for same in [["M31", "m 31", "Messier 31", "M  31", "m-31"], ["NGC 224", "ngc224", "NGC 0224", "n g c 224", "NGC224"]] {
        let k = key(same[0]);
        assert!(!k.is_empty());
        for s in same {
            if s != "n g c 224" {
                assert_eq!(key(s), k, "{s}");
            }
        }
    }
    assert_ne!(key("M 31"), key("M 3"));
    assert_ne!(key("NGC 224"), key("NGC 2240"));
    assert_eq!(key("   "), "");
    assert_eq!(key("0"), "0");
}

#[test]
fn a_designation_a_name_and_a_star_find_their_object() {
    let c = catalogue();
    for q in ["m31", "M 31", "messier 31", "NGC 224", "ngc0224", "andromeda", "Andromeda Galaxy"] {
        assert_eq!(c.search(q, None, 5, &[])[0].object.id, "dso:NGC 224", "{q}");
    }
    assert_eq!(c.search("orion neb", None, 5, &[])[0].object.id, "dso:NGC 1976");
    assert_eq!(c.search("vega", None, 5, &[])[0].object.id, "star:91262");
    assert_eq!(c.search("alf lyr", None, 5, &[])[0].object.id, "star:91262");
    assert_eq!(c.search("moon", None, 5, &[])[0].object.id, "body:Moon");
    // an id is the pack's primary designation; another designation that is exactly one object's finds it, and a user id is never found
    assert_eq!(c.get("dso:NGC 224").unwrap().id, "dso:NGC 224");
    assert_eq!(c.get("dso:M 31").unwrap().id, "dso:NGC 224");
    assert_eq!(c.get("dso:m31").unwrap().id, "dso:NGC 224");
    assert!(c.get("dso:M 99").is_none() && c.get("user:x").is_none() && c.get("star:1").is_none() && c.get("M 31").is_none());
}

#[test]
fn lynds_and_rcw_objects_are_found_and_carry_a_size_and_no_magnitude() {
    let c = catalogue();
    for q in ["LDN 1622", "ldn1622", "LDN 01622"] {
        let h = &c.search(q, None, 5, &[])[0];
        assert_eq!(h.object.id, "dso:LDN 1622", "{q}");
        assert_eq!((h.object.kind, h.object.mag, h.object.opacity), ("dark_nebula", None, Some(6)));
        assert_eq!(h.object.major_arcmin, Some(23.6));
    }
    let r = &c.search("RCW 38", None, 5, &[])[0];
    assert_eq!((r.object.id.as_str(), r.object.kind, r.object.mag, r.object.opacity), ("dso:RCW 38", "emission_nebula", None, None));
    assert_eq!(r.object.major_arcmin, Some(40.0));
    // an RCW region also answers to the Gum number it carries, and a prefix finds the numbers that follow
    assert_eq!(c.search("Gum 22", None, 5, &[])[0].object.id, "dso:RCW 38");
    assert_eq!(c.search("rcw 5", None, 5, &[])[0].object.id, "dso:RCW 53");
    // the filter by kind works for the new kinds
    assert_eq!(ids(&c.search("ldn", Some("dark_nebula"), 10, &[])), ["dso:LDN 1", "dso:LDN 1622"].map(String::from));
}

#[test]
fn caldwell_numbers_find_the_object_and_the_double_cluster_is_one_thing() {
    let c = catalogue();
    for q in ["C 14", "c14", "Caldwell 14", "caldwell14", "CALDWELL 014"] {
        let h = c.search(q, None, 5, &[]);
        assert_eq!(h[0].object.id, "dso:C 14", "{q}: the object whose own designation it is comes first");
        // NGC 869 and 884 carry it as a cross-reference, so a search for the Caldwell number finds them too
        assert_eq!(ids(&h), ["dso:C 14", "dso:NGC 869", "dso:NGC 884"].map(String::from), "{q}");
    }
    assert_eq!(c.search("NGC 869", None, 5, &[])[0].object.id, "dso:NGC 869");
    assert_eq!(c.search("Caldwell 20", None, 5, &[])[0].object.id, "dso:NGC 7000");
    assert_eq!(c.get("dso:Caldwell 14").unwrap().id, "dso:C 14", "a name three objects carry is the one whose primary it is");
    assert_eq!(c.get("dso:NGC 869").unwrap().id, "dso:NGC 869");
    // the twin rule: the clusters point at the Caldwell object, which points at nothing; an RCW region's NGC number is no twin
    let by = |id: &str| c.get(id).unwrap().clone();
    assert_eq!(c.caldwell_twin(&by("dso:NGC 869")).unwrap().id, "dso:C 14");
    assert_eq!(c.caldwell_twin(&by("dso:NGC 884")).unwrap().id, "dso:C 14");
    assert!(c.caldwell_twin(&by("dso:C 14")).is_none());
    assert!(c.caldwell_twin(&by("dso:NGC 7000")).is_none(), "C 20 is NGC 7000's own number and no object has it as a primary");
    assert!(c.caldwell_twin(&by("dso:RCW 53")).is_none());
}

#[test]
fn m3_is_the_exact_hit_and_the_longer_numbers_follow() {
    let c = catalogue();
    assert_eq!(ids(&c.search("m3", None, 10, &[]))[..3], ["dso:NGC 5272", "dso:NGC 224", "dso:NGC 7099"].map(String::from));
    // a number alone is found by the substring of the designation
    assert_eq!(c.search("5272", None, 5, &[])[0].object.id, "dso:NGC 5272");
}

#[test]
fn a_misspelling_is_found_by_the_fuzzy_tier_only_when_the_query_is_long_enough() {
    let c = catalogue();
    let h = c.search("sirus", None, 5, &[]);
    assert_eq!((h[0].object.id.as_str(), h[0].tier), ("star:32349", 4));
    assert_eq!(c.search("androneda", None, 5, &[])[0].object.id, "dso:NGC 224");
    assert!(c.search("sx", None, 5, &[]).is_empty(), "a query of two characters is never fuzzy");
    assert_eq!(c.search("m31", None, 10, &[]).iter().filter(|h| h.tier == 4).count(), 0, "a designation with a wrong digit is another object, not a typo");
    assert!(c.search("zzzzzz", None, 5, &[]).is_empty());
    assert!(c.search("", None, 5, &[]).is_empty() && c.search("   ", None, 5, &[]).is_empty() && c.search("--", None, 5, &[]).is_empty());
    assert!(c.search("m31", None, 0, &[]).is_empty());
}

#[test]
fn a_catalogue_designation_outranks_a_persons_copy_of_it() {
    let c = catalogue();
    let mine = user_object("user:11111111-1111-4111-8111-111111111111".into(), "M 31".into(), 0.0, 0.0, "other", Some(-5.0));
    let brighter_elsewhere = user_object("user:22222222-2222-4222-8222-222222222222".into(), "M31 field".into(), 1.0, 1.0, "other", Some(-9.0));
    let h = c.search("m31", None, 10, &[mine.clone(), brighter_elsewhere]);
    assert_eq!(h[0].object.id, "dso:NGC 224", "the catalogue's exact designation is first, whatever the magnitude of the copy");
    assert_eq!(h[1].object.id, mine.id);
    assert!(!h[0].copies_catalogue && h[1].copies_catalogue, "a copy is marked (rule R6)");
    assert_eq!(h[1].object.source, Source::User);
    assert!(c.has_name("Messier 31") && !c.has_name("My field"));
    // narrowing
    assert!(c.search("m31", Some("user"), 10, &[mine]).iter().all(|h| h.object.group() == "user"));
    assert!(c.search("m", Some("galaxy"), 10, &[]).iter().all(|h| h.object.kind == "galaxy"));
}

#[test]
fn a_long_query_is_cut_and_a_limit_is_kept() {
    let c = catalogue();
    let long = "m31 ".repeat(100);
    let _ = c.search(&long, None, 5, &[]);
    assert!(c.search("m", None, 3, &[]).len() <= 3);
}

fn t(y: i64, mo: i64, d: i64, h: i64, mi: i64) -> f64 {
    unix_from_civil(y, mo, d, h, mi, 0.0)
}

#[test]
fn the_transit_altitude_is_the_colatitude_plus_the_declination_and_the_hour_angle_is_zero_then() {
    // M31 from 51.5 N, 0 E
    let site = Site::new(51.5, 0.0);
    let now = t(2026, 10, 15, 20, 0);
    let target = Target::fixed(10.6847 / 15.0, 41.2687);
    let r = report(target, site, now, 30.0, 25);
    let tr = r.events.transit.expect("a transit");
    let alt = r.events.transit_altitude_deg.unwrap();
    // the declination of date is up to 0.15 degree from the catalogue's J2000 one
    assert!((alt - (90.0 - 51.5 + 41.2687)).abs() < 0.2, "{alt}");
    assert!((alt - (90.0 - 51.5 + target.apparent(site, tr).1)).abs() < 0.01, "{alt}");
    let (ra, _) = target.apparent(site, tr);
    assert!(hour_angle_deg(ra, tr, site).abs() < 0.01);
    assert_eq!(r.events.visibility, Visibility::Crosses, "it crosses 30 degrees");
    let (rise, set) = (r.events.rise.unwrap(), r.events.set.unwrap());
    for at in [rise, set] {
        let (a, _) = target.alt_az(site, at);
        assert!((a - 30.0).abs() < 0.05, "{a}");
    }
    assert_eq!(r.curve.len(), 25);
    assert!(r.curve.windows(2).all(|w| w[1].0 > w[0].0));
    // the same object is circumpolar for the conventional horizon at that latitude
    let low = report(target, site, now, -0.57, 5);
    assert_eq!(low.events.visibility, Visibility::AlwaysAbove);
}

#[test]
fn an_object_that_never_clears_the_limit_says_so_and_a_circumpolar_one_too() {
    let sirius = Target::fixed(101.2872 / 15.0, -16.7161);
    let polaris = Target::fixed(37.9546 / 15.0, 89.2641);
    let now = t(2026, 1, 10, 22, 0);
    assert_eq!(report(sirius, Site::new(60.0, 10.0), now, 30.0, 5).events.visibility, Visibility::NeverRises);
    assert_eq!(report(sirius, Site::new(60.0, 10.0), now, 0.0, 5).events.visibility, Visibility::Crosses);
    assert_eq!(report(polaris, Site::new(40.0, -100.0), now, 30.0, 5).events.visibility, Visibility::AlwaysAbove);
    assert_eq!(report(polaris, Site::new(-40.0, -100.0), now, 0.0, 5).events.visibility, Visibility::NeverRises);
}

#[test]
fn the_night_that_tonight_means_is_never_one_that_is_over() {
    let site = Site::new(40.0, 0.0);
    // 2026-06-21 at longitude 0: local noon is at 12:00 UTC
    let noon = t(2026, 6, 21, 12, 0);
    assert_eq!(night_start(site, t(2026, 6, 21, 21, 0)), noon, "the evening: tonight");
    assert_eq!(night_start(site, t(2026, 6, 22, 1, 0)), noon, "after midnight, still dark: the night in progress");
    assert_eq!(night_start(site, t(2026, 6, 21, 8, 0)), noon, "the morning: the coming night");
    // dawn twilight (the Sun above -18 degrees, still below the horizon): no dark is left in that night, so tonight is the coming one
    assert_eq!(night_start(site, t(2026, 6, 22, 4, 0)), noon + 86400.0, "after astronomical dawn begins, the coming night");
    assert_eq!(night_start(site, t(2026, 6, 21, 14, 0)), noon, "the afternoon: the coming night");
    // the bodies: the Sun's separation from the Sun is nothing
    let r = report(Target::Sun, site, t(2026, 6, 21, 12, 0), 30.0, 5);
    assert!(r.sun_separation_deg < 0.01 && r.sun_alt_deg > 70.0);
    let m = report(Target::Body(skyctl_tracking::bodies::Body::Moon), site, t(2026, 6, 21, 22, 0), 10.0, 5);
    assert!(m.moon_separation_deg < 0.01);
}

#[test]
fn a_polar_summer_has_no_astronomical_night_and_so_no_dark_window() {
    let r = report(Target::fixed(0.0, 80.0), Site::new(70.0, 20.0), t(2026, 6, 21, 12, 0), 10.0, 5);
    assert_eq!(r.astronomical.visibility, Visibility::AlwaysAbove);
    assert!(r.dark.is_empty());
    // and a mid-latitude winter night has one
    let w = report(Target::fixed(0.0, 80.0), Site::new(40.0, 0.0), t(2026, 12, 21, 20, 0), 10.0, 5);
    assert!(!w.dark.is_empty());
}

#[test]
fn the_field_of_view_follows_the_sensor_the_focal_length_and_the_binning() {
    let o = Optics { focal_mm: 1000.0, pixel_um: 3.76, width_px: 3008, height_px: 3008, binning: 1 };
    let f = fov(&o).unwrap();
    assert!((f.scale_arcsec_px - 0.7756).abs() < 0.001, "{}", f.scale_arcsec_px);
    assert!((f.width_deg - 0.6482).abs() < 0.001 && (f.width_deg - f.height_deg).abs() < 1e-12);
    assert!((f.diagonal_deg - f.width_deg * 2f64.sqrt()).abs() < 1e-4);
    // binning 2 reads out half the pixels, each twice as big: the same field, twice the scale
    let b = fov(&Optics { binning: 2, width_px: 1504, height_px: 1504, ..o }).unwrap();
    assert!((b.width_deg - f.width_deg).abs() < 1e-3 && (b.scale_arcsec_px - 2.0 * f.scale_arcsec_px).abs() < 1e-3);
    for bad in [Optics { focal_mm: 0.0, ..o }, Optics { pixel_um: f64::NAN, ..o }, Optics { width_px: 0, ..o }, Optics { binning: 0, ..o }, Optics { focal_mm: -5.0, ..o }] {
        assert!(fov(&bad).is_none());
    }
    assert_eq!(AngleSource::choose(Some(370.0), Some(10.0)), AngleSource::Rotator(10.0));
    assert_eq!(AngleSource::choose(None, Some(-90.0)), AngleSource::Solve(270.0));
    assert_eq!(AngleSource::choose(Some(f64::NAN), None), AngleSource::None);
}

#[test]
fn the_sha256_is_the_standard_one() {
    assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
}

/// Against the real pack, when it is in the cache (`scripts/fetch-sky-pack.sh`): the numbers of skyview's manifest, and the well-known objects.
#[test]
fn the_real_pack_when_it_is_there() {
    // SKYCTL_TEST_SKY_PACK points at a local build of the pack (a folder as skyview's packer writes it) that is not pinned yet
    let dir = std::env::var_os("SKYCTL_TEST_SKY_PACK")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../vendor");
            let pinned: serde_json::Value = serde_json::from_slice(&std::fs::read(root.join("sky-pack-manifest.json")).unwrap()).unwrap();
            root.join(".cache/sky-pack").join(pinned["pack_version"].as_str().unwrap())
        });
    if !dir.join("manifest.json").exists() {
        eprintln!("the real pack is not in vendor/.cache: skipped");
        return;
    }
    let pack = Pack::load_dir(&dir).unwrap();
    assert!(pack.objects.len() > 13_000, "{}", pack.objects.len());
    assert!((400..=500).contains(&pack.named_stars.len()), "{}", pack.named_stars.len());
    let c = Catalogue::from_pack(&pack);
    for (q, want) in [("m31", "And"), ("m42", "Ori"), ("m45", "Tau"), ("ngc 7000", "Cyg"), ("m13", "Her"), ("m27", "Vul")] {
        let h = &c.search(q, None, 3, &[])[0];
        assert_eq!(h.tier, 0, "{q}");
        assert_eq!(h.object.constellation, Some(want), "{q}: {:?}", h.object);
    }
    let m31 = c.search("m31", None, 1, &[])[0].object.clone();
    assert_eq!(m31.id, "dso:NGC 224");
    assert!((m31.ra_hours.unwrap() * 15.0 - 10.68).abs() < 0.05 && (m31.dec_deg.unwrap() - 41.27).abs() < 0.05, "{m31:?}");
    assert_eq!(c.get("dso:M 31").unwrap().id, m31.id);
    assert_eq!(c.search("andromeda", None, 1, &[])[0].object.id, m31.id);
    let vega = &c.search("vega", None, 1, &[])[0];
    assert_eq!((vega.object.id.as_str(), vega.tier), ("star:91262", 0), "{vega:?}");
    assert!((vega.object.ra_hours.unwrap() - 18.6156).abs() < 0.01 && (vega.object.dec_deg.unwrap() - 38.78).abs() < 0.05);
    assert_eq!(c.search("sirius", None, 1, &[])[0].object.id, "star:32349");
    assert_eq!(c.search("polaris", None, 1, &[])[0].object.id, "star:11767");
    // Lynds, RCW and Caldwell, when the pack has the file of the dark nebulae and emission regions
    if pack.manifest.files.iter().any(|f| f.path == "objects-nebulae.svo") {
        let ldn = pack.objects.iter().filter(|o| o.names[0].starts_with("LDN ")).count();
        let rcw = pack.objects.iter().filter(|o| o.names[0].starts_with("RCW ")).count();
        assert_eq!((ldn, rcw), (1787, 181));
        let l = &c.search("LDN 1622", None, 3, &[])[0];
        assert_eq!((l.object.id.as_str(), l.object.kind, l.tier, l.object.mag), ("dso:LDN 1622", "dark_nebula", 0, None));
        assert_eq!(l.object.opacity, Some(6));
        // B1950 05h52.0m +02d00' is J2000 05h54.6m +02d00'
        assert!((l.object.ra_hours.unwrap() - (5.0 + 54.6 / 60.0)).abs() < 0.02 && (l.object.dec_deg.unwrap() - 2.0).abs() < 0.1, "{l:?}");
        let r = &c.search("RCW 38", None, 3, &[])[0];
        assert_eq!((r.object.id.as_str(), r.object.kind, r.object.mag), ("dso:RCW 38", "emission_nebula", None));
        assert_eq!(r.object.major_arcmin, Some(40.0));
        // RCW 38 is in Vela, near 08h59m -47d30'
        assert!((r.object.ra_hours.unwrap() - 8.98).abs() < 0.05 && (r.object.dec_deg.unwrap() + 47.5).abs() < 0.3, "{r:?}");
        // the Horsehead stays B 33 (Lynds' cross-reference never takes a name another object has); the 109 Caldwell numbers all find something
        assert_eq!(c.search("B 33", None, 1, &[])[0].object.id, "dso:B 33");
        for n in 1..=109 {
            assert_eq!(c.search(&format!("C {n}"), None, 1, &[])[0].tier, 0, "C {n}");
            assert_eq!(c.search(&format!("Caldwell {n}"), None, 1, &[])[0].tier, 0, "Caldwell {n}");
        }
        let c14: Vec<String> = c.search("Caldwell 14", None, 5, &[]).iter().map(|h| h.object.id.clone()).collect();
        assert_eq!(c14, ["dso:C 14", "dso:NGC 869", "dso:NGC 884"].map(String::from));
        assert_eq!(c.search("C 14", None, 1, &[])[0].object.name, "C 14");
        assert!(c.caldwell_twin(c.get("dso:NGC 884").unwrap()).is_some());
    }
}

#[test]
fn an_object_is_shown_under_its_common_name_first() {
    use skyctl_sky::catalogue::display_name;
    let n = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert_eq!(display_name(&n(&["NGC 224", "M 31", "Andromeda Galaxy"])), "Andromeda Galaxy (M 31)");
    assert_eq!(display_name(&n(&["NGC 7000", "North America Nebula"])), "North America Nebula (NGC 7000)");
    assert_eq!(display_name(&n(&["NGC 3031", "M 81"])), "M 81 (NGC 3031)");
    assert_eq!(display_name(&n(&["NGC 1234"])), "NGC 1234");
    assert_eq!(display_name(&n(&["Sh2-155", "Barnard 33"])), "Sh2-155");
    assert_eq!(display_name(&n(&["NGC 104", "47 Tucanae"])), "47 Tucanae (NGC 104)");
    assert_eq!(display_name(&n(&["M 31"])), "M 31");
}
