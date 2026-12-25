//! The command line of the helper (Linux): see `main.rs`.

use serde_json::json;
use skyctl_wifi_helper::error::HelperError;
use skyctl_wifi_helper::{model, ops, request, sys};

pub fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // exactly one argument, and it is a verb: nothing else is read from the caller (no environment, no further argument)
    if args.len() != 1 || !model::is_verb(&args[0]) {
        eprintln!("skyctl-wifi: not a verb of this helper");
        std::process::exit(64);
    }
    if unsafe { libc::geteuid() } != 0 {
        eprintln!("skyctl-wifi: must run as root (it is started through systemd)");
        std::process::exit(77);
    }
    let verb = args[0].clone();
    let runner = sys::RealRunner;
    let clock = sys::RealClock;
    let mut ctx = sys::Ctx::new(sys::Paths::real(), &runner, &clock);
    ctx.echo = true;
    let app_verb = model::APP_VERBS.contains(&verb.as_str());

    let (req, owner) = if app_verb {
        let _ = std::fs::remove_file(ctx.paths.answer());
        match request::load(&ctx.paths, true) {
            Ok((r, uid)) => (r, Some(uid)),
            Err(e) => {
                let owner = request::run_dir_owner(&ctx.paths, true).ok();
                finish(&ctx, owner, Err(e))
            }
        }
    } else {
        (None, None)
    };
    if verb == "follow" {
        // runs until there is no dual hotspot left to follow; it takes the lock itself, only around a change
        ops::follow(&ctx);
        std::process::exit(0);
    }
    let result = ops::run_verb(&ctx, &verb, req.as_ref());
    finish(&ctx, if app_verb { owner } else { None }, result);
}

fn finish(ctx: &sys::Ctx, owner: Option<u32>, result: Result<serde_json::Value, HelperError>) -> ! {
    let (answer, code) = match result {
        Ok(v) => (v, 0),
        Err(e) => {
            let detail = ctx.redact(&e.detail);
            eprintln!("skyctl-wifi: {}: {}", e.code, detail);
            (json!({"ok": false, "error": {"code": e.code, "detail": detail, "field": e.field}}), if e.is_refusal() { 2 } else { 3 })
        }
    };
    if owner.is_some() {
        let _ = request::write_answer(&ctx.paths, owner, &answer);
    }
    std::process::exit(code);
}
