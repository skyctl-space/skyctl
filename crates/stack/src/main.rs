//! `skyctl-stack stack <file.ser>...` and `skyctl-stack session <folder>`: rank, align and stack recordings into FITS stills.

use skyctl_stack::{calib::{CalSet, Settings}, output::write_fits, session, stack::{stack_ser, Options, Rank}, watch};
use std::path::PathBuf;

const USAGE: &str = "usage: skyctl-stack stack <file.ser>... [options]
       skyctl-stack watch [--state-dir DIR] [--root DIR] [--once]   stack recordings as they finish (settings: DIR/stack.json)
       skyctl-stack measure [--dry-run] <stacks folder | stack.fits>...   measure old stacks (how bright, sharp, noisy, patchy): into the FITS header and stacks/manifest.json (--dry-run: only print)
       skyctl-stack session <folder> [options]       every recording under the folder, into <folder>/stacks/
       skyctl-stack seeing <folder | file.ser>... [options]   how good the seeing was in each burst (best frames' sharpness, wobble), without stacking: into stacks/manifest.json or stacks/seeing.json
       skyctl-stack combine <file.ser>... [options]   stack the best frames of several bursts together into one still (--root DIR: the storage folder, default the first file's folder)
options:
  --keep PERCENT     frames to keep, the best first (default 25)
  --root DIR         seeing, combine: the storage folder the paths are relative to in the manifest (default: the folder given, or the first file's)
  --out DIR          where the stacks go (stack: next to each recording in stacks/; session: <folder>/stacks)
  --flat flat.ser    flat: a saved master (flat_..._master.fits) or a raw recording the master is built from
  --dark dark.ser    dark: a saved master (dark_..._master.fits) or a raw recording (repeatable); one is chosen per recording by exposure and gain from the sidecars
  --clip SIGMA       sigma-clip the mean (default off, 2.5 is a good start); works on the global-shift stack, so it turns multi-point off
  --refine PERCENT   with --global (or --clip): align a second time against the mean of the best PERCENT of the frames (default 10, 0 = off); multi-point has no second pass
  --global           global alignment only (default: multi-point, a shift and a frame choice per alignment point)
  --ap-half N  --search N  --register PERCENT  --min-structure F   multi-point tuning (24, 14, 50, 0.05); the first, second and fourth are also stack.json settings
  --no-level-match (multi-point: keep each box at its own frames' light)  --no-align  --rank reference|laplacian|order|worst  --u16 (unsigned 16-bit FITS; default is 32-bit float)
  --threads N  --bin N  --whiten 0..1  --integer-shifts  --force (session: redo finished ones)  --json  --shifts";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mode = args.first().cloned().unwrap_or_default();
    if mode == "watch" {
        // macOS: the server is the service manager (it ends the stacker, and its memory limit is ours to keep)
        #[cfg(target_os = "macos")]
        skyctl_stack::guard::start();
        let (mut state_dir, mut root, mut once) = (PathBuf::from("/var/lib/skyctl"), None::<PathBuf>, false);
        let mut i = 1;
        while i < args.len() {
            match args[i].as_str() {
                "--state-dir" => { i += 1; state_dir = args.get(i).map(PathBuf::from).unwrap_or(state_dir); }
                "--root" => { i += 1; root = args.get(i).map(PathBuf::from); }
                "--once" => once = true,
                other => { eprintln!("unknown option {other}\n{USAGE}"); std::process::exit(2) }
            }
            i += 1;
        }
        watch::watch(&state_dir, root.as_deref(), once, &|m| println!("{m}"));
        return;
    }
    if mode == "measure" {
        let dry = args.iter().any(|a| a == "--dry-run");
        let paths: Vec<PathBuf> = args[1..].iter().filter(|a| *a != "--dry-run").map(PathBuf::from).collect();
        if paths.is_empty() {
            eprintln!("{USAGE}");
            std::process::exit(2);
        }
        let n = skyctl_stack::measure::measure_paths_opt(&paths, !dry, &|m| println!("{m}"));
        println!("{n} stacks measured");
        return;
    }
    if !["stack", "session", "seeing", "combine"].contains(&mode.as_str()) || args.len() < 2 {
        eprintln!("{USAGE}");
        std::process::exit(2);
    }
    let (mut inputs, mut out, mut flat, mut darks) = (Vec::<PathBuf>::new(), None::<PathBuf>, None::<PathBuf>, Vec::<PathBuf>::new());
    let mut root_arg = None::<PathBuf>;
    let (mut opts, mut float, mut json, mut print_shifts, mut force) = (Options::default(), true, false, false, false);
    let mut i = 1;
    let val = |i: &mut usize| -> String {
        *i += 1;
        args.get(*i).cloned().unwrap_or_else(|| { eprintln!("{USAGE}"); std::process::exit(2) })
    };
    while i < args.len() {
        match args[i].as_str() {
            "--keep" => opts.keep = val(&mut i).parse::<f64>().unwrap_or(25.0) / 100.0,
            "--out" => out = Some(val(&mut i).into()),
            "--root" => root_arg = Some(val(&mut i).into()),
            "--flat" => flat = Some(val(&mut i).into()),
            "--dark" => darks.push(val(&mut i).into()),
            "--clip" => opts.clip = val(&mut i).parse().unwrap_or(0.0),
            "--refine" => opts.refine = val(&mut i).parse::<f64>().unwrap_or(10.0) / 100.0,
            "--no-align" => opts.align = false,
            "--global" => opts.multipoint = false,
            "--no-level-match" => opts.level_match = false,
            "--ap-half" => opts.ap_half = val(&mut i).parse().unwrap_or(24),
            "--search" => opts.search = val(&mut i).parse().unwrap_or(14),
            "--register" => opts.register = val(&mut i).parse::<f64>().unwrap_or(50.0) / 100.0,
            "--min-structure" => opts.min_structure = val(&mut i).parse().unwrap_or(0.05),
            "--u16" => float = false,
            "--float" => float = true,
            "--force" => force = true,
            "--json" => json = true,
            "--shifts" => print_shifts = true,
            "--integer-shifts" => opts.integer_shifts = true,
            "--rank" => opts.rank = match val(&mut i).as_str() { "laplacian" => Rank::Laplacian, "order" => Rank::Order, "worst" => Rank::Worst, _ => Rank::Reference },
            "--threads" => opts.threads = val(&mut i).parse().unwrap_or(2),
            "--bin" => opts.bin = val(&mut i).parse().unwrap_or(2),
            "--whiten" => opts.whiten = val(&mut i).parse().unwrap_or(0.7),
            f if !f.starts_with("--") => inputs.push(f.into()),
            other => {
                eprintln!("unknown option {other}\n{USAGE}");
                std::process::exit(2);
            }
        }
        i += 1;
    }
    let cals = match CalSet::load(&darks, flat.as_deref()) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("calibration: {e}");
            std::process::exit(1);
        }
    };
    if mode == "seeing" || mode == "combine" {
        let parent = |f: &PathBuf| f.parent().filter(|p| !p.as_os_str().is_empty()).map(|p| p.to_path_buf()).unwrap_or_else(|| PathBuf::from("."));
        let Some(first) = inputs.first() else { eprintln!("{USAGE}"); std::process::exit(2) };
        let root = root_arg.clone().unwrap_or_else(|| if first.is_dir() { first.clone() } else { parent(first) });
        let out = out.clone().unwrap_or_else(|| root.join("stacks"));
        if mode == "combine" {
            match session::stack_best(&root, &out, &inputs, &opts, &cals, float) {
                Ok(e) => println!("{}: {} of {} frames from {} recordings{}", e.output, e.kept, e.frames, inputs.len(), e.seeing.map_or(String::new(), |s| format!(" | seeing: best {}% of the frames {:.5}, {} good frames", s.top_percent, s.top_mean, s.good_frames))),
                Err(e) => { eprintln!("{e}"); std::process::exit(1); }
            }
            return;
        }
        let mut files = Vec::new();
        for f in &inputs {
            if f.is_dir() { files.extend(session::find_recordings(f)); } else { files.push(f.clone()); }
        }
        let mut failed = false;
        for f in &files {
            match session::seeing_one(&root, &out, f, &opts, &cals) {
                Ok(s) => println!("{}: best {}% of {} frames {:.5}, median {:.5}, {} good frames{}", f.display(), s.top_percent, s.frames, s.top_mean, s.median, s.good_frames, s.jitter_px.map_or(String::new(), |j| format!(", wobble {j:.2} px"))),
                Err(e) => { eprintln!("{}: {e}", f.display()); failed = true; }
            }
        }
        if failed { std::process::exit(1); }
        return;
    }
    if mode == "session" {
        let Some(root) = inputs.first() else { eprintln!("{USAGE}"); std::process::exit(2) };
        match session::run(root, out.as_deref(), &opts, &cals, float, force, &|m| println!("{m}")) {
            Ok(done) => println!("{} recordings stacked", done.len()),
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        return;
    }
    let mut failed = false;
    for f in &inputs {
        let dir = out.clone().unwrap_or_else(|| f.parent().unwrap_or(std::path::Path::new(".")).join("stacks"));
        let settings = Settings::from_sidecar(f);
        let (cal, notes) = cals.for_settings(settings);
        for n in notes {
            eprintln!("{}: {n}", f.display());
        }
        match stack_ser(f, &opts, &cal) {
            Err(e) => {
                eprintln!("{}: {e}", f.display());
                failed = true;
            }
            Ok(mut s) => {
                s.ensure_measure();
                let stem = f.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "stack".into());
                let target = dir.join(format!("stack_{stem}.fits"));
                if let Err(e) = write_fits(&target, &s, f, &opts, float, settings) {
                    eprintln!("{}: {e}", target.display());
                    failed = true;
                    continue;
                }
                let r = &s.report;
                if print_shifts {
                    let mut v = r.shifts.clone();
                    v.sort_by_key(|s| s.0);
                    println!("{}", v.iter().map(|s| format!("{}:{:+.1},{:+.1}", s.0, s.1, s.2)).collect::<Vec<_>>().join(" "));
                }
                if json {
                    println!("{}", serde_json::to_string(r).unwrap_or_default());
                } else {
                    println!(
                        "{} -> {}\n  frames {} kept {} | split-half detail {:.5} (global-shift stack {:.5}) | {} points, their shifts differ from the global one by {:.2} px rms ({:.1} s) | global shift rms {:.2} px, second pass moved {:.2} px | clipped {:.2}% | rank {:.1} s, stack {:.1} s{}",
                        f.display(), target.display(), r.frames, r.kept, r.signal, r.signal_global, r.aps, r.local_shift_rms_px, r.multipoint_seconds, r.shift_rms_px, r.refine_change_px, r.clipped_fraction * 100.0, r.rank_seconds, r.stack_seconds,
                        r.quilt.map_or(String::new(), |q| format!(" | patchwork {:.2}% (without level matching {:.2}%), border {:.3}%, grid {:.3}%", q * 100.0, r.quilt_raw.unwrap_or(0.0) * 100.0, r.border.unwrap_or(0.0) * 100.0, r.grid.unwrap_or(0.0) * 100.0))
                    );
                }
            }
        }
    }
    if failed {
        std::process::exit(1);
    }
}
