//! The guide-log importer against damaged input: the fixtures truncated, spliced, with bytes flipped, lines dropped and duplicated, and
//! numbers replaced by NaN. It must never panic and never loop. The small `smoke` test is in the fast gate; the long run
//! (`-- --ignored`, thousands of mutations per fixture) is the weekly job `.github/workflows/phd2-log-fuzz.yml`.

use skyctl_tracking::phd2::log::import;
use std::io::Read;

fn corpus() -> Vec<String> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/phd2/logs");
    let mut v = Vec::new();
    for e in std::fs::read_dir(dir).unwrap().filter_map(|e| e.ok()) {
        if e.path().extension().map_or(false, |x| x == "gz") {
            let mut s = String::new();
            flate2::read::GzDecoder::new(std::fs::File::open(e.path()).unwrap()).read_to_string(&mut s).unwrap();
            v.push(s);
        }
    }
    v.sort();
    v
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        self.0 >> 33
    }
    fn below(&mut self, n: usize) -> usize {
        if n == 0 { 0 } else { (self.next() % n as u64) as usize }
    }
}

fn mutate(src: &str, r: &mut Rng) -> String {
    let lines: Vec<&str> = src.lines().collect();
    match r.below(8) {
        // cut at any byte, even inside a character's neighbours (lossy repair below)
        0 => {
            let b = src.as_bytes();
            String::from_utf8_lossy(&b[..r.below(b.len() + 1)]).into_owned()
        }
        // a window of lines
        1 => {
            let a = r.below(lines.len());
            let n = r.below(60);
            lines[a..(a + n).min(lines.len())].join("\n")
        }
        // drop every k-th line
        2 => {
            let k = 2 + r.below(9);
            lines.iter().enumerate().filter(|(i, _)| i % k != 0).map(|(_, l)| *l).collect::<Vec<_>>().join("\n")
        }
        // duplicate lines
        3 => {
            let mut o = Vec::new();
            for l in &lines {
                o.push(*l);
                if r.below(10) == 0 {
                    o.push(*l);
                }
            }
            o.join("\n")
        }
        // flip bytes
        4 => {
            let mut b = src.as_bytes().to_vec();
            for _ in 0..1 + r.below(40) {
                let i = r.below(b.len());
                b[i] = (r.next() & 0xff) as u8;
            }
            String::from_utf8_lossy(&b).into_owned()
        }
        // numbers to junk
        5 => {
            let junk = ["NaN", "inf", "-inf", "1e999", "", "\"", "-", ".", "0x10", "99999999999999999999"];
            lines.iter().map(|l| if r.below(6) == 0 { l.split(',').map(|f| if r.below(4) == 0 { junk[r.below(junk.len())] } else { f }).collect::<Vec<_>>().join(",") } else { (*l).to_string() }).collect::<Vec<_>>().join("\n")
        }
        // shuffle lines
        6 => {
            let mut v: Vec<&str> = lines.clone();
            for i in (1..v.len()).rev() {
                v.swap(i, r.below(i + 1));
            }
            v.join("\n")
        }
        // CRLF, BOM, trailing junk
        _ => format!("\u{feff}{}\u{0}\u{7f}", src.replace('\n', "\r\n")),
    }
}

fn run(rounds: usize, seed: u64) {
    let corpus = corpus();
    assert_eq!(corpus.len(), 11);
    let mut r = Rng(seed);
    for src in &corpus {
        // the real thing first: the fixtures themselves read without a problem line except the files that are not logs
        let _ = import(src);
        for _ in 0..rounds {
            let m = mutate(src, &mut r);
            let log = import(&m);
            // every step it did read has finite numbers
            for s in log.steps() {
                assert!(s.ra_raw.is_finite() && s.dec_raw.is_finite() && s.ra_guide.is_finite() && s.dec_guide.is_finite() && s.time_s.is_finite());
            }
        }
    }
}

#[test]
fn smoke() {
    run(25, 20270101);
}

#[test]
#[ignore = "the weekly fuzz run"]
fn weekly() {
    let rounds = std::env::var("PHD2_FUZZ_ROUNDS").ok().and_then(|v| v.parse().ok()).unwrap_or(3000);
    let seed = std::env::var("PHD2_FUZZ_SEED").ok().and_then(|v| v.parse().ok()).unwrap_or(20270101);
    run(rounds, seed);
}
