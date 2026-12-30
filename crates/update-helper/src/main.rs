//! `skyctl-update-helper <verb>`: see the library's documentation. Exit codes: 0 done; 2 refused (the answer file says why); 3 the system failed;
//! 64 not a verb of this helper; 77 not run as root.

#[cfg(unix)]
mod cli;

#[cfg(unix)]
fn main() {
    cli::main();
}

#[cfg(not(unix))]
fn main() {
    eprintln!("skyctl-update: Linux only");
    std::process::exit(64);
}
