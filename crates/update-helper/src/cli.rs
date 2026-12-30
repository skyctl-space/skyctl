//! The command line of the helper (Linux): see `main.rs`.

use serde_json::json;
use skyctl_update_helper::error::HelperError;
use skyctl_update_helper::{model, request, run_verb, sys};

pub fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // exactly one argument, and it is a verb: nothing else is read from the caller (no environment, no further argument)
    if args.len() != 1 || !model::is_verb(&args[0]) {
        eprintln!("skyctl-update: not a verb of this helper");
        std::process::exit(64);
    }
    if unsafe { libc::geteuid() } != 0 {
        eprintln!("skyctl-update: must run as root (it is started through systemd)");
        std::process::exit(77);
    }
    let verb = args[0].clone();
    let runner = sys::RealRunner;
    let mut ctx = sys::Ctx::new(sys::Paths::real(), &runner);
    ctx.echo = true;
    let app_verb = model::APP_VERBS.contains(&verb.as_str());
    let (req, owner) = if app_verb {
        let _ = std::fs::remove_file(ctx.paths.answer());
        match request::load(&ctx.paths, &verb, true) {
            Ok((r, uid)) => (r, Some(uid)),
            Err(e) => {
                let owner = request::run_dir_owner(&ctx.paths, true).ok();
                finish(&ctx, owner, Err(e))
            }
        }
    } else {
        (None, None)
    };
    ctx.owner = owner;
    let result = run_verb(&ctx, &verb, req.as_ref());
    finish(&ctx, if app_verb { owner } else { None }, result);
}

fn finish(ctx: &sys::Ctx, owner: Option<u32>, result: Result<serde_json::Value, HelperError>) -> ! {
    let (answer, code) = match result {
        Ok(v) => (v, 0),
        Err(e) => {
            eprintln!("skyctl-update: {}: {}", e.code, e.detail);
            (json!({"ok": false, "error": {"code": e.code, "detail": e.detail, "field": e.field}}), if e.is_refusal() { 2 } else { 3 })
        }
    };
    if owner.is_some() {
        let _ = request::write_answer(&ctx.paths, owner, &answer);
    }
    std::process::exit(code);
}
