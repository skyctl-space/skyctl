//! `skyctl-guidelog`: tools for guide logs in PHD2's format (test fixtures, PR 1.4 of the PHD2 parity plan).
//!
//!   skyctl-guidelog fixture <log> [-o <out>] [--anon-names] [--from-frame N] [--frames N]
//!       cut a window that starts at a reset point, make the dates 2000-01-01, optionally replace the equipment names, and refuse
//!       any line outside the allow-list (a site line, a serial number, a host name, an address, a token)
//!   skyctl-guidelog check <log>      only the allow-list check

use skyctl_tracking::guidefixture::{check_allow_list, make_fixture, FixtureOptions};
use std::process::ExitCode;

fn usage() -> ExitCode {
    eprintln!("usage: skyctl-guidelog fixture <log> [-o <out>] [--anon-names] [--from-frame N] [--frames N]\n       skyctl-guidelog check <log>");
    ExitCode::from(2)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(cmd) = args.first() else { return usage() };
    let mut input: Option<&str> = None;
    let mut output: Option<&str> = None;
    let mut opts = FixtureOptions::default();
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "-o" => {
                i += 1;
                output = args.get(i).map(|s| s.as_str());
            }
            "--anon-names" => opts.anon_names = true,
            "--from-frame" => {
                i += 1;
                opts.from_frame = args.get(i).and_then(|s| s.parse().ok());
                if opts.from_frame.is_none() {
                    return usage();
                }
            }
            "--frames" => {
                i += 1;
                opts.frames = args.get(i).and_then(|s| s.parse().ok());
                if opts.frames.is_none() {
                    return usage();
                }
            }
            a if !a.starts_with('-') && input.is_none() => input = Some(a),
            _ => return usage(),
        }
        i += 1;
    }
    let Some(input) = input else { return usage() };
    let text = match std::fs::read_to_string(input) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("cannot read {input}: {e}");
            return ExitCode::from(1);
        }
    };
    match cmd.as_str() {
        "check" => match check_allow_list(&text) {
            Ok(()) => {
                println!("ok: every line is on the allow-list");
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("refused: {e}");
                ExitCode::from(1)
            }
        },
        "fixture" => match make_fixture(&text, &opts) {
            Ok(fx) => {
                match output {
                    Some(p) => {
                        if let Err(e) = std::fs::write(p, &fx) {
                            eprintln!("cannot write {p}: {e}");
                            return ExitCode::from(1);
                        }
                        eprintln!("wrote {p} ({} bytes)", fx.len());
                    }
                    None => print!("{fx}"),
                }
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("refused: {e}");
                ExitCode::from(1)
            }
        },
        _ => usage(),
    }
}
